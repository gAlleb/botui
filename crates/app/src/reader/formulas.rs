//! Typeset visible display equations. The existing addressable rows remain in
//! the pager for fallback, interaction, search and saved range annotations.
use super::{search::Search, study::Study};
use crate::{
    cover::{Picture, graphics_if_ready},
    settings::MathRendering,
    shelf::covers::Covers,
    theme::Theme,
};
use botui_core::{Document, TextAlignment, TextRange, Viewport, publisher::DisplayFormula};
use formulary::{Color, Item, LayoutOptions, MathFont};
use ratatui::{
    Frame,
    layout::{Rect, Size},
};
use ratatui_image::picker::ProtocolType;
use std::{
    collections::{HashMap, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    sync::Arc,
};

static FONT: &[u8] = include_bytes!("../../assets/stix/STIXTwoMath-Regular.otf");
type HitMap = Vec<(Rect, TextRange)>;

/// The geometry belongs to the text pager. A scrolled or oversized equation
/// can start partway through its band and end in the next column.
struct Placement<'a> {
    formula: &'a Arc<DisplayFormula>,
    area: Rect,
    skip: u16,
    total: u16,
}

// Keep cache space for every visible picture plus a small lookahead. Both
// paths must use the exact same geometry and paint key, including on resize.
const LOOKAHEAD: usize = 2;

#[derive(Clone, Copy)]
struct Raster {
    cell: Size,
    ink: [u8; 3],
    paper: Option<[u8; 3]>,
}

impl Raster {
    fn new(picker: &ratatui_image::picker::Picker, theme: Theme) -> Self {
        let size = picker.font_size();
        let cell = Size::new(size.width, size.height);
        let (paper, default_ink) = crate::settings::scan_colors(theme);
        let transparent =
            picker.protocol_type() == ProtocolType::Kitty && !crate::settings::opaque();
        let paper = (!transparent).then_some(paper);
        let ink = match theme.formula() {
            ratatui::style::Color::Rgb(r, g, b) => [r, g, b],
            _ => default_ink,
        };
        Self { cell, ink, paper }
    }

    fn request(
        self,
        cache: &mut Covers,
        formula: &Arc<DisplayFormula>,
        width: u16,
        total: u16,
        speculative: bool,
    ) -> Option<u64> {
        let Self { cell, ink, paper } = self;
        let w = u32::from(width) * u32::from(cell.width);
        let h = u32::from(total) * u32::from(cell.height);
        if w == 0 || h == 0 {
            return None;
        }
        let mut key = DefaultHasher::new();
        (
            formula.range.start.block,
            formula.range.start.byte,
            w,
            h,
            cell.width,
            cell.height,
            ink,
            paper,
        )
            .hash(&mut key);
        let id = key.finish();
        let source = formula.clone();
        cache.request_picture(id, speculative, move || {
            Ok(render(&source, w, h, cell, ink, paper))
        });
        Some(id)
    }
}

struct Marked {
    selection: Option<TextRange>,
    cursor: Option<botui_core::Anchor>,
    picture: Picture,
}

#[derive(Default)]
pub(super) struct Formulas {
    has_display: bool,
    waiting_for_graphics: bool,
    cache: Option<Covers>,
    visible: Vec<(Rect, HitMap)>,
    selected: HashMap<u64, Marked>,
}
impl Formulas {
    pub fn new(doc: &Document) -> Self {
        // Markdown swaps its styled chapter when the user toggles source view.
        // Its retained rendered chapter always describes the edition.
        let has_display = doc.markdown.as_ref().map_or_else(
            || {
                doc.styled
                    .values()
                    .any(|chapter| !chapter.formulas.is_empty())
            },
            |markdown| !markdown.rendered.formulas.is_empty(),
        );
        Self {
            has_display,
            ..Self::default()
        }
    }

    pub fn busy(&self) -> bool {
        self.waiting_for_graphics || self.cache.as_ref().is_some_and(Covers::busy)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn prefetch(
        &mut self,
        doc: &Document,
        pager: &botui_core::Pager,
        text: Rect,
        theme: Theme,
        mode: MathRendering,
        study: &Study,
        search: &Search,
    ) {
        if !self.has_display || self.busy() || mode == MathRendering::Text || study.normal {
            return;
        }
        let Some(view) = pager.next_viewport() else {
            return;
        };
        let requests = visible_formulas(doc, &view, text, study, search, None);
        if requests.is_empty() {
            return;
        }
        let Some(picker) = graphics_if_ready() else {
            self.waiting_for_graphics = true;
            return;
        };
        if picker.protocol_type() == ProtocolType::Halfblocks {
            return;
        }
        let raster = Raster::new(&picker, theme);
        let cache = self.cache.get_or_insert_with(|| Covers::with_capacity(8));
        // Covers admits a single speculative job when idle. Subsequent
        // frames can fill the second slot after the first raster is ready.
        for p in requests.into_iter().take(LOOKAHEAD) {
            raster.request(cache, p.formula, p.area.width, p.total, true);
            if cache.busy() {
                break;
            }
        }
        // Clear this frame's interest. After a jump or resize the normal
        // visible pass discards obsolete queued requests.
        cache.finish_frame();
    }

    pub fn map(&self, study: &mut Study) {
        for (area, hits) in &self.visible {
            study.replace_formula_cells(*area, hits);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        frame: &mut Frame,
        doc: &Document,
        view: &Viewport<'_>,
        has_equation_rows: bool,
        text: Rect,
        theme: Theme,
        mode: MathRendering,
        alignment: TextAlignment,
        study: &Study,
        search: &Search,
        flash: Option<TextRange>,
    ) {
        if !self.has_display {
            return;
        }
        self.waiting_for_graphics = false;
        self.visible.clear();
        if let Some(cache) = &mut self.cache {
            cache.collect();
        }
        // Search and keyboard navigation use the source-addressed terminal layout.
        if !has_equation_rows || mode == MathRendering::Text || study.normal {
            if let Some(cache) = &mut self.cache {
                cache.finish_frame();
            }
            self.selected.clear();
            return;
        }
        let requests = visible_formulas(doc, view, text, study, search, flash);
        if requests.is_empty() {
            if let Some(cache) = &mut self.cache {
                cache.finish_frame();
            }
            self.selected.clear();
            return;
        }
        let Some(picker) = graphics_if_ready() else {
            self.waiting_for_graphics = true;
            return;
        };
        if picker.protocol_type() == ProtocolType::Halfblocks {
            return;
        }
        let raster = Raster::new(&picker, theme);
        let cell = raster.cell;
        let cache = self.cache.get_or_insert_with(|| Covers::with_capacity(8));
        cache.fit_visible(requests.len() + LOOKAHEAD);
        let mut marked_visible = Vec::new();
        for Placement {
            formula,
            area,
            skip,
            total,
        } in requests
        {
            let Some(id) = raster.request(cache, formula, area.width, total, false) else {
                continue;
            };
            let Some(picture) = cache.image(id) else {
                continue;
            };
            let selection = study.selection.filter(|r| r.intersects(formula.range));
            let cursor = study.cursor.filter(|a| formula.range.contains(*a));
            let painted = if selection.is_some() || cursor.is_some() {
                marked_visible.push(id);
                let entry = self.selected.entry(id);
                let make = || {
                    let marks = picture
                        .formula_hits
                        .iter()
                        .filter(|(_, r)| {
                            selection.is_some_and(|s| s.intersects(*r))
                                || cursor.is_some_and(|a| r.contains(a))
                        })
                        .map(|(b, _)| (*b, [99, 141, 208]))
                        .collect::<Vec<_>>();
                    Marked {
                        selection,
                        cursor,
                        picture: picture.marked(&marks),
                    }
                };
                let entry = entry.or_insert_with(make);
                if entry.selection != selection || entry.cursor != cursor {
                    *entry = make();
                }
                &entry.picture
            } else {
                picture
            };
            let (w, h) = picture.dimensions();
            let cols = (w / u32::from(cell.width)) as u16;
            let rows = (h / u32::from(cell.height)) as u16;
            let offset = total.saturating_sub(rows) / 2;
            let start = offset.max(skip);
            let end = (offset + rows).min(skip + area.height);
            let full_area = area;
            if start >= end {
                clear_rows(frame, full_area, theme);
                self.visible.push((full_area, Vec::new()));
                continue;
            }
            let spare = area.width.saturating_sub(cols);
            let left = match alignment {
                TextAlignment::Left => 0,
                TextAlignment::Right => spare,
                _ => spare / 2,
            };
            let area = Rect::new(
                area.x.saturating_add(left),
                area.y.saturating_add(start - skip),
                cols,
                end - start,
            );
            let skip = start - offset;
            let total = rows;
            let Some(visible) = painted.draw_formula(frame, area, &picker, skip, total) else {
                continue;
            };
            // Only erase the fallback once the image has a visible placement.
            // Inline Kitty and Sixel own the cells inside that placement.
            for rest in [
                Rect::new(
                    full_area.x,
                    full_area.y,
                    full_area.width,
                    visible.y - full_area.y,
                ),
                Rect::new(
                    full_area.x,
                    visible.y,
                    visible.x - full_area.x,
                    visible.height,
                ),
                Rect::new(
                    visible.right(),
                    visible.y,
                    full_area.right() - visible.right(),
                    visible.height,
                ),
                Rect::new(
                    full_area.x,
                    visible.bottom(),
                    full_area.width,
                    full_area.bottom() - visible.bottom(),
                ),
            ] {
                clear_rows(frame, rest, theme);
            }
            let hits = hit_cells(&picture.formula_hits, visible, total, skip);
            self.visible.push((full_area, hits));
        }
        self.selected.retain(|key, _| marked_visible.contains(key));
        cache.finish_frame();
    }
}

/// SGR mouse events address a cell, even where two adjacent glyphs share it.
/// Resolve that ambiguity using the center of the original raster glyphs.
fn hit_cells(glyphs: &[([f32; 4], TextRange)], area: Rect, total: u16, skip: u16) -> HitMap {
    let mut cells = vec![None; usize::from(area.width) * usize::from(area.height)];
    for &(r, source) in glyphs {
        let left = r[0] * f32::from(area.width);
        let right = r[2] * f32::from(area.width);
        let top = r[1] * f32::from(total) - f32::from(skip);
        let bottom = r[3] * f32::from(total) - f32::from(skip);
        let (cx, cy) = ((left + right) * 0.5, (top + bottom) * 0.5);
        for y in top.floor() as u16..(bottom.ceil() as u16).min(area.height) {
            for x in left.floor() as u16..(right.ceil() as u16).min(area.width) {
                let dx = f32::from(x) + 0.5 - cx;
                let dy = f32::from(y) + 0.5 - cy;
                let distance = dx * dx + dy * dy;
                let i = usize::from(y) * usize::from(area.width) + usize::from(x);
                if cells[i].is_none_or(|(score, _)| distance < score) {
                    cells[i] = Some((distance, source));
                }
            }
        }
    }
    area.positions()
        .zip(cells)
        .filter_map(|(p, hit)| Some((Rect::new(p.x, p.y, 1, 1), hit?.1)))
        .collect()
}

fn clear_rows(frame: &mut Frame, area: Rect, theme: Theme) {
    let mut style = theme.style();
    if !crate::settings::opaque() {
        style.bg = Some(ratatui::style::Color::Reset);
    }
    frame.render_widget(ratatui::widgets::Clear, area);
    frame.buffer_mut().set_style(area, style);
}

fn visible_formulas<'a>(
    doc: &'a Document,
    view: &Viewport<'_>,
    text: Rect,
    study: &Study,
    search: &Search,
    flash: Option<TextRange>,
) -> Vec<Placement<'a>> {
    let mut requests = Vec::new();
    for col in 0..view.columns() {
        let lines = view.lines(col);
        let rows = &lines[..lines.len().min(usize::from(text.height))];
        let mut y = 0;
        while let Some(line) = rows.get(y) {
            let (skip, total) = line.equation;
            if total == 0 {
                y += 1;
                continue;
            }
            let count = usize::from(total.saturating_sub(skip))
                .max(1)
                .min(rows.len() - y);
            let group = &rows[y..y + count];
            let top = y;
            y += count;
            if requests.len() >= 32
                || group
                    .iter()
                    .any(|l| !l.figures.is_empty() || !l.surfaces.is_empty())
            {
                continue;
            }
            let mut spans = group.iter().flat_map(|l| &l.spans).filter_map(|s| s.source);
            let Some(at) = spans.next() else { continue };
            let Some((_, chapter)) = doc.styled.range(..=at.block).next_back() else {
                continue;
            };
            let Some((_, formula)) = chapter.formulas.range(..=at).next_back() else {
                continue;
            };
            if !formula.range.contains(at)
                || !spans.all(|a| formula.range.contains(a))
                || flash.is_some_and(|r| r.intersects(formula.range))
                || group.iter().any(|row| search.marks_line(row))
                || study.notes.iter().any(|n| {
                    n.range().map_or_else(
                        || formula.range.contains(n.anchor()),
                        |r| r.intersects(formula.range),
                    )
                })
            {
                continue;
            }
            let area = Rect::new(
                text.x + col as u16 * (view.width() + view.gutter()),
                text.y + top as u16,
                view.width(),
                count as u16,
            );
            requests.push(Placement {
                formula,
                area,
                skip,
                total,
            });
        }
    }
    requests
}

fn render(
    formula: &DisplayFormula,
    width: u32,
    height: u32,
    cell: Size,
    ink: [u8; 3],
    paper: Option<[u8; 3]>,
) -> Option<Picture> {
    let tree = formulary::parse(&formula.markup).ok()?;
    if !tree.warnings.is_empty() || tree.has_arabic_text() {
        return None;
    }
    let font = MathFont::new(FONT, 0).ok()?;
    let em = f32::from(cell.height) * 0.86;
    let mut layout = formulary::layout(&tree, &font, &LayoutOptions { font_size: em });
    let svg_width = layout.width + 4.;
    let svg_height = layout.ascent + layout.descent + 4.;
    if !svg_width.is_finite() || !svg_height.is_finite() || layout.items.len() > 2048 {
        return None;
    }
    let scale = (width as f32 / svg_width)
        .min(height as f32 / svg_height)
        .min(1.);
    if scale < 0.65 {
        return None;
    }
    // Allocate only the cell-aligned ink area, including the SVG border.
    let width = ((svg_width * scale).ceil() as u32)
        .next_multiple_of(u32::from(cell.width))
        .min(width);
    let height = ((svg_height * scale).ceil() as u32)
        .next_multiple_of(u32::from(cell.height))
        .min(height);
    if u64::from(width) * u64::from(height) > 262_144 {
        return None;
    }
    let ox = (width as f32 - svg_width * scale) / 2.;
    let oy = (height as f32 - svg_height * scale) / 2.;
    let color = Color::rgb(ink[0], ink[1], ink[2]);
    let mut counts = vec![0; formula.tokens.len()];
    let owner = |c: Color| {
        usize::try_from(u32::from_be_bytes([0, c.r, c.g, c.b]))
            .ok()?
            .checked_sub(1)
    };
    for item in &layout.items {
        if let Item::Glyph { color: Some(c), .. } = item
            && let Some(idx) = owner(*c)
            && let Some(n) = counts.get_mut(idx)
        {
            *n += 1;
        }
    }
    let mut used = vec![0; counts.len()];
    let mut hits = Vec::new();
    for item in &mut layout.items {
        match item {
            Item::Glyph {
                id,
                x,
                y,
                size,
                advance,
                color: c,
                ..
            } => {
                if id.0 == 0 {
                    return None;
                }
                if let Some(idx) = c.and_then(owner)
                    && let Some(token) = formula.tokens.get(idx)
                {
                    let source = if counts[idx] == token.len() {
                        token[used[idx]]
                    } else {
                        token.iter().copied().reduce(TextRange::union)?
                    };
                    used[idx] += 1;
                    let x = ox + (2. + *x) * scale;
                    let baseline = oy + (2. + layout.ascent + *y) * scale;
                    hits.push((
                        [
                            x / width as f32,
                            (baseline - *size * 0.8 * scale) / height as f32,
                            (x + *advance * scale) / width as f32,
                            (baseline + *size * 0.2 * scale) / height as f32,
                        ],
                        source,
                    ));
                }
                *c = Some(color);
            }
            Item::Rule { color: c, .. } => *c = Some(color),
            _ => {}
        }
    }
    if hits.is_empty() {
        return None;
    }
    let svg = formulary::svg::to_svg(&layout, &font);
    let tree = resvg::usvg::Tree::from_str(&svg, &Default::default()).ok()?;
    use resvg::tiny_skia::{Pixmap, Transform};
    let mut surface = Pixmap::new(width, height)?;
    if let Some([r, g, b]) = paper {
        surface.fill(resvg::tiny_skia::Color::from_rgba8(r, g, b, 255));
    }
    resvg::render(
        &tree,
        Transform::from_row(scale, 0., 0., scale, ox, oy),
        &mut surface.as_mut(),
    );
    let pixels = if paper.is_some() {
        surface.take()
    } else {
        surface
            .pixels()
            .iter()
            .flat_map(|p| {
                let c = p.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect()
    };
    let mut picture = Picture::new(image::DynamicImage::ImageRgba8(image::RgbaImage::from_raw(
        width, height, pixels,
    )?));
    picture.formula_hits = hits;
    Some(picture)
}

#[cfg(test)]
mod tests {
    use super::*;
    use botui_core::Anchor;

    fn digit(byte: usize) -> TextRange {
        TextRange::new(
            Anchor { block: 1, byte },
            Anchor {
                block: 1,
                byte: byte + 1,
            },
        )
    }

    #[test]
    fn formula_detection_survives_opening_markdown_in_source_view() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("edition.md");
        for (contents, expected) in [("# Just prose", false), ("$$\n\\frac{1}{2}\n$$", true)] {
            std::fs::write(&path, contents).unwrap();
            let mut doc = botui_formats::open_document(&path).unwrap();
            assert_eq!(Formulas::new(&doc).has_display, expected);
            assert!(doc.toggle_markdown());
            assert!(doc.styled[&0].formulas.is_empty());
            assert_eq!(Formulas::new(&doc).has_display, expected);
        }
    }

    #[test]
    fn kitty_first_frame_places_the_formula_in_its_real_cell_grid() {
        let mut picker = ratatui_image::picker::Picker::halfblocks();
        picker.set_protocol_type(ProtocolType::Kitty);
        let cell = picker.font_size();
        let pic = Picture::new(image::DynamicImage::new_rgba8(
            u32::from(cell.width) * 5,
            u32::from(cell.height) * 3,
        ));
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 25)).unwrap();
        for frame_no in 0..2 {
            term.draw(|frame| {
                let area = Rect::new(5, 2, 5, 2);
                assert_eq!(pic.draw_formula(frame, area, &picker, 1, 3), Some(area));
                let head = frame.buffer_mut()[(5, 2)].symbol();
                assert_eq!(head.contains("c=5,r=3"), frame_no == 0);
                assert!(!head.contains("a=p"));
                assert!(head.contains('\u{10eeee}'));
            })
            .unwrap();
        }
    }

    #[test]
    fn fraction_raster_keeps_a_fixed_size_and_maps_both_rows_of_digits() {
        let formula = DisplayFormula {
            markup: r##"<math display="block"><mfrac><mn mathcolor="#000001">71</mn><mn mathcolor="#000002">293</mn></mfrac></math>"##.into(),
            range: digit(0).union(digit(4)),
            tokens: vec![vec![digit(0), digit(1)], vec![digit(2), digit(3), digit(4)]],
        };
        let cell = Size::new(10, 20);
        let picture = render(&formula, 600, 60, cell, [230; 3], None).unwrap();
        let wider = render(&formula, 2000, 60, cell, [230; 3], Some([30; 3])).unwrap();
        let (w, h) = picture.dimensions();
        assert_eq!(wider.dimensions(), (w, h));
        assert!(w < 100 && h <= 60);
        let rgba = image::load_from_memory(&picture.illustration_png().unwrap())
            .unwrap()
            .to_rgba8();
        assert_eq!(rgba.get_pixel(0, 0).0[3], 0);
        assert!(rgba.pixels().any(|p| p.0[3] > 0));
        let cols = (w / 10) as u16;
        let rows = (h / 20) as u16;
        let grid = hit_cells(&picture.formula_hits, Rect::new(0, 0, cols, rows), rows, 0);
        for n in 0..5 {
            assert!(
                grid.iter().any(|(_, r)| *r == digit(n)),
                "missing digit {n}"
            );
        }
        let clipped = hit_cells(
            &picture.formula_hits,
            Rect::new(0, 0, cols, 1),
            rows,
            rows - 1,
        );
        assert!(clipped.iter().any(|(_, r)| *r == digit(3)));
        assert!(clipped.iter().all(|(_, r)| r.start.byte >= 2));
        assert!(render(&formula, 10, 20, cell, [0; 3], None).is_none());
    }
}
