//! Noninteractive book inspection. Never initialize the terminal or reading state.
use botui_formats::FileKind;
use std::{io::Write, path::Path, sync::atomic::AtomicBool};

fn label(s: &str) -> String {
    s.replace(char::is_control, " ").trim().to_owned()
}

pub fn print(path: &Path, toc: bool, mut out: impl Write) -> crate::Result<()> {
    let kind = FileKind::from_path(path).ok_or("Unsupported book format")?;
    let cancel = AtomicBool::new(false);
    if toc {
        if kind.readable() {
            let doc = botui_formats::open_document(path)?;
            for (i, section) in doc.contents.iter().enumerate() {
                writeln!(out, "{}\t{}", i + 1, label(&section.title))?;
            }
        } else {
            for section in botui_fixed::outline(path, kind, &cancel)? {
                writeln!(
                    out,
                    "{}\t{}{}",
                    section.page,
                    "  ".repeat(section.depth.min(32)),
                    label(&section.title)
                )?;
            }
        }
        return Ok(());
    }

    let size = path.metadata()?.len();
    let mut meta = botui_formats::book_metadata(path)?;
    let mut pages = None;
    if !kind.readable() {
        let (count, title) = botui_fixed::page_info(path, kind, &cancel)?;
        pages = Some(count);
        meta.title = title.unwrap_or_default();
    } else if matches!(kind, FileKind::Markdown | FileKind::Cbz | FileKind::Cbr) {
        let doc = botui_formats::open_document(path)?;
        if !doc.image_pages.is_empty() {
            pages = Some(doc.image_pages.len() as u32);
        }
        meta.title = doc.title;
    }
    if meta.title.trim().is_empty() {
        meta.title = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
    }
    writeln!(out, "Title: {}", label(&meta.title))?;
    for a in meta.authors {
        writeln!(out, "Author: {}", label(&a))?;
    }
    for s in meta.series {
        writeln!(out, "Series: {}", label(&s))?;
    }
    writeln!(out, "Format: {}\nBytes: {size}", kind.label())?;
    if let Some(n) = pages {
        writeln!(out, "Pages: {n}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inspect_without_terminal_and_use_one_based_outline_numbers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Book with spaces.md");
        std::fs::write(&path, "# Start\n\nHello.\n\n## Next\n\nWorld.").unwrap();
        let mut output = Vec::new();
        print(&path, true, &mut output).unwrap();
        assert_eq!(String::from_utf8(output).unwrap(), "1\tStart\n2\tNext\n");
        let mut output = Vec::new();
        print(&path, false, &mut output).unwrap();
        assert!(
            String::from_utf8(output)
                .unwrap()
                .contains("Format: Markdown")
        );
        assert_eq!(label("\n\x1bDanger\t"), "Danger");
    }
}
