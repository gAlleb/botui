//! Local citation links are opaque. A URL may only refer to an annotation the
//! user explicitly cited in this profile. It cannot supply a path or a server.
use crate::{ReadingStart, shelf::NoteId};
use botui_core::Document;
use botui_store::{LocalState, Note};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, IsTerminal},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

const PREFIX: &str = "botui://open/";

#[derive(Serialize, Deserialize)]
struct Citation {
    path: PathBuf,
    target: NoteId,
}

impl Citation {
    fn token(&self) -> String {
        let mut hash = Sha256::new();
        hash.update(self.target.edition.as_bytes());
        hash.update([0]);
        hash.update(self.target.id.as_bytes());
        format!("{:x}", hash.finalize())
    }

    fn register(&self) -> io::Result<String> {
        let token = self.token();
        let dir = botui_store::state_dir()?.join("botui/citations");
        fs::create_dir_all(&dir)?;
        let mut file = tempfile::NamedTempFile::new_in(&dir)?;
        serde_json::to_writer(&mut file, self)?;
        file.persist(dir.join(&token))?;
        Ok(format!("{PREFIX}{token}"))
    }

    fn load(link: &str) -> io::Result<Self> {
        let token = parse(link)?;
        let file = fs::File::open(
            botui_store::state_dir()?
                .join("botui/citations")
                .join(token),
        )
        .map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                io::Error::other("This citation is unavailable in this BOTUI profile.")
            } else {
                e
            }
        })?;
        let reference: Self = serde_json::from_reader(file)?;
        if reference.token() != token {
            return Err(io::Error::other(
                "The saved citation does not match this link.",
            ));
        }
        Ok(reference)
    }
}

fn parse(link: &str) -> io::Result<&str> {
    link.strip_prefix(PREFIX)
        .filter(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        })
        .ok_or_else(|| io::Error::other("Invalid BOTUI citation link"))
}

pub fn open(link: &str) -> crate::Result<()> {
    let citation = Citation::load(link)?;
    let path = &citation.path;
    if !path.is_file() {
        return Err("The cited book is unavailable. Restore the original local file.".into());
    }
    let store = crate::annotation_sync::store_for(path, None)?;
    let note = citation.target.resolve(Some(&store))?;
    read(
        path,
        ReadingStart {
            annotation: Some(&citation.target),
            jump: Some(note.anchor()),
            ..Default::default()
        },
    )
}

pub(crate) fn read(path: &Path, launch: ReadingStart<'_>) -> crate::Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err("Open botui in an interactive terminal to read.".into());
    }
    crate::settings::Settings::initialize()?;
    let mut notices = Vec::new();
    {
        let (_screen, mut term) = crate::Screen::local()?;
        crate::open_local_doc(&mut term, path, None, &mut notices, launch)?;
    }
    for message in notices {
        eprintln!("botui: {message}");
    }
    Ok(())
}

fn escape(s: &str) -> String {
    let mut output = String::new();
    for c in s.chars() {
        if "\\[]*_<>!|#~".contains(c) || c == '`' {
            output.push('\\');
        }
        output.push(if c.is_control() { ' ' } else { c });
    }
    output
}

fn markdown(quote: &str, source: &[String], link: &str) -> String {
    let mut result = String::new();
    for line in quote.lines() {
        result.push_str("> ");
        result.push_str(&escape(line));
        result.push('\n');
    }
    let source = source
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(escape)
        .collect::<Vec<_>>()
        .join(" · ");
    result.push_str(&format!("\n— {source} · [Open in BOTUI]({link})"));
    result
}

pub fn copy(
    path: &Path,
    store: &LocalState,
    note: &Note,
    doc: Option<&Document>,
    quote: &str,
) -> io::Result<&'static str> {
    let path = path.canonicalize()?;
    let target = NoteId {
        edition: store.note_edition_id(),
        id: note.id.clone(),
    };
    let local = crate::annotation_sync::store_for(&path, None)?;
    if target.resolve(Some(&local))? != *note {
        return Err(io::Error::other(
            "This annotation changed. Reopen the list to cite it.",
        ));
    }
    let (meta, location) = if let Some(doc) = doc {
        let section = doc
            .contents
            .iter()
            .filter_map(|c| c.anchor().map(|at| (at, &c.title)))
            .filter(|(at, _)| *at <= note.anchor())
            .max_by_key(|(at, _)| *at)
            .map_or_else(
                || format!("{:.1}%", doc.text_percentage(note.anchor())),
                |(_, title)| title.clone(),
            );
        (
            botui_formats::book_metadata(&path).unwrap_or_default(),
            section,
        )
    } else {
        let meta = botui_fixed::page_metadata(
            &path,
            botui_formats::FileKind::Pdf,
            &AtomicBool::new(false),
        )
        .map(|(_, meta)| meta)
        .unwrap_or_default();
        (
            meta,
            format!("p. {}", note.anchor().block.saturating_add(1)),
        )
    };
    let title = [Some(meta.title.as_str()), doc.map(|d| d.title.as_str())]
        .into_iter()
        .flatten()
        .find(|t| !t.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            path.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        });
    let source = [meta.authors.join(", "), title, location];
    let link = Citation { path, target }.register()?;
    crate::reader::clipboard::copy(&markdown(quote, &source, &link))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn links_cannot_name_paths_servers_or_another_profile() {
        let mut c = Citation {
            path: "/private/book".into(),
            target: NoteId {
                edition: "edition.owner-a".into(),
                id: "n".into(),
            },
        };
        let token = c.token();
        assert_eq!(parse(&format!("{PREFIX}{token}")).unwrap(), token);
        for bad in [
            "../../book",
            "https://example.com",
            &format!("{PREFIX}../{token}"),
            &format!("{PREFIX}{token}?x"),
            &format!("{PREFIX}{}", "/".repeat(64)),
        ] {
            assert!(parse(bad).is_err());
        }
        c.target.edition = "edition.owner-b".into();
        assert_ne!(token, c.token());
    }
    #[test]
    fn cites_lines_without_active_markdown_in_the_source() {
        let text = markdown(
            "A\n\n[B](bad)",
            &["Author".into(), "Book\n*Title*".into()],
            "test",
        );
        assert_eq!(
            text,
            "> A\n> \n> \\[B\\](bad)\n\n— Author · Book \\*Title\\* · [Open in BOTUI](test)"
        );
    }
}
