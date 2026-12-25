//! Explicit local destinations are one-based in the CLI and zero-based in the reader.
use crate::{ReadingStart, Result};
use botui_core::{Anchor, Document};
use botui_formats::FileKind;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

#[derive(Default)]
pub struct Options {
    destination: Option<Destination>,
    no_images: bool,
}
enum Destination {
    Chapter(String),
    Page(usize),
}

pub fn parse(mut args: impl Iterator<Item = OsString>) -> Result<(PathBuf, Options)> {
    let mut options = Options::default();
    let mut next = || args.next().ok_or("Expected a book path or option value");
    let path = loop {
        let v = next()?;
        if v == "--no-images" {
            options.no_images = true;
        } else if v == "--page" || v == "--chapter" {
            if options.destination.is_some() {
                return Err("Supply just one of --page or --chapter".into());
            }
            let value = next()?
                .into_string()
                .map_err(|_| "Expected a page or chapter")?;
            options.destination = Some(if v == "--page" {
                Destination::Page(
                    value
                        .parse::<usize>()
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or("Pages start at 1")?,
                )
            } else {
                Destination::Chapter(value)
            });
        } else if v == "--" {
            break PathBuf::from(next()?);
        } else if v.to_string_lossy().starts_with('-') {
            return Err(format!("Unknown option {}", v.to_string_lossy()).into());
        } else {
            break PathBuf::from(v);
        }
    };
    Ok((path, options))
}

impl Options {
    pub fn resolve(&self, path: &Path, doc: Option<&Document>) -> Result<ReadingStart<'static>> {
        let kind = FileKind::from_path(path).ok_or("Unsupported book format")?;
        let text = doc.is_some_and(|d| d.image_pages.is_empty());
        if self.no_images && !text {
            return Err("--no-images requires a text book".into());
        }
        let jump = match &self.destination {
            None => None,
            Some(Destination::Page(number)) => {
                let pages = match doc {
                    Some(_) if text => {
                        return Err(
                            "For a text book use --chapter and the numbers from --toc".into()
                        );
                    }
                    Some(d) => d.image_pages.len(),
                    None => botui_fixed::page_count(path, kind, &AtomicBool::new(false))? as usize,
                };
                if *number > pages {
                    return Err(format!("Page {number} is outside 1–{pages}").into());
                }
                Some(Anchor {
                    block: number - 1,
                    byte: 0,
                })
            }
            Some(Destination::Chapter(title)) => {
                let doc = doc.ok_or("For PDF and DjVu use --page with a page number")?;
                let entry = if let Ok(n) = title.parse::<usize>() {
                    n.checked_sub(1).and_then(|i| doc.contents.get(i))
                } else {
                    let mut matches = doc
                        .contents
                        .iter()
                        .filter(|e| e.title.trim().eq_ignore_ascii_case(title.trim()));
                    let entry = matches.next();
                    if matches.next().is_some() {
                        return Err("Ambiguous title. Select a number from --toc".into());
                    }
                    entry
                }
                .ok_or("Unknown chapter. Select a number from --toc")?;
                Some(
                    entry
                        .anchor()
                        .ok_or("This chapter has no reading position")?,
                )
            }
        };
        Ok(ReadingStart {
            jump,
            no_images: self.no_images,
            ..Default::default()
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_or_ambiguous_destinations() {
        let args = |v: &[&str]| parse(v.iter().map(OsString::from));
        assert!(args(&["--page", "0", "a.pdf"]).is_err());
        assert!(args(&["--chapter", "1", "--page", "3", "a.pdf"]).is_err());
        let path = Path::new("a.md");
        let entry =
            botui_core::ContentsEntry::passage(Anchor { block: 1, byte: 0 }, "Intro".into());
        let doc = Document {
            contents: vec![entry.clone(), entry],
            ..Default::default()
        };
        for s in ["Intro", "0", "3"] {
            assert!(
                args(&["--chapter", s, "a.md"])
                    .unwrap()
                    .1
                    .resolve(path, Some(&doc))
                    .is_err()
            );
        }
        let (p, opt) = args(&["--no-images", "--chapter", "2", "--", "-a.md"]).unwrap();
        let start = opt.resolve(&p, Some(&doc)).unwrap();
        assert!(start.no_images);
        assert_eq!(start.jump.unwrap().block, 1);
    }
}
