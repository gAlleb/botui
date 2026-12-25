//! Page rasterization without a terminal, account, or network dependency.
pub mod svg;
pub mod synctex;
pub mod text;
use botui_formats::FileKind;
use image::DynamicImage;
use std::{
    io::{self, Read, Seek},
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

fn output(mut cmd: Command, cancel: &AtomicBool, limit: u64) -> io::Result<Vec<u8>> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let mut file = tempfile::tempfile()?;
    let mut proc = cmd
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(file.try_clone()?)
        .spawn()
        .map_err(|e| io::Error::new(e.kind(), format!("Could not start {program}: {e}")))?;
    let started = Instant::now();
    loop {
        if let Some(status) = proc.try_wait()? {
            if !status.success() {
                return Err(io::Error::other(format!(
                    "{program} could not read this document"
                )));
            }
            break;
        }
        let stop = if cancel.load(Ordering::Acquire) {
            Some("was interrupted")
        } else if started.elapsed() > Duration::from_secs(25) {
            Some("took too long")
        } else if file.metadata()?.len() > limit {
            Some("produced too much output")
        } else {
            None
        };
        if let Some(reason) = stop {
            let _ = proc.kill();
            let _ = proc.wait();
            return Err(io::Error::other(format!("{program} {reason}")));
        }
        thread::sleep(Duration::from_millis(15));
    }
    if file.metadata()?.len() > limit {
        return Err(io::Error::other(format!(
            "{program} produced too much output"
        )));
    }
    file.rewind()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}
fn render_command(
    cmd: Command,
    kind: FileKind,
    path: &Path,
    n: u32,
    side: u16,
    cancel: &AtomicBool,
    limit: u64,
) -> io::Result<Vec<u8>> {
    match output(cmd, cancel, limit) {
        Err(e) if kind == FileKind::Pdf && e.kind() == io::ErrorKind::NotFound => {
            let mut fallback = Command::new("python3");
            fallback
                .args(["-I", "-c", include_str!("poppler.py")])
                .arg(path)
                .arg(n.to_string())
                .arg(side.to_string());
            output(fallback,cancel,limit).map_err(|_|io::Error::other("Could not render PDF. Install Poppler utilities or Python with Poppler GI and Cairo, and check the document."))
        }
        out => out,
    }
}
pub fn page_count(path: &Path, kind: FileKind, cancel: &AtomicBool) -> io::Result<u32> {
    page_info(path, kind, cancel).map(|info| info.0)
}

/// Read the page count and the PDF title from the same metadata query.
pub fn page_info(
    path: &Path,
    kind: FileKind,
    cancel: &AtomicBool,
) -> io::Result<(u32, Option<String>)> {
    let (count, meta) = page_metadata(path, kind, cancel)?;
    Ok((count, (!meta.title.is_empty()).then_some(meta.title)))
}

pub fn page_metadata(
    path: &Path,
    kind: FileKind,
    cancel: &AtomicBool,
) -> io::Result<(u32, botui_formats::BookMetadata)> {
    let path = path.canonicalize()?;
    let cmd = match kind {
        FileKind::Pdf => {
            let mut c = Command::new("pdfinfo");
            c.arg(&path);
            c
        }
        FileKind::Djvu => {
            let mut c = Command::new("djvused");
            c.arg(&path).args(["-e", "n"]);
            c
        }
        _ => return Err(io::Error::other("Expected PDF or DjVu")),
    };

    let v = render_command(cmd, kind, &path, 0, 0, cancel, 2 << 20)?;
    let s = String::from_utf8_lossy(&v);
    let count = if kind == FileKind::Pdf {
        s.lines().find_map(|l| l.strip_prefix("Pages:"))
    } else {
        Some(s.trim())
    };
    let count = count
        .and_then(|v| v.trim().parse().ok())
        .filter(|v| *v > 0)
        .ok_or_else(|| io::Error::other("Could not read the page count"))?;
    let field = |name: &str| {
        s.lines()
            .find_map(|l| l.strip_prefix(name))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    Ok((
        count,
        botui_formats::BookMetadata {
            title: field("Title:").unwrap_or_default(),
            authors: field("Author:").into_iter().collect(),
            ..Default::default()
        },
    ))
}
pub const MAX_PDF_SIDE: u16 = 2800; // A square RGB PPM still fits the 24 MiB decoder budget.
pub fn page(
    path: &Path,
    kind: FileKind,
    n: u32,
    largest: u16,
    cancel: &AtomicBool,
) -> io::Result<DynamicImage> {
    let path = path.canonicalize()?;
    let side = largest.clamp(
        200,
        if kind == FileKind::Pdf {
            MAX_PDF_SIDE
        } else {
            1920
        },
    );
    let mut cmd;
    match kind {
        FileKind::Pdf => {
            cmd = Command::new("pdftoppm");
            cmd.args([
                "-singlefile",
                "-f",
                &n.to_string(),
                "-l",
                &n.to_string(),
                "-scale-to",
                &side.to_string(),
            ])
            .arg(&path);
        }
        FileKind::Djvu => {
            cmd = Command::new("ddjvu");
            cmd.arg("-format=ppm")
                .arg(format!("-size={side}x{side}"))
                .arg(format!("-page={n}"))
                .arg(&path)
                .arg("-");
        }
        _ => return Err(io::Error::other("Expected PDF or DjVu")),
    }
    let bytes = render_command(cmd, kind, &path, n, side, cancel, 24 << 20)?;
    image::load_from_memory(&bytes).map_err(io::Error::other)
}

/// Page indices in outlines are one-based, like the rasterizer. On installations
/// without the optional PDF outline backend the reader can still navigate by page.
#[derive(Clone, Debug)]
pub struct OutlineEntry {
    pub page: u32,
    pub title: String,
    pub depth: usize,
}

// djvused "ls" lists the page number, type, byte count and identifier,
// optionally followed by a filename or title. Identifiers can contain spaces.
fn djvu_page_ids(listing: &str) -> std::collections::BTreeMap<String, u32> {
    listing
        .lines()
        .filter_map(|line| {
            let (page, rest) = line.trim_start().split_once(char::is_whitespace)?;
            let (kind, rest) = rest.trim_start().split_once(char::is_whitespace)?;
            if kind != "P" {
                return None;
            }
            let (_, rest) = rest.trim_start().split_once(char::is_whitespace)?;
            let id = rest.trim_start().split(" T=").next()?.split(" F=").next()?;
            Some((id.to_owned(), page.parse().ok()?))
        })
        .collect()
}

pub fn outline(path: &Path, kind: FileKind, cancel: &AtomicBool) -> io::Result<Vec<OutlineEntry>> {
    let path = path.canonicalize()?;
    match kind {
        FileKind::Pdf => {
            let mut cmd = Command::new("python3");
            cmd.args(["-I", "-c", include_str!("outline.py")]).arg(path);
            let bytes = output(cmd, cancel, 2 << 20)?;
            Ok(String::from_utf8_lossy(&bytes)
                .lines()
                .filter_map(|line| {
                    let (n, rest) = line.split_once('\t')?;
                    let (depth, title) = rest.split_once('\t')?;
                    Some(OutlineEntry {
                        page: n.parse().ok()?,
                        title: title.to_owned(),
                        depth: depth.parse::<usize>().ok()?.min(32),
                    })
                })
                .collect())
        }
        FileKind::Djvu => {
            let mut cmd = Command::new("djvused");
            cmd.arg("-u").arg(&path).args(["-e", "print-outline"]);
            let bytes = output(cmd, cancel, 2 << 20)?;
            let mut ids = None;
            // Each bookmark begins with ( "label" "#page", followed by its children.
            let mut chars = String::from_utf8_lossy(&bytes)
                .chars()
                .collect::<Vec<_>>()
                .into_iter()
                .peekable();
            let mut entries = Vec::new();
            let mut depth = 0usize;
            while let Some(c) = chars.next() {
                if c == '(' {
                    depth += 1;
                }
                if c == ')' {
                    depth = depth.saturating_sub(1);
                }
                if c != '"' {
                    continue;
                }
                let mut label = String::new();
                while let Some(c) = chars.next() {
                    if c == '"' {
                        break;
                    }
                    if c == '\\' {
                        if let Some(next) = chars.next() {
                            label.push(next);
                        }
                    } else {
                        label.push(c);
                    }
                }
                while chars.peek().is_some_and(|c| c.is_whitespace()) {
                    chars.next();
                }
                if chars.next_if_eq(&'"').is_none() {
                    continue;
                }
                let target: String = chars.by_ref().take_while(|c| *c != '"').collect();
                let Some(target) = target.strip_prefix('#').filter(|s| !s.is_empty()) else {
                    continue;
                };
                let number = target.parse::<u32>().ok().or_else(|| {
                    ids.get_or_insert_with(|| {
                        let mut cmd = Command::new("djvused");
                        cmd.arg("-u").arg(&path).args(["-e", "ls"]);
                        let bytes = output(cmd, cancel, 2 << 20).unwrap_or_default();
                        djvu_page_ids(&String::from_utf8_lossy(&bytes))
                    })
                    .get(target)
                    .copied()
                });
                if let Some(n) = number.filter(|n| *n > 0) {
                    entries.push(OutlineEntry {
                        page: n,
                        title: label.replace(char::is_control, " "),
                        depth: depth.saturating_sub(2).min(32),
                    });
                }
            }
            Ok(entries)
        }
        _ => Ok(Vec::new()),
    }
}

mod search;
pub use search::{PageMatch, TextLayer, text_layer};

mod session;
pub use session::PageReader;
