//! Check every page turn against the continuous text and illustrations of a local book.
use botui_core::{LayoutMode, PageLine, Pager, PaginationMode};
use std::{collections::HashSet, path::Path};

const HEIGHT: u16 = 27;

fn content(lines: &[PageLine]) -> impl Iterator<Item = &PageLine> {
    lines.iter().filter(|line| {
        !line.text.trim().is_empty() || !line.figures.is_empty() || !line.surfaces.is_empty()
    })
}

fn check(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let doc = botui_formats::open_document(path)?;
    // Equal column widths keep wraps and illustration sizes comparable.
    let mut scroll = Pager::new(&doc, 56, HEIGHT, LayoutMode::Scroll);
    let mut rows = Vec::new();
    loop {
        rows.extend(content(scroll.lines(0)).cloned());
        if scroll.at_end() {
            break;
        }
        let page = scroll.page_number();
        scroll.next();
        assert!(scroll.page_number() > page, "scroll stalled on page {page}");
    }
    let illustrations: HashSet<_> = rows
        .iter()
        .flat_map(|row| row.figures.iter().map(|figure| figure.reference))
        .collect();
    println!(
        "{} ({} inline illustrations)",
        path.display(),
        illustrations.len()
    );

    for pagination in [PaginationMode::Chapter, PaginationMode::KeepWord] {
        for (layout, width) in [(LayoutMode::Single, 56), (LayoutMode::Spread, 116)] {
            let mut pager = Pager::new(&doc, width, HEIGHT, layout);
            pager.set_pagination_mode(pagination);
            let mut offset = 0;
            let mut views = Vec::new();
            loop {
                let page = pager.page_number();
                let mut columns = Vec::new();
                for column in 0..pager.columns() {
                    let lines = pager.lines(column);
                    // Overlapping floats can force a break even when each one fits alone.
                    if let Some(last) = lines.last()
                        && lines.iter().all(|line| line.figures.len() <= 1)
                    {
                        assert!(
                            last.figures
                                .iter()
                                .all(|f| f.height > HEIGHT || f.row + 1 == f.height),
                            "{pagination:?} {layout:?} page {page}, column {column} cuts an illustration"
                        );
                    }
                    let start = offset;
                    for row in content(lines) {
                        assert!(
                            rows.get(offset) == Some(row),
                            "{pagination:?} {layout:?} page {page}, row {offset}"
                        );
                        offset += 1;
                    }
                    columns.push(start..offset);
                }
                views.push((page, columns));
                if pager.at_end() {
                    break;
                }
                pager.next();
                assert!(
                    pager.page_number() > page,
                    "page turn stalled on page {page}"
                );
            }
            assert_eq!(offset, rows.len(), "last page omitted content");
            for (page, columns) in views.iter().rev().skip(1) {
                pager.previous();
                assert_eq!(pager.page_number(), *page);
                for (column, range) in columns.iter().enumerate() {
                    assert!(
                        content(pager.lines(column)).eq(&rows[range.clone()]),
                        "{pagination:?} {layout:?} page {page}, column {column} differs on return"
                    );
                }
            }
            println!(
                "  {pagination:?} {layout:?}: {} views forward and back",
                views.len()
            );
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut books = std::env::args_os().skip(1).peekable();
    if books.peek().is_none() {
        return Err("Pass one or more local EPUB or FB2 files".into());
    }
    for book in books {
        check(Path::new(&book))?;
    }
    Ok(())
}
