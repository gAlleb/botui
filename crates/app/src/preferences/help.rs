mod filter;
use crate::leader::Context as Keys;
use crossterm::event::Event;
use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::{Color, Style, Stylize},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

pub(super) enum Entry {
    Section(String),
    Key(String, String),
}
fn key(k: &str, v: &str) -> Entry {
    Entry::Key(k.into(), v.into())
}
fn section(rows: &mut Vec<Entry>, title: &str, bindings: &[(&str, &str)]) {
    rows.push(Entry::Section(title.into()));
    rows.extend(bindings.iter().map(|(keys, action)| key(keys, action)));
}

const READER_FORMATS: [(Keys, &str); 5] = [
    (Keys::Text, "EPUB/FB2"),
    (Keys::Markdown, "Markdown"),
    (Keys::Pdf, "PDF"),
    (Keys::Djvu, "DjVu"),
    (Keys::Images, "comics & image-only EPUB"),
];

fn space_commands(rows: &mut Vec<Entry>) {
    rows.push(Entry::Section("Space · libraries".into()));
    for (keys, action) in crate::leader::help(Keys::Shelf) {
        rows.push(Entry::Key(keys, action));
    }

    rows.push(Entry::Section("Space · readers".into()));
    // Keep the menu order and show a shared binding once, with its supported formats.
    let mut bindings: Vec<(String, String, Vec<&str>)> = Vec::new();
    for (format, name) in READER_FORMATS {
        for (keys, action) in crate::leader::help(format) {
            if let Some((_, _, formats)) = bindings
                .iter_mut()
                .find(|(k, a, _)| *k == keys && *a == action)
            {
                formats.push(name);
            } else {
                bindings.push((keys, action, vec![name]));
            }
        }
    }
    for (keys, mut action, formats) in bindings {
        if formats.len() != READER_FORMATS.len() {
            action.push_str(" · ");
            action.push_str(&formats.join(", "));
        }
        rows.push(Entry::Key(keys, action));
    }
}

pub(super) fn entries() -> Vec<Entry> {
    let mut rows = vec![
        Entry::Section("General".into()),
        key("F2", "Open settings"),
        key(
            "F1 / Space ?",
            "Keyboard shortcuts (? also works on shelves)",
        ),
        key("Esc", "Back / close a panel"),
        key(
            "/ · [ ]",
            "Shortcut guide: find a key or action / previous or next section",
        ),
        key(
            "Tab / Shift+Tab",
            "Settings: next / previous tab (also → / ←)",
        ),
        key(
            "Q / Esc / Backspace",
            "Space submenu: return to the command menu",
        ),
    ];
    section(
        &mut rows,
        "BookOrbit & catalogs",
        &[
            (
                "L / B / P",
                "Main menu · Local library / BookOrbit / OPDS catalog",
            ),
            ("D / O", "Main menu · BookOrbit downloads / OPDS downloads"),
            (
                "A / C",
                "Main menu · Highlights & notes / change signed-in account",
            ),
            ("Q / Esc", "Go back in a catalog or quit from the main menu"),
            ("O", "Open the local library from a catalog"),
            ("M / Ctrl+Q", "Return to the main menu / quit BOTUI"),
            (
                "Enter / click",
                "Open the selected feed, book card or edition",
            ),
            (
                "R / D",
                "Selected edition · Read (download if needed) / save offline",
            ),
            ("Q / Esc", "Cancel a download in progress"),
            (
                "R",
                "Catalog list · Retry loading more results after a failure",
            ),
            ("↑ ↓ / k j", "Move up or down the shelf"),
            ("← → / h l", "Grid · Move left or right"),
            ("← / →", "List · Go back / open the selected item"),
            ("Backspace", "Go back in a catalog"),
            (
                "0…7",
                "BookOrbit · Dashboard, books, reading, recent, libraries, collections, authors, series",
            ),
            ("Tab / Shift+Tab", "BookOrbit · Next / previous tab"),
            ("/", "Search BookOrbit or an OPDS feed that offers search"),
            (
                "F6",
                "Focus the BookOrbit sidebar · ←/→ fold or expand groups",
            ),
            ("PgUp / PgDn", "Move one screen up / down the shelf"),
            ("Home / End", "Select the first / last loaded item"),
            ("V / U / F", "Grid or list / borders / background"),
            ("C", "Open the book cover in an image viewer"),
            (
                "I / H",
                "BookOrbit card · Synopsis / pause or resume reading",
            ),
            (
                "X",
                "BookOrbit card · Reset reading state after confirmation",
            ),
            ("L / B", "BookOrbit card · Reading log / related books"),
            (
                "A / N",
                "BookOrbit · Manage book collections / create a collection",
            ),
            ("Del", "Delete your selected BookOrbit collection"),
        ],
    );
    section(
        &mut rows,
        "Local library",
        &[
            ("M / Ctrl+Q", "Return to the main menu / quit BOTUI"),
            (
                "Q / Esc",
                "Return to folders, go up one level, or leave at the root",
            ),
            ("Enter / click", "Open the selected book or folder"),
            ("Backspace", "Go up or back from the current folder"),
            ("↑ ↓ / k j", "Move up or down the shelf"),
            ("← → / h l", "Grid · Move left or right"),
            ("1 / 2 / 3", "Folders / currently reading / recently added"),
            (
                "1",
                "BookOrbit or OPDS downloads · All books from that source",
            ),
            (
                "4 / A",
                "Local collections · Browse / add or remove the selected book",
            ),
            (
                "Del",
                "Delete the open local collection or remove a downloaded copy",
            ),
            (
                "/",
                "Search the local library or the current download shelf",
            ),
            ("F6", "Switch focus between the folder tree and the books"),
            ("← / →", "Fold / expand the focused folder · Enter opens it"),
            (
                "P / R",
                "Set the library folder by path / use the current folder",
            ),
            ("I", "Show file information for the selected PDF or DjVu"),
            (
                "P / X",
                "File information · Read in BOTUI / open an external viewer",
            ),
            ("PgUp / PgDn", "Move one screen up / down the shelf"),
            ("Home / End", "Select the first / last item"),
            ("V / U / F", "Grid or list / borders / background"),
        ],
    );
    section(
        &mut rows,
        "EPUB, FB2 & Markdown · reading without cursor",
        &[
            ("Q", "Close book and return to its source"),
            ("← / h / PgUp", "Previous page"),
            ("→ / l / PgDn", "Next page"),
            (
                "↑ k / ↓ j",
                "Scroll one line in Scroll or turn a page in Single and Spread",
            ),
            ("Mouse wheel", "Scroll; F2 → Reader sets lines per tick"),
            (
                "1 / 2 / 3",
                "Single page / two-page spread / continuous scroll",
            ),
            ("n / F3", "Next search match"),
            ("N / F4 / Shift+F3", "Previous search match"),
            ("F5", "Reopen search results"),
            (
                "F9",
                "Markdown: switch between the formatted document and its source",
            ),
            (
                "Esc in reading",
                "Clear the selection or cursor, then hide search highlighting or open the reading menu",
            ),
            (
                "Mouse",
                "Click: cursor; drag: select; double/triple click: word/paragraph",
            ),
            (
                "Ctrl+C",
                "Copy the selection, active highlight or current paragraph",
            ),
            (
                "Right click",
                "Word/selection: Copy, Highlight, Search, Translate, Define, Add note",
            ),
            ("Tab", "Switch focus between the book and visible contents"),
            (
                "← → / Enter",
                "In contents, fold or expand a section / open the selected entry",
            ),
            (
                "Esc / Enter",
                "Return from an in-book link / keep reading there",
            ),
            ("Space", "Open the command menu"),
        ],
    );
    section(
        &mut rows,
        "PDF, DjVu & comics · reading without cursor",
        &[
            ("Q / q", "Close book and return to its source"),
            (
                "← → / h l / PgUp PgDn",
                "Navigate pages; arrows pan a zoomed page in Single or Spread",
            ),
            ("↑ / ↓ · k / j", "Scroll by line in continuous mode"),
            ("Home / End", "First / last page"),
            ("+ / = / −", "Zoom in / zoom in / zoom out"),
            (
                "Mouse wheel",
                "Scroll by the configured lines per tick in Scroll. Turn pages or pan in Single and Spread.",
            ),
            (
                "1 / 2 / 3",
                "Single page / two-page spread / continuous scroll",
            ),
            (
                "Tab · ↑ / ↓ · Enter",
                "Focus visible contents, choose an entry, open its page",
            ),
            ("← / → in contents", "Fold / expand a section"),
            (
                "n,F3 / N,F4 / F5",
                "PDF or DjVu with embedded text: next match / previous match / results",
            ),
            ("Ctrl+P", "Print the whole PDF"),
            (
                "F8 / Ctrl+left click",
                "Local PDF: find the LaTeX source with SyncTeX",
            ),
            (
                "Click / drag / triple click",
                "PDF text: select a word / range / text block",
            ),
            ("Ctrl+C", "Copy the PDF text selection"),
            (
                "Click link / Enter",
                "Follow a PDF link with the mouse or under the Vim cursor",
            ),
            (
                "Right click",
                "PDF text: copy, highlight, search, translate, define or add a note. Local SyncTeX also offers Go to source.",
            ),
            (
                "Esc in reading",
                "Hide the PDF search highlight or open the reading menu",
            ),
        ],
    );
    space_commands(&mut rows);
    section(
        &mut rows,
        "Vim · Space c in text books and PDFs with text",
        &[
            ("v / V", "Visual selection / logical line"),
            (
                "y",
                "Copy selection in Visual; begin copy operator in Normal",
            ),
            (
                "Esc",
                "Clear selection / pending command; in idle Normal return to reading",
            ),
            (
                "h j k l / arrows",
                "Move the cursor; j/k follow visible text lines",
            ),
            ("{ / }", "Previous / next paragraph (PDF: text block)"),
            ("w b e / 0 ^ $", "Words / logical line edges"),
            ("Home / End", "Move to the start / end of the logical line"),
            (
                "W B E",
                "Next / previous / end of whitespace-separated WORD",
            ),
            (
                "f F t T + character",
                "Find on this line; t/T stop before/after the character",
            ),
            ("; / ,", "Repeat character search / reverse direction"),
            ("gj gk / g0 g$", "Move by visible rows / to their edges"),
            ("gg / G", "Start / end (PDF: current page)"),
            (
                "yiw / yaw / yip yap",
                "Copy word / word with space / paragraph",
            ),
            ("yiW / yaW", "Copy WORD / WORD with adjacent space"),
            ("yf… yt… yF… yT…", "Copy through a character motion"),
            (
                "i… / a… after y or v",
                "Inner / around quotes or () [] {} <>; b/B = ()/{}",
            ),
            (
                "yw / ye / yy / y$",
                "Copy through a motion; yy copies a logical line",
            ),
            ("3yw / y3w", "Copy three words"),
            (
                "viw / vaw / vip vap / gv",
                "Select word / word with space / paragraph / previous selection",
            ),
            (
                "/ ? / n N",
                "Search forward / backward; next / previous match",
            ),
            ("ma / 'a / `a", "Set named mark a / return to it"),
            ("Ctrl+O / Ctrl+I or Tab", "Jump back / forward"),
            ("K", "Dictionary for word or selection"),
        ],
    );
    section(
        &mut rows,
        "Panels & editors",
        &[
            (
                "Y / C",
                "Highlights & notes: copy plain text / copy a Markdown citation with a local return link",
            ),
            ("Esc", "Close a panel or cancel note edits"),
            (
                "Ctrl+S or Ctrl+Enter / Enter",
                "Note editor: save / new line",
            ),
            (
                "Tab / Shift+Tab",
                "Note editor: next / previous highlight color",
            ),
            (
                "Tab / Shift+Tab / Enter",
                "Footnote: next link / previous link / follow",
            ),
            (
                "Enter / Del",
                "Bookmarks: open the selected bookmark / remove it",
            ),
            (
                "/ N H Y Del E",
                "Annotation list: filter / edit / color / copy / delete / export",
            ),
            (
                "P L S Y N R",
                "Lookup result: provider / target language / source language / copy / note / retry",
            ),
            (
                "Tab / Ctrl+U",
                "Text search: switch between exact phrase and any whole word / clear the query",
            ),
            (
                "↑ ↓ / Enter",
                "Text search: preview matches / open the selected passage",
            ),
            (
                "Arrows / PgUp PgDn / Home End",
                "Table viewer: pan / scroll a page / jump to the first or last row",
            ),
            (
                "+ = / - / arrows / o",
                "Illustration viewer: zoom in / zoom out / pan when zoomed / open externally",
            ),
            ("1 / 2 / 3", "Page layout: single page / spread / scroll"),
            (
                "F / A / H",
                "Text layout: full width / alignment / hyphenation (H in EPUB and FB2)",
            ),
            (
                "+ = → / − ← / 0",
                "Fixed page zoom panel: zoom in / zoom out / fit page (fit width in Scroll)",
            ),
            (
                "[ ]",
                "Fixed page zoom panel: gap between facing pages or vertical gap in Scroll",
            ),
            ("[ ] / { }", "Page layout: change text width / column gap"),
        ],
    );
    let (active, legacy) = crate::keymap::active();
    let mut aliases = active.descriptions(&legacy).peekable();
    if aliases.peek().is_some() {
        rows.push(Entry::Section("Configured key aliases".into()));
        rows.extend(aliases.map(|(from, to)| key(&from, &to)));
    }
    if !legacy.is_empty() {
        rows.push(Entry::Section("Your text reader bindings".into()));
        rows.extend(legacy.iter().map(|(k, action)| key(&k.to_string(), action)));
    }
    rows
}

#[derive(Default)]
pub(super) struct Guide {
    filter: filter::Filter,
    offset: usize,
    max: usize,
    // Physical scroll position and mouse target of each section.
    sections: Vec<(usize, Rect)>,
}

impl Guide {
    pub fn scroll(&mut self, amount: isize) {
        self.offset = self.offset.saturating_add_signed(amount).min(self.max);
    }

    pub fn section(&mut self, next: bool) {
        let mut rows = self.sections.iter().map(|(start, _)| *start);
        self.offset = if next {
            rows.find(|&n| n > self.offset).unwrap_or(self.max)
        } else {
            rows.rfind(|&n| n < self.offset).unwrap_or(0)
        };
    }

    pub fn filtering(&self) -> bool {
        self.filter.active()
    }

    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.offset = 0;
    }

    pub fn filter_input(&mut self, e: &Event) -> bool {
        if self.filter.input(e) {
            self.offset = 0;
            true
        } else {
            false
        }
    }

    pub fn click(&mut self, pos: Position) -> bool {
        if self.filter.click(pos) {
            return true;
        }
        let Some((row, _)) = self.sections.iter().find(|(_, r)| r.contains(pos)) else {
            return false;
        };
        self.filter.finish();
        self.offset = *row;
        true
    }

    pub fn draw(&mut self, f: &mut Frame, area: Rect, entries: &[Entry]) {
        self.sections.clear();
        if area.is_empty() {
            return;
        }
        let matches = self.filter.matching(entries);
        let count = matches
            .iter()
            .filter(|e| matches!(e, Entry::Key(..)))
            .count();
        self.filter
            .draw(f, Rect::new(area.x, area.y, area.width, 1), count);
        let gap = 1 + u16::from(area.height >= 18);
        let area = Rect::new(
            area.x,
            area.y + gap,
            area.width,
            area.height.saturating_sub(gap),
        );
        if area.is_empty() {
            return;
        }
        if count == 0 {
            f.render_widget(Paragraph::new(" No matching shortcuts.").dim(), area);
            self.max = 0;
            return;
        }
        let rail = if area.width >= 96 && area.height >= 12 {
            26
        } else {
            0
        };
        let pad = u16::from(area.width >= 8);
        let x = area.x + rail + pad;
        let width = area.width - rail - 2 * pad;
        let stacked = width < 32;
        let wrap = Wrap { trim: true };
        let cap = cap_style();
        let key_width = entries
            .iter()
            .filter_map(|e| match e {
                Entry::Key(k, _) => Some(keycaps(k, cap).width() as u16),
                _ => None,
            })
            .max()
            .unwrap_or(0)
            .min(width / 2);
        let desc_x = if stacked {
            2.min(width.saturating_sub(1))
        } else {
            (key_width + 2).min(width.saturating_sub(1))
        };
        let desc_w = width - desc_x;
        // Use the same wrapped heights for drawing, jumps and wheel scrolling.
        let mut row = 0;
        let mut blocks = Vec::new();
        let mut headings = Vec::new();
        for e in matches {
            match e {
                Entry::Section(title) => {
                    if row != 0 {
                        row += 1;
                    }
                    headings.push((row, title.as_str()));
                    let title = format!("▎ {} ", title.to_uppercase());
                    let rule = "─".repeat(
                        usize::from(width).saturating_sub(Line::from(title.as_str()).width()),
                    );
                    let line = Line::from(vec![
                        Span::styled(title, Style::new().cyan().bold()),
                        Span::styled(rule, Style::new().cyan().dim()),
                    ]);
                    blocks.push((Paragraph::new(line), x, width, row, 1));
                    row += 1;
                }
                Entry::Key(k, description) => {
                    let keys = Paragraph::new(keycaps(k, cap)).wrap(Wrap { trim: false });
                    let kw = if stacked { width } else { key_width };
                    let kh = keys.line_count(kw).max(1);
                    let text = Paragraph::new(description.as_str()).wrap(wrap);
                    let dh = text.line_count(desc_w).max(1);
                    blocks.push((keys, x, kw, row, kh));
                    blocks.push((
                        text,
                        x + desc_x,
                        desc_w,
                        row + if stacked { kh } else { 0 },
                        dh,
                    ));
                    row += if stacked { kh + dh } else { kh.max(dh) };
                }
            }
        }
        self.max = row
            .saturating_sub(usize::from(area.height))
            .max(headings.last().map_or(0, |(y, _)| *y));
        self.offset = self.offset.min(self.max);
        let active = headings
            .partition_point(|(y, _)| *y <= self.offset)
            .saturating_sub(1);
        if rail > 0 {
            f.render_widget(
                Paragraph::new("Sections").bold(),
                Rect::new(area.x + 1, area.y, rail - 3, 1),
            );
            for y in area.y..area.bottom() {
                f.render_widget(
                    Paragraph::new("│").dim(),
                    Rect::new(area.x + rail - 2, y, 1, 1),
                );
            }
        }
        for (i, (start, label)) in headings.into_iter().enumerate() {
            let mut hit = Rect::default();
            if rail > 0 && i + 2 < usize::from(area.height) {
                hit = Rect::new(area.x + 1, area.y + i as u16 + 2, rail - 4, 1);
                let label = if label == "Your text reader bindings" {
                    "Your bindings"
                } else {
                    label
                };
                let row = if i == active {
                    Paragraph::new(format!("▸ {label}")).cyan().bold()
                } else {
                    Paragraph::new(format!("  {label}"))
                };
                f.render_widget(row, hit);
            }
            self.sections.push((start, hit));
        }
        for (p, x, w, y, h) in blocks {
            let from = y.max(self.offset);
            let to = (y + h).min(self.offset + usize::from(area.height));
            if from < to {
                f.render_widget(
                    p.scroll(((from - y) as u16, 0)),
                    Rect::new(
                        x,
                        area.y + (from - self.offset) as u16,
                        w,
                        (to - from) as u16,
                    ),
                );
            }
        }
    }
}

fn keycaps(keys: &str, style: Style) -> Line<'static> {
    let mut spans = vec![];
    for k in keys.split(" / ") {
        if !spans.is_empty() {
            spans.push(Span::raw(" "));
        }
        spans.push(Span::styled(format!(" {k} "), style));
    }
    Line::from(spans)
}

fn cap_style() -> Style {
    if std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) {
        return Style::new().reversed();
    }
    let palette = crate::settings::interface_palette();
    if palette.0 == "terminal" {
        return Style::new().cyan().reversed();
    }
    let (fg, bg, accent) = palette.colors();
    let (Color::Rgb(r, g, b), Color::Rgb(ar, ag, ab)) = (bg, accent) else {
        return Style::new().bold();
    };
    let tint = |bg: u8, ink: u8| ((u16::from(bg) * 4 + u16::from(ink)) / 5) as u8;
    Style::new()
        .fg(fg)
        .bg(Color::Rgb(tint(r, ar), tint(g, ag), tint(b, ab)))
        .bold()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn global_space_reference_covers_each_menu_and_labels_format_specific_bindings() {
        let guide = entries();
        let group = |title: &str| -> Vec<_> {
            guide
                .iter()
                .skip_while(|e| !matches!(e, Entry::Section(s) if s == title))
                .skip(1)
                .take_while(|e| matches!(e, Entry::Key(..)))
                .filter_map(|e| match e {
                    Entry::Key(k, a) => Some((k.as_str(), a.as_str())),
                    _ => None,
                })
                .collect()
        };
        let shelves = group("Space · libraries");
        for (k, a) in crate::leader::help(Keys::Shelf) {
            assert!(shelves.contains(&(k.as_str(), a.as_str())));
        }
        let readers = group("Space · readers");
        for (format, name) in READER_FORMATS {
            for (k, a) in crate::leader::help(format) {
                assert!(
                    readers.iter().any(|&(keys, description)| {
                        let (action, scope) =
                            description.split_once(" · ").unwrap_or((description, ""));
                        keys == k
                            && action == a
                            && (scope.is_empty() || scope.split(", ").any(|f| f == name))
                    }),
                    "{k} ({name}): {a}"
                );
            }
        }
        assert!(readers.contains(&("Space r v", "Formatted / source · Markdown")));
        assert!(readers.contains(&("Space P", "Print document… · PDF")));
        assert_eq!(
            readers.iter().filter(|&&(k, _)| k == "Space l w").count(),
            1
        );
        assert!(readers.contains(&("Space l w", "Width & spacing")));
    }
}
