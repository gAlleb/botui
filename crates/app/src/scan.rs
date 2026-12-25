//! A fixed page is addressed by its printed page index, never by a text offset.
mod annotations;
mod contents;
mod controls;
mod flow;
mod history;
pub(crate) mod layout;
mod menu;
mod pages;
mod paper;
mod reload;
mod search;
mod sixel;
mod text;
use crate::{
    AppTerminal, centered,
    cover::{Crop, graphics},
    shelf::background::Worker,
};
use botui_core::Anchor;
use botui_formats::FileKind;
use botui_store::Saved;
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use history::Location;
use ratatui::{
    layout::{Position, Rect},
    style::Stylize,
    widgets::{Clear, Paragraph},
};
use std::{io, path::Path, sync::mpsc::TryRecvError, time::Duration};

pub(super) enum Source {
    Local,
    Catalog,
    ImageBook(Box<botui_core::Document>),
}

pub(super) fn read_pages(
    term: &mut AppTerminal,
    path: &Path,
    kind: FileKind,
    notices: &mut Vec<String>,
    at: crate::ReadingStart<'_>,
    source: Source,
    mut live: Option<&mut crate::live_progress::Live>,
) -> io::Result<(
    Option<botui_bookorbit::progress::Move>,
    Option<f64>,
    crate::BookExit,
)> {
    let base = at.server;
    let pixel_mouse = crate::terminal_input::pixel_mouse::Session::new(kind == FileKind::Pdf);
    let _uploads = crate::cover::ScanGraphics;
    let mut watch = (matches!(source, Source::Local) && kind == FileKind::Pdf)
        .then(|| reload::Watch::new(path));
    let album = match source {
        Source::ImageBook(doc) => Some(doc),
        _ => None,
    };
    let worker = Worker::new();
    let editor_worker = Worker::new();
    let file_title = path.file_stem().unwrap_or_default().to_string_lossy();
    let mut book_title = album
        .as_ref()
        .map(|doc| &doc.title)
        .filter(|s| !s.is_empty())
        .cloned()
        .unwrap_or_else(|| file_title.to_string());
    let p = path.to_owned();
    let count_job = album
        .is_none()
        .then(|| worker.start(move |cancel| botui_fixed::page_info(&p, kind, cancel)));
    let mut store =
        crate::annotation_sync::store_for(path, live.as_ref().and_then(|p| p.annotations.as_ref()))
            .map_err(|e| notices.push(e.to_string()))
            .ok();
    let mut message = String::new();
    let prefs =
        crate::settings::book::BookSettings::effective_with_notice(store.as_ref(), |msg| {
            notices.push(msg.into());
            message = msg.into();
        })?;
    let comic = matches!(kind, FileKind::Cbz | FileKind::Cbr);
    let mut reading_theme = prefs.fixed_theme(comic);
    let mut exit = crate::BookExit::Close;
    let mut page_colors = prefs.page_colors();
    let mut zen = prefs.zen;
    let mut zen_progress = prefs.zen_progress;
    let mut zen_full_height = prefs.zen_full_height;
    let mut sidebar = contents::Contents::default();
    let mut splitter =
        crate::splitter::Splitter::new(crate::splitter::Pane::Contents, prefs.contents_width);
    let outline_path = path.to_owned();
    let mut outline_job = album
        .is_none()
        .then(|| worker.start(move |cancel| botui_fixed::outline(&outline_path, kind, cancel)));
    let plates = album.map(|doc| {
        if kind == FileKind::Epub {
            sidebar.set_epub_spine(doc.epub_spine);
        }
        let mut depths = Vec::new();
        for e in &doc.contents {
            depths.push(e.parent.map_or(0, |p| depths[p] + 1));
        }
        sidebar.set_outline(
            doc.contents
                .into_iter()
                .enumerate()
                .filter_map(|(i, entry)| {
                    Some(botui_fixed::OutlineEntry {
                        page: entry.anchor()?.block as u32 + 1,
                        title: entry.title,
                        depth: depths[i],
                    })
                })
                .collect(),
        );
        std::sync::Arc::<[String]>::from(doc.image_pages)
    });
    let mut total = plates.as_ref().map(|p| p.len() as u32);
    let mut crop = Crop {
        percent: prefs.scan_zoom.unwrap_or(100).clamp(25, 400),
        ..Crop::default()
    };
    let initial_zoom = crop.percent;
    let mut source_job: Option<crate::shelf::background::Ticket<io::Result<String>>> = None;
    let mut reveal: Option<botui_store::PdfRegion> = None;
    let mut scroll_gap = prefs.scan_scroll_gap.unwrap_or(0).min(32);
    let mut gap = prefs.scan_gap.unwrap_or(2).min(32);
    let mut dialog: Option<controls::Dialog> = None;
    let saved = store.as_ref().and_then(|s| {
        s.load()
            .map_err(|e| notices.push(e.to_string()))
            .ok()
            .flatten()
    });
    let mut n = saved.as_ref().map_or(1, |s| {
        u32::try_from(s.anchor.block).unwrap_or(0).saturating_add(1)
    });
    if let Some(page) = base.and_then(|p| p.text.page) {
        n = page.max(1);
    }
    if base.is_some_and(|p| p.percentage == 0. && p.text.cfi.is_none() && p.text.page.is_none()) {
        n = 1;
    }
    if let Some(target) = at.jump {
        n = target.block as u32 + 1;
    }
    if let Some(count) = total {
        n = n.clamp(1, count);
    }
    let mut opened = std::time::Instant::now();
    let start = n;
    let mut scroll_lines = i32::from(prefs.scroll_lines.unwrap_or(1).clamp(1, 12));
    let mut spread = saved
        .as_ref()
        .map_or(prefs.reading_layout.as_deref() == Some("spread"), |s| {
            s.spread
        });
    let mut scrolling = saved
        .as_ref()
        .map_or(prefs.reading_layout.as_deref() == Some("scroll"), |s| {
            s.scrolling
        });
    if let Some(mode) = prefs.reading_layout.as_deref().filter(|m| *m != "auto") {
        spread = mode == "spread";
        scrolling = mode == "scroll";
    }
    let mut offset = saved
        .as_ref()
        .filter(|s| s.anchor.block + 1 == n as usize)
        .map_or(0, |s| s.scan_offset);
    let fresh =
        base.is_some_and(|p| p.percentage == 0. && p.text.page.is_none() && p.text.cfi.is_none());
    if at.jump.is_some() {
        offset = if scrolling { at.scan_offset } else { 0 };
    } else if fresh {
        offset = 0;
    }
    let mut finished = !fresh && saved.as_ref().is_some_and(|s| s.finished);
    let initial_finished = finished;
    let mut initial_offset = offset;
    let mut observed = (n, offset, finished);
    let mut checkpoint = saved.unwrap_or_else(|| Saved {
        theme: "terminal".into(),
        ..Saved::default()
    });
    prefs.apply_fixed_theme(&mut checkpoint.scan_appearance, comic);
    let mut pages = pages::Pages::new(checkpoint.scan_appearance, || match &plates {
        Some(members) => botui_fixed::PageReader::images(path, members.clone()),
        None => botui_fixed::PageReader::new(path, kind),
    });
    let mut last_save = opened;
    let mut save_failed = false;
    let mut end_visible;
    let mut finish_on_arrival = None;
    let mut search = search::Search::default();
    let mut history = history::History::default();
    let mut viewer = crate::cover_viewer::Viewer::default();
    let mut last_sheet: Option<(u32, u16, bool)> = None;
    let mut menu = false;
    let mut focus: usize = 0;
    let mut dirty = false;
    if let Some(target) = at.annotation {
        let note = target.resolve(store.as_ref())?;
        let region = note.page_region();
        let location = text::location(
            &region,
            crop,
            checkpoint.scan_appearance.quarter_turns,
            scrolling,
        );
        n = location.page;
        offset = location.offset;
        crop = location.crop;
        reveal = Some(region);
        dirty = at.jump.is_none();
        if !dirty {
            initial_offset = offset;
            observed = (n, offset, finished);
        }
    }
    let mut text = text::Text::new(store.as_ref());
    let mut annotation_sync = (kind == FileKind::Pdf)
        .then(|| live.as_ref().and_then(|l| l.annotations.clone()))
        .flatten()
        .map(|context| crate::annotation_sync::Live::pdf(context, path));

    let mut leader = crate::leader::Leader::new();
    let mut sixel: Option<sixel::Cache> = None;
    let mut motion = sixel::Motion::default();
    let mut palette: Option<crate::reader::theme_picker::Picker> = None;
    let selectable = kind == FileKind::Pdf && plates.is_none();
    let image_only = plates.is_some();
    let leader_context = if image_only {
        crate::leader::Context::Images
    } else if selectable {
        crate::leader::Context::Pdf
    } else {
        crate::leader::Context::Djvu
    };
    let menu_items: Vec<_> = menu::ITEMS
        .iter()
        .filter(|(_, _, action)| *action != 47 || selectable)
        .filter(|(_, _, action)| *action != 46 || watch.is_some())
        .filter(|(_, _, action)| !image_only || !matches!(action, 16 | 17 | 37 | 38))
        .collect();

    loop {
        text.toolbar.expire();
        if let Some(sync) = annotation_sync.as_mut()
            && sync.tick()
            && let Some(store) = &store
        {
            // Keep background sync status in Space a s, without replacing reader feedback.
            text.notes = store.notes()?;
        }
        let preview_theme = palette.as_ref().map_or(reading_theme, |p| p.preview());
        let _reading_dialogs = crate::settings::reader_dialogs(preview_theme);
        if selectable {
            text.poll(path);
            if let Some(region) = text.take_reveal() {
                let target = text::location(
                    &region,
                    crop,
                    checkpoint.scan_appearance.quarter_turns,
                    scrolling,
                );
                n = target.page;
                offset = target.offset;
                crop = target.crop;
                reveal = Some(region);
                dirty = true;
            }
        }
        if let Some(job) = &source_job {
            match job.receiver.try_recv() {
                Ok(result) => {
                    message = result.unwrap_or_else(|e| format!("SyncTeX: {e}"));
                    text.message.clone_from(&message);
                    source_job = None;
                }
                Err(TryRecvError::Disconnected) => source_job = None,
                Err(TryRecvError::Empty) => (),
            }
        }
        if let Some(msg) = viewer.collect() {
            message = msg;
        }
        if total.is_none()
            && let Some(count_job) = &count_job
        {
            match count_job.receiver.try_recv() {
                Ok(result) => {
                    let (count, title) = result?;
                    if let Some(title) = title {
                        book_title = title;
                    }
                    n = n.clamp(1, count);
                    total = Some(count);
                }
                Err(TryRecvError::Empty) => (),
                Err(TryRecvError::Disconnected) => {
                    return Err(io::Error::other("Page count interrupted"));
                }
            }
        }
        if let Some(job) = &outline_job {
            match job.receiver.try_recv() {
                Ok(result) => {
                    sidebar.set_outline(result.unwrap_or_default());
                    outline_job = None;
                }
                Err(TryRecvError::Disconnected) => outline_job = None,
                Err(TryRecvError::Empty) => (),
            }
        }
        if let Some(result) = search.poll(n, text.search_origin(), text.search_forward()) {
            match result {
                Ok(page) => {
                    if let Some(page) = page {
                        let previous = Location {
                            page: n,
                            offset,
                            crop,
                        };
                        n = page;
                        offset = 0;
                        crop.x = 128;
                        crop.y = 0;
                        if let Some(region) = search.reveal(&mut text) {
                            let target = text::location(
                                &region,
                                crop,
                                checkpoint.scan_appearance.quarter_turns,
                                scrolling,
                            );
                            crop = target.crop;
                            offset = target.offset;
                            reveal = Some(region);
                        }
                        history.record(
                            previous,
                            Location {
                                page: n,
                                offset,
                                crop,
                            },
                        );
                        dirty = true;
                    }
                    message = search.status();
                }
                Err(e) => message = e.to_string(),
            }
            // The text-mode footer occupies the feedback row; keep search
            // results/errors visible there too, rather than behind its controls.
            text.message.clone_from(&message);
        }
        let screen = term.size()?;
        let show_progress = zen && zen_progress && !zen_full_height && screen.height > 1;
        let (sidebar_area, content) = splitter.layout(
            Rect::new(
                0,
                0,
                screen.width,
                screen.height.saturating_sub(u16::from(!zen)),
            ),
            !zen && screen.width >= 78,
        );
        let contents_popup = screen.width < 78 && sidebar.focused();
        let reading_frame =
            crate::appearance::ReadingFrame::new(content, zen, zen_progress && !zen_full_height)
                .with_focus(!sidebar_area.is_empty() && !sidebar.focused());
        let area = crate::reader::controls::reading_area(
            reading_frame.inner,
            Rect::new(0, 0, screen.width, screen.height),
            zen && zen_full_height,
        );
        let available = area.width;
        let cols = if !scrolling && spread && total != Some(1) && available >= 68 {
            2u16
        } else {
            1
        };
        let mut picker = graphics();
        let size = picker.font_size();
        pixel_mouse.size(size.width, size.height);
        if picker.protocol_type() == ratatui_image::picker::ProtocolType::Sixel {
            sixel.get_or_insert_with(sixel::Cache::new).poll();
        }
        let side = (available / cols)
            .saturating_mul(size.width)
            .max(area.height.saturating_mul(size.height))
            .clamp(240, 1600);
        let side = if kind == FileKind::Pdf {
            let width = u32::from(crop.fit(area, false).width) * u32::from(size.width);
            let target = if scrolling {
                let (w, h) = pages.dimensions(n).unwrap_or((1, 1));
                width.saturating_mul(h.max(w)).div_ceil(w.max(1))
            } else {
                u32::from(
                    (available / cols)
                        .saturating_mul(size.width)
                        .max(area.height.saturating_mul(size.height)),
                )
            };
            (target.saturating_mul(u32::from(crop.percent.max(100))) / 100)
                .clamp(240, botui_fixed::MAX_PDF_SIDE.into()) as u16
        } else {
            (u32::from(side) * u32::from(crop.percent.max(100)) / 100).min(1920) as u16
        };
        let mut appearance = checkpoint.scan_appearance;
        if let Some(mode) = palette.as_ref().and_then(|p| p.colors) {
            mode.apply(&mut appearance);
        }
        let paper = appearance
            .terminal_paper
            .then(|| paper::Paper::for_reader(picker.protocol_type(), preview_theme));
        // A scaled page may end partway through a terminal cell. The block
        // renderer drops alpha there, so pad that fraction with the same paper.
        picker.set_background_color(paper.and_then(|p| p.cell_padding(picker.protocol_type())));
        if let Some(cache) = &mut sixel {
            cache.set_paper(paper.map(paper::Paper::background));
        }
        pages.configure(appearance, paper);
        pages.poll();
        if reveal.as_ref().is_some_and(|region| region.page != n) {
            reveal = None;
        }
        if !scrolling
            && pages.get(n).is_some()
            && let Some(region) = reveal.take()
        {
            let dimensions: Vec<_> = (0..cols)
                .map(|i| pages.dimensions(n + u32::from(i)).unwrap_or((600, 800)))
                .collect();
            crop = layout::reveal(
                area,
                ratatui::layout::Size::new(size.width, size.height),
                &dimensions,
                gap,
                crop,
                text::rotate(region.bounds, appearance.quarter_turns),
                picker.protocol_type() == ratatui_image::picker::ProtocolType::Sixel,
            );
        }
        let view = flow::Viewport {
            gap: scroll_gap,
            side,
            width: crop.fit(area, false).width,
            height: area.height,
            picker: &picker,
            crop,
            count: total.unwrap_or(0),
        };
        if scrolling && total.is_some() && pages.get(n).is_some() && reveal.take().is_some() {
            offset = view.strip(&pages).page_offset(n, offset);
        }
        if let Some(count) = total {
            // Smaller sheets (especially landscape slides) can fit more than a spread.
            // Keep every visible slice, then prefetch two neighbours off screen.
            let visible = if scrolling {
                view.strip(&pages).parts(n, offset).count().max(1) as u16
            } else {
                cols
            };
            pages.update(
                n,
                count,
                visible,
                side,
                scrolling.then_some((&picker, view.width, crop)),
            );
        }
        let strip = view.strip(&pages);
        if scrolling && motion.busy() && sixel.as_ref().is_some_and(sixel::Cache::settled) {
            let rows = motion.step(view.height);
            strip.shift(&mut n, &mut offset, rows);
            if rows > 0 && strip.end(n, offset) {
                finished = true;
            }
            dirty = true;
        }
        let (shown, shown_offset) = if pages.get(n).is_some() {
            last_sheet = Some((n, offset, scrolling));
            (n, offset)
        } else if pages.error(n, side).is_none()
            && let Some((p, o, flow)) = last_sheet
            && flow == scrolling
            && pages.get(p).is_some()
        {
            (p, o)
        } else {
            (n, offset)
        };
        end_visible = if scrolling {
            strip.end(n, offset)
        } else {
            total.is_some_and(|t| {
                n.saturating_add(u32::from(cols)) > t && (n..=t).all(|p| pages.get(p).is_some())
            })
        };
        if finish_on_arrival == Some(n) && end_visible {
            finished = true;
            dirty = true;
            finish_on_arrival = None;
        }
        if let Some(sync) = live.as_mut()
            && let Some(count) = total
            && base.is_some_and(|p| p.text.cfi.is_none())
        {
            if observed != (n, offset, finished) {
                observed = (n, offset, finished);
                sync.moved(Some(botui_bookorbit::progress::Move {
                    target: botui_bookorbit::progress::Target::Page(n),
                    percentage: scan_percent(n, offset, count, scrolling, finished && end_visible),
                }));
            }
            sync.tick(term)?;
            if sync.reopen {
                break;
            }
        }
        checkpoint.anchor = Anchor {
            block: n.saturating_sub(1) as usize,
            byte: 0,
        };
        checkpoint.spread = spread;
        checkpoint.scrolling = scrolling;
        checkpoint.scan_offset = offset;
        checkpoint.finished = finished;
        let interval = Duration::from_millis(600);
        if dirty && last_save.elapsed() >= interval {
            if let Some(store) = &store {
                match store.save_position(&checkpoint) {
                    Ok(()) => save_failed = false,
                    Err(e) => {
                        save_failed = true;
                        message = format!("Could not save reading position: {e}");
                    }
                }
            }
            dirty = false;
            last_save = std::time::Instant::now();
        }
        let mut hits = vec![];
        let mut dialog_hits = Vec::new();
        let mut footer = [Rect::default(); 6];
        text.begin_frame();
        if selectable {
            let visible = if scrolling {
                strip.parts(shown, shown_offset).count() as u32
            } else {
                u32::from(cols)
            };
            text.prepare_marks(
                &pages,
                shown..shown.saturating_add(visible),
                appearance.quarter_turns,
            );
        }
        if let Some(cache) = &mut sixel {
            cache.begin_frame();
        }
        let rendered = term.draw_frame(|f| {
            let screen = f.area();
            if !contents_popup {
                sidebar.draw(f, sidebar_area, shown, total.unwrap_or(0));
            }
            let section = if (!zen || show_progress) && !comic {
                sidebar.section_position(
                    shown,
                    scrolling.then_some(shown_offset),
                    total.unwrap_or(0),
                    finished && end_visible && shown == n,
                )
            } else {
                None
            };
            let position_in_border = !zen && reading_frame.has_border();
            let position = if !zen || show_progress {
                total.filter(|count| *count > 0).map(|count| {
                    crate::appearance::progress_label(
                        Some((shown as usize, count as usize)),
                        scan_percent(
                            shown,
                            shown_offset,
                            count,
                            scrolling,
                            finished && end_visible && shown == n,
                        ),
                    )
                })
            } else {
                None
            };
            let (caption, footer_position) = if zen || position_in_border {
                (position, None)
            } else {
                (None, position)
            };
            reading_frame.draw(
                f,
                Default::default(),
                reading_frame.has_border().then_some(book_title.as_str()),
                caption.as_deref(),
                section,
            );
            if !zen && screen.height > 0 {
                let y = screen.bottom() - 1;
                let mut status = format!(" {}", kind.label());
                if let Some(position) = footer_position {
                    status.push_str(&format!("   ·   {position}"));
                    if let Some(section) = section {
                        status.push_str(&format!("   {}", section.compact_label()));
                    }
                }
                if shown != n {
                    status.push_str(&format!(" → {n}"));
                }
                if scrolling {
                    status.push_str(" · Scroll");
                    if crop.percent == 100 {
                        status.push_str(" · Fit width");
                    } else {
                        status.push_str(&format!(" · {}%", crop.percent));
                    }
                }
                let foot = Rect::new(screen.x, y, screen.width, 1);
                if !message.is_empty() {
                    status.clone_from(&message);
                }
                if menu {
                    f.render_widget(Paragraph::new(status).dim(), foot);
                } else {
                    let zoom = format!("{}%", crop.percent);
                    footer = crate::reader_footer::draw(
                        f,
                        foot,
                        Default::default(),
                        "",
                        &status,
                        [
                            ("Space z", "Zen"),
                            ("Space r p", "Page…"),
                            ("Space l w", &zoom),
                            ("Space m", "Menu"),
                            ("F2", "Settings"),
                            ("F1", "Help"),
                        ],
                    );
                }
            }
            if scrolling {
                strip.draw(f, area, shown, shown_offset, sixel.as_mut(), &text);
                if selectable {
                    for (number, skip, rows, y, take) in strip.parts(shown, shown_offset) {
                        if let Some(picture) = pages.get(number) {
                            text.strip(
                                number,
                                picture,
                                Rect::new(
                                    area.x + (area.width - view.width) / 2,
                                    area.y + y,
                                    view.width,
                                    take,
                                ),
                                crop,
                                (skip, rows),
                                appearance.quarter_turns,
                            );
                        }
                    }
                }
            } else {
                let dimensions: Vec<_> = (0..cols)
                    .map(|i| pages.dimensions(shown + u32::from(i)).unwrap_or((600, 800)))
                    .collect();
                for (i, placement) in layout::pages(
                    area,
                    ratatui::layout::Size::new(size.width, size.height),
                    &dimensions,
                    gap,
                    crop,
                    picker.protocol_type() == ratatui_image::picker::ProtocolType::Sixel,
                )
                .into_iter()
                .enumerate()
                {
                    let Some(placement) = placement else {
                        continue;
                    };
                    let page_number = shown.saturating_add(i as u32);
                    if let Some(page) = pages.get(page_number) {
                        let page = text.decorated(page);
                        if let Some(cache) = &mut sixel {
                            cache.draw(page, f, placement.screen, &picker, placement.window);
                        } else {
                            page.draw_window(f, placement.screen, &picker, placement.window);
                        }
                        if selectable {
                            text.page(
                                page_number,
                                placement.screen,
                                placement.window,
                                appearance.quarter_turns,
                            );
                        }
                    } else if let Some(error) = pages.error(page_number, side) {
                        pages::draw_error(f, placement.screen, page_number, error);
                    } else if page_number <= total.unwrap_or(0)
                        && let Some(cache) = &mut sixel
                    {
                        cache.pending();
                    }
                }
            }
            if let Some(cache) = &mut sixel
                && !cache.finish_frame(f, area)
            {
                // The retained canvas still has the previous zoom/pan geometry.
                text.begin_frame();
            }
            if let Some(paper) = paper
                && paper.cell_background
            {
                paper.clear_cells(f, area);
            }
            if pages.get(shown).is_none()
                && pages.error(shown, side).is_none()
                && !sixel.as_ref().is_some_and(sixel::Cache::has_frame)
                && opened.elapsed() >= Duration::from_millis(150)
            {
                f.render_widget(
                    Paragraph::new("Rendering page…").centered(),
                    centered(area, 36, 1),
                );
            }
            let last_row = crate::reader::controls::last_row(screen);
            if zen && !message.is_empty() {
                f.render_widget(Clear, last_row);
                f.render_widget(Paragraph::new(message.as_str()).reversed(), last_row);
            }
            if selectable && !menu && dialog.is_none() && text.footer(f, last_row) {
                footer.fill(Rect::default());
            }
            if menu {
                let panel = centered(screen, 48, 20);
                crate::overlay::modal(f, panel, |f| {
                    let block = crate::appearance::block().title(format!(
                        " {} · {} / {} ",
                        kind.label(),
                        n,
                        total.unwrap_or(0)
                    ));
                    let inner = block.inner(panel);
                    f.render_widget(Clear, panel);
                    f.render_widget(block, panel);
                    let offset = focus
                        .saturating_add(1)
                        .saturating_sub(usize::from(inner.height));
                    for (i, (label, shortcut, action)) in menu_items
                        .iter()
                        .skip(offset)
                        .enumerate()
                        .take(inner.height as usize)
                    {
                        let r = Rect::new(inner.x, inner.y + i as u16, inner.width, 1);
                        let style = if i + offset == focus {
                            ratatui::style::Style::new().reversed()
                        } else {
                            Default::default()
                        };
                        let key_width = r.width.min(10);
                        let label = if *action == 43 {
                            let current = reading_theme.name();
                            format!(
                                "{} · {current}",
                                if comic {
                                    "Comic background"
                                } else {
                                    "Page theme"
                                }
                            )
                        } else {
                            (*label).to_owned()
                        };
                        f.render_widget(
                            Paragraph::new(label).style(style),
                            Rect::new(r.x, r.y, r.width - key_width, 1),
                        );
                        f.render_widget(
                            Paragraph::new(*shortcut).right_aligned().style(style),
                            Rect::new(r.right() - key_width, r.y, key_width, 1),
                        );
                        hits.push((r, *action));
                    }
                });
            }
            if let Some(d) = &dialog {
                d.draw(
                    f,
                    area,
                    total.unwrap_or(0),
                    crop.percent,
                    (scrolling, if scrolling { scroll_gap } else { gap }),
                    &mut dialog_hits,
                );
            }
            if contents_popup {
                let panel = centered(screen, 68, 28);
                crate::overlay::modal(f, panel, |f| {
                    f.render_widget(Clear, panel);
                    sidebar.draw(f, panel, shown, total.unwrap_or(0));
                });
            }
            crate::settings::paint_book(f, preview_theme);
            leader.draw(f, leader_context);
            if let Some(p) = &mut palette {
                p.draw_named(
                    f,
                    if comic {
                        " Comic background "
                    } else {
                        " Page theme "
                    },
                );
            }
        })?;
        // The first drag should use the glyph map already prepared while the
        // page was on screen. Give visible page rendering priority.
        if selectable && !pages.busy() {
            text.prepare_visible(path);
        }
        // Prepare adjacent fitted spreads. At high zoom, keep the raster budget
        // for visible pages instead of evicting them with speculative canvases.
        if !scrolling
            && crop.percent <= 100
            && let Some(cache) = &mut sixel
        {
            for first in [
                n.saturating_add(u32::from(cols)),
                n.saturating_sub(u32::from(cols)),
            ] {
                if first == 0 || first > total.unwrap_or(0) {
                    continue;
                }
                let count = u32::from(cols).min(total.unwrap_or(0) - first + 1);
                let dimensions: Option<Vec<_>> = (first..first + count)
                    .map(|p| pages.get(p).map(|p| p.dimensions()))
                    .collect();
                if let Some(dimensions) = dimensions {
                    for (i, placement) in layout::pages(
                        area,
                        ratatui::layout::Size::new(size.width, size.height),
                        &dimensions,
                        gap,
                        crop,
                        true,
                    )
                    .into_iter()
                    .enumerate()
                    {
                        if let Some(placement) = placement {
                            cache.prepare(
                                pages.get(first + i as u32).unwrap(),
                                placement.screen.as_size(),
                                &picker,
                                placement.window,
                            );
                        }
                    }
                }
            }
        }
        if selectable && let Some(target) = text.take_link() {
            match target {
                botui_fixed::text::LinkTarget::Page {
                    page,
                    point: [x, y],
                } => {
                    let region = botui_store::PdfRegion {
                        page,
                        bounds: [x, y, (x + 0.001).min(1.), (y + 0.001).min(1.)],
                    };
                    let target = text::location(&region, crop, appearance.quarter_turns, scrolling);
                    history.record(
                        Location {
                            page: n,
                            offset,
                            crop,
                        },
                        target,
                    );
                    n = target.page;
                    offset = target.offset;
                    crop = target.crop;
                    reveal = Some(region);
                    dirty = true;
                }
                botui_fixed::text::LinkTarget::Uri(uri) => {
                    let labels = vec![format!(" Open in browser: {uri}"), " Cancel".to_owned()];
                    if crate::prompt::choose(term, "External website", &labels, 1)? == Some(0) {
                        use std::process::{Command, Stdio};
                        match Command::new("xdg-open")
                            .arg(uri)
                            .stdin(Stdio::null())
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .spawn()
                        {
                            Ok(mut child) => {
                                std::thread::spawn(move || {
                                    let _ = child.wait();
                                });
                            }
                            Err(e) => {
                                message = e.to_string();
                            }
                        }
                    }
                }
            }
            continue;
        }
        if selectable && text.take_note_click() {
            let background = rendered.buffer.clone();
            if let Err(e) = text.run(text::Action::Comment, term, store.as_ref(), &background) {
                text.message = e.to_string();
            }
            continue;
        }
        if selectable && let Some(at) = text.take_context_menu() {
            let background = rendered.buffer.clone();
            let source_available = watch.is_some()
                && (path.with_extension("synctex").is_file()
                    || path.with_extension("synctex.gz").is_file());
            match text.context_menu(at, source_available, term, store.as_ref(), &background) {
                Ok(Some(text::ContextAction::Search(query))) => {
                    text.clear_search();
                    search.start(&worker, path, kind, query);
                }
                Ok(Some(text::ContextAction::Source(page, point))) => {
                    let pdf = path.to_owned();
                    let target = watch.as_ref().and_then(|w| w.editor());
                    source_job = Some(editor_worker.start(move |cancel| {
                        crate::synctex::inverse(&pdf, page, point, target, cancel)
                    }));
                }
                Ok(None) => (),
                Err(e) => text.message = e.to_string(),
            }
            continue;
        }
        let busy = source_job.is_some()
            || motion.busy()
            || sixel.as_ref().is_some_and(sixel::Cache::busy)
            || viewer.busy()
            || text.busy()
            || search.busy()
            || outline_job.is_some()
            || total.is_none()
            || pages.busy();
        let timeout = if busy {
            Some(Duration::from_millis(20))
        } else if dirty {
            Some(interval.saturating_sub(last_save.elapsed()))
        } else {
            None
        };
        let timeout = timeout
            .into_iter()
            .chain(text.toolbar.timeout())
            .chain(leader.timeout())
            .chain(annotation_sync.as_ref().map(|s| s.timeout()))
            .chain(
                live.as_ref()
                    .filter(|_| total.is_some() && base.is_some_and(|p| p.text.cfi.is_none()))
                    .map(|s| s.timeout()),
            )
            .min();
        let input = |delay| crate::settings::read_scan_event(delay, appearance.terminal_paper);
        let event = if let Some(watch) = &mut watch {
            match watch.wait(&worker, path, n, timeout, input)? {
                reload::Wake::Input(event) => event,
                reload::Wake::Jump(region) => {
                    // A delayed inverse-search result belongs to the previous location.
                    source_job = None;
                    if total.is_some_and(|count| region.page > count) {
                        message = "SyncTeX target is outside this PDF".into();
                    } else {
                        let from = Location {
                            page: n,
                            offset,
                            crop,
                        };
                        let target =
                            text::location(&region, crop, appearance.quarter_turns, scrolling);
                        n = target.page;
                        offset = target.offset;
                        crop = target.crop;
                        history.record(from, target);
                        reveal = Some(region.clone());
                        text.show_source(region);
                        message = format!("SyncTeX · page {n}");
                        text.message.clone_from(&message);
                        dirty = true;
                    }
                    continue;
                }
                reload::Wake::Revised(edition) => {
                    if let (Some(previous), Ok((current, _))) = (&store, &edition.state)
                        && previous.same_edition(current)
                    {
                        continue;
                    }
                    if (dirty || save_failed)
                        && let Some(previous) = &store
                        && let Err(e) = previous.save_position(&checkpoint)
                    {
                        notices.push(e.to_string());
                    }
                    crate::stats::finish(store.as_ref(), opened, notices);
                    opened = std::time::Instant::now();
                    let next = edition.state.map_err(|e| notices.push(e.to_string())).ok();
                    let (updated, marks) = next.unzip();
                    store = updated;
                    message = "PDF reloaded".into();
                    let prefs = crate::settings::book::BookSettings::effective_with_notice(
                        store.as_ref(),
                        |msg| {
                            notices.push(msg.into());
                            message = msg.into();
                        },
                    )?;
                    reading_theme = prefs.fixed_theme(comic);
                    page_colors = prefs.page_colors();
                    prefs.apply_fixed_theme(&mut checkpoint.scan_appearance, comic);
                    checkpoint.marks = marks.unwrap_or_default();
                    finished &= total == Some(edition.count);
                    n = n.min(edition.count);
                    book_title = edition.title.unwrap_or_else(|| file_title.to_string());
                    total = Some(edition.count);
                    pages = pages::Pages::new(checkpoint.scan_appearance, || {
                        botui_fixed::PageReader::new(path, kind)
                    });
                    source_job = None;
                    text.reload(store.as_ref());
                    sixel = None;
                    motion.clear();
                    last_sheet = None;
                    search = search::Search::default();
                    history = history::History::default();
                    sidebar = contents::Contents::default();
                    let p = path.to_owned();
                    outline_job =
                        Some(worker.start(move |cancel| botui_fixed::outline(&p, kind, cancel)));
                    reveal = None;
                    finish_on_arrival = None;
                    save_failed = false;
                    dirty = true;
                    continue;
                }
            }
        } else {
            input(timeout)?
        };
        let Some(mut e) = event else {
            continue;
        };
        if matches!(e, Event::Key(_) | Event::Resize(..))
            || matches!(e, Event::Mouse(m) if matches!(m.kind, MouseEventKind::Down(_)))
        {
            motion.clear();
        }
        if let Some(p) = &mut palette {
            use crate::reader::theme_picker::Edit;
            if let Some(edit) = p.input(crate::keymap::Scope::Dialogs.event(e)) {
                match edit {
                    Edit::Cancel => palette = None,
                    Edit::Accept(theme) => {
                        let updated = if comic && let Some(store) = &store {
                            store
                                .update_book_preferences(
                                    |p: &mut crate::settings::book::BookSettings| {
                                        p.comic_background = Some(theme.id())
                                    },
                                )
                                .and_then(|()| {
                                    crate::settings::book::BookSettings::effective(Some(store))
                                })
                        } else if comic {
                            crate::settings::Settings::update(|s| {
                                s.comic_background = Some(theme.id())
                            })
                        } else {
                            crate::settings::book::save_pdf_palette(
                                store.as_ref(),
                                theme,
                                p.colors.unwrap_or(page_colors),
                                reading_theme,
                                page_colors,
                            )
                        };
                        match updated {
                            Ok(updated) => {
                                reading_theme = theme;
                                page_colors = updated.page_colors();
                                updated.apply_fixed_theme(&mut checkpoint.scan_appearance, comic);
                                dirty = true;
                                palette = None;
                                message = if comic {
                                    format!("Comic background · {}", theme.name())
                                } else {
                                    format!(
                                        "Page colors · {} · {}",
                                        page_colors.label(),
                                        theme.name()
                                    )
                                };
                            }
                            Err(e) => message = e.to_string(),
                        }
                    }
                    edit => p.edit(edit),
                }
            }
            continue;
        }
        if matches!(e, Event::FocusGained)
            && let Some(s) = live.as_mut()
        {
            s.refresh();
            continue;
        }
        let previous = Location {
            page: n,
            offset,
            crop,
        };
        if let Some(d) = &mut dialog {
            if matches!(d, controls::Dialog::Width) {
                e = crate::keymap::Scope::Dialogs.event(e);
            }
            match d.input(&e, &dialog_hits, total.unwrap_or(0)) {
                controls::Command::None => (),
                controls::Command::Close => dialog = None,
                controls::Command::Find => {
                    if let Some(controls::Dialog::Search(input)) = dialog.take() {
                        let query = input.finish(false);
                        if !query.is_empty() {
                            text.clear_search();
                            search.start(&worker, path, kind, query);
                            message = "Searching…".into();
                            text.message.clone_from(&message);
                        }
                    }
                }
                controls::Command::Fit => crop = Crop::default(),
                controls::Command::Zoom(more) => crop.step(more),
                controls::Command::Gap(more) => {
                    let gap = if scrolling { &mut scroll_gap } else { &mut gap };
                    *gap = if more {
                        gap.saturating_add(1).min(32)
                    } else {
                        gap.saturating_sub(1)
                    };
                    if let Err(e) = crate::settings::Settings::update(|s| {
                        if scrolling {
                            s.scan_scroll_gap = Some(*gap)
                        } else {
                            s.scan_gap = Some(*gap)
                        }
                    }) {
                        message = e.to_string();
                    }
                }
                controls::Command::Go(page) => {
                    n = page;
                    offset = 0;
                    crop.x = 128;
                    crop.y = 0;
                    history.record(
                        previous,
                        Location {
                            page: n,
                            offset,
                            crop,
                        },
                    );
                    finish_on_arrival = None;
                    dirty |= n != previous.page || previous.offset != 0;
                    dialog = None;
                }
            }
            continue;
        }
        let mut leader_action = None;
        let mut from_leader = false;
        if menu && matches!(&e, Event::Key(k) if k.code == KeyCode::Char(' ')) {
            menu = false;
        }
        use crate::keymap::Scope;
        let scope = if menu || contents_popup {
            Scope::Dialogs
        } else if text.normal() {
            Scope::Vim
        } else if comic {
            Scope::Images
        } else {
            Scope::Pdf
        };
        if !menu
            && !contents_popup
            && !text.expects_mark()
            && let Some(command) = leader.scoped_input(&e, leader_context, scope)
        {
            let Some(c) = command else {
                continue;
            };
            from_leader = true;
            if c == crate::leader::Command::ReloadKeys {
                crate::keymap::reload(term)?;
                continue;
            }
            if c == crate::leader::Command::Key(KeyCode::F(10)) {
                if let Some(sync) = annotation_sync.as_mut() {
                    if let Some(note) = sync.review(term)? {
                        let region = note.page_region();
                        let target = text::location(
                            &region,
                            crop,
                            checkpoint.scan_appearance.quarter_turns,
                            scrolling,
                        );
                        history.record(
                            Location {
                                page: n,
                                offset,
                                crop,
                            },
                            target,
                        );
                        n = target.page;
                        offset = target.offset;
                        crop = target.crop;
                        reveal = Some(region);
                        dirty = true;
                    }
                } else {
                    crate::prompt::message(
                        term,
                        "BookOrbit annotations",
                        "Open a PDF or text edition from a connected BookOrbit shelf to synchronize annotations.",
                    )?;
                }
                continue;
            }

            if c == crate::leader::Command::NamedMark {
                let at = Anchor {
                    block: n.saturating_sub(1) as usize,
                    byte: 0,
                };
                crate::named_marks::save(term, path, store.as_ref(), at, offset)?;
                continue;
            }
            if c == crate::leader::Command::ReadComment {
                crate::prompt::read_comment(term, text.active_note())?;
                continue;
            }
            if c == crate::leader::Command::Key(KeyCode::Tab) {
                if screen.width >= 78 {
                    zen = false;
                }
                sidebar.focus(n);
                continue;
            }
            leader_action = text.leader_action(c);
            if leader_action.is_none() {
                if let Some(event) = c.event() {
                    e = event;
                } else {
                    continue;
                }
            }
        }
        if !from_leader && !text.expects_mark() {
            e = scope.event(e);
        }
        let print_requested = selectable && !text.expects_mark() && crate::print::shortcut(&e);
        let source_click = match &e {
            Event::Mouse(m)
                if m.kind == MouseEventKind::Down(MouseButton::Left)
                    && m.modifiers.contains(KeyModifiers::CONTROL) =>
            {
                Some(Position::new(m.column, m.row))
            }
            _ => None,
        };
        let source_key = matches!(e, Event::Key(k) if k.kind != KeyEventKind::Release && k.code == KeyCode::F(8));
        let source_request =
            !from_leader && watch.is_some() && (source_key || source_click.is_some());
        if !menu
            && !contents_popup
            && !from_leader
            && !text.normal()
            && !source_request
            && !print_requested
            && !crate::leader::pdf_reading_event(&e)
        {
            continue;
        }
        if !menu && let Some(result) = splitter.input(&e) {
            if let Err(error) = result {
                message = error.to_string();
            }
            continue;
        }
        let outline_action = if contents_popup {
            Some(sidebar.popup_input(&e, total.unwrap_or(0)))
        } else if !menu && !(text.normal() && matches!(e, Event::Key(k) if k.code == KeyCode::Tab))
        {
            sidebar.input(&e, total.unwrap_or(0))
        } else {
            None
        };
        if let Some(target) = outline_action {
            if let Some(target) = target
                && let Some(count) = total
            {
                n = target.clamp(1, count);
                offset = 0;
                crop.x = 128;
                crop.y = 0;
                history.record(
                    previous,
                    Location {
                        page: n,
                        offset,
                        crop,
                    },
                );
                dirty = true;
            }
            continue;
        }
        if selectable
            && !menu
            && !source_request
            && !print_requested
            && let Some(action) =
                leader_action.or_else(|| if from_leader { None } else { text.input(&e) })
        {
            if let text::Action::Key(code) = action {
                e = Event::Key(crossterm::event::KeyEvent::new(code, KeyModifiers::NONE));
            } else {
                if text.dragging()
                    && matches!(e, Event::Mouse(m) if matches!(m.kind,
                    MouseEventKind::Down(MouseButton::Left) | MouseEventKind::Drag(MouseButton::Left)))
                {
                    crate::terminal_input::drain_selection_drags(|drag| {
                        text.input(&drag);
                    })?;
                }
                let background = if matches!(
                    action,
                    text::Action::Comment | text::Action::Highlight | text::Action::Lookup(_)
                ) {
                    rendered.buffer.clone()
                } else {
                    ratatui::buffer::Buffer::empty(Rect::default())
                };
                if let Err(error) = text.run(action, term, store.as_ref(), &background) {
                    text.message = error.to_string();
                }
                continue;
            }
        }
        if !menu
            && matches!(e, Event::Key(k) if k.kind != KeyEventKind::Release && k.code == KeyCode::Esc)
            && text.hide_search()
        {
            message.clear();
            text.message.clear();
            continue;
        }
        // Clone only when opening the note list, never while scrolling or drawing.
        let note_background = (menu
            || matches!(&e, Event::Key(k) if matches!(k.code,KeyCode::Char('a'|'A'))))
        .then(|| rendered.buffer.clone());
        let action = match e {
            _ if print_requested => 47,
            _ if !menu && source_request => 46,
            Event::Key(k) if k.kind != KeyEventKind::Release => match k.code {
                KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => 5,
                KeyCode::Up | KeyCode::BackTab | KeyCode::Char('k') if menu => {
                    focus = focus.saturating_sub(1);
                    continue;
                }
                KeyCode::Down | KeyCode::Tab | KeyCode::Char('j') if menu => {
                    focus = (focus + 1).min(menu_items.len() - 1);
                    continue;
                }
                KeyCode::Esc | KeyCode::Char('q' | 'Q') if menu => 0,
                KeyCode::Char(_) if menu => continue,
                KeyCode::Char('c' | 'C') => 44,
                KeyCode::Enter if menu => menu_items[focus].2,
                KeyCode::Char('u' | 'U') => 25,
                KeyCode::Char('b' | 'B') => 18,
                KeyCode::Char('g') if k.modifiers.contains(KeyModifiers::CONTROL) => 24,
                KeyCode::Char('g' | 'G') => 19,
                KeyCode::Char('i' | 'I') => 20,
                KeyCode::Char('a' | 'A') => 21,
                KeyCode::Char('e' | 'E') => 22,
                KeyCode::Char('s' | 'S') => 23,
                KeyCode::Char('p' | 'P' | 'o' | 'O') => 24,
                KeyCode::Char('/') => 16,
                KeyCode::Char('N' | '[') | KeyCode::F(4) => 37,
                KeyCode::Char('n' | ']') | KeyCode::F(3) => 17,
                KeyCode::F(5) => 38,
                KeyCode::Char(',') => 35,
                KeyCode::Char('.') => 36,
                KeyCode::Char('%') => 45,
                KeyCode::F(18) => 48,
                KeyCode::Char('z' | 'Z') => 14,
                KeyCode::Char('f' | 'F') => 15,
                KeyCode::Char('q' | 'Q') => {
                    if !from_leader {
                        exit = crate::BookExit::Back;
                    }
                    5
                }
                KeyCode::F(2) => 26,
                KeyCode::Char('?') | KeyCode::F(1) => 27,
                KeyCode::Char('m' | 'M') | KeyCode::Esc | KeyCode::Enter => 0,
                KeyCode::Char('+' | '=') => 8,
                KeyCode::Char('-' | '−') => 9,
                KeyCode::Char('w' | 'W') => 39,
                KeyCode::Char('0') => 40,
                KeyCode::Char('r') => 41,
                KeyCode::Char('R') => 42,
                KeyCode::Char('v' | 'V') => 43,
                KeyCode::Down | KeyCode::Char('j') if scrolling => 30,
                KeyCode::Up | KeyCode::Char('k') if scrolling => 29,
                KeyCode::PageUp | KeyCode::Left if scrolling && crop.percent <= 100 => 31,
                KeyCode::PageDown | KeyCode::Right | KeyCode::Char(' ')
                    if scrolling && crop.percent <= 100 =>
                {
                    32
                }
                KeyCode::PageUp if scrolling => 31,
                KeyCode::PageDown if scrolling => 32,
                KeyCode::Left if crop.percent > 100 => 10,
                KeyCode::Right if crop.percent > 100 => 11,
                KeyCode::Up if crop.percent > 100 => 12,
                KeyCode::Down if crop.percent > 100 => 13,
                KeyCode::Left | KeyCode::PageUp | KeyCode::Up | KeyCode::Char('h' | 'k') => 1,
                KeyCode::Right
                | KeyCode::PageDown
                | KeyCode::Down
                | KeyCode::Char('l' | 'j' | ' ') => 2,
                KeyCode::Char('3') => 28,
                KeyCode::Char('1') => 3,
                KeyCode::Char('2') => 4,
                KeyCode::Home => 6,
                KeyCode::End => 7,
                _ => continue,
            },
            Event::Mouse(m) => match m.kind {
                MouseEventKind::ScrollUp if menu => {
                    focus = focus.saturating_sub(1);
                    continue;
                }
                MouseEventKind::ScrollDown if menu => {
                    focus = (focus + 1).min(menu_items.len() - 1);
                    continue;
                }
                MouseEventKind::ScrollUp if scrolling => 33,
                MouseEventKind::ScrollDown if scrolling => 34,
                MouseEventKind::ScrollUp if crop.percent > 100 => 12,
                MouseEventKind::ScrollDown if crop.percent > 100 => 13,
                MouseEventKind::ScrollUp => 1,
                MouseEventKind::ScrollDown => 2,
                MouseEventKind::Down(MouseButton::Left) if menu => hits
                    .iter()
                    .find(|(r, _)| r.contains(Position::new(m.column, m.row)))
                    .map(|(_, i)| *i)
                    .unwrap_or(0),
                MouseEventKind::Down(MouseButton::Left) => {
                    match footer
                        .iter()
                        .position(|r| r.contains(Position::new(m.column, m.row)))
                    {
                        Some(i) => [14, 24, 39, 0, 26, 27][i],
                        None if selectable => continue,
                        None => 0,
                    }
                }
                _ => continue,
            },
            _ => continue,
        };
        message.clear();
        let old = (n, spread, scrolling, offset);
        let mut found = false;
        if matches!(action, 3 | 4 | 28)
            && let Some(store) = &store
        {
            store.update_book_preferences(|p: &mut crate::settings::book::BookSettings| {
                p.reading_layout = Some(
                    match action {
                        3 => "single",
                        4 => "spread",
                        _ => "scroll",
                    }
                    .into(),
                )
            })?;
        }
        match action {
            16 | 17 | 37 | 38 if image_only => {
                message = "Image-only book has no text layer".into();
                continue;
            }
            46 => {
                if let Some((page, point)) = text.source_point(source_click, Some(n)) {
                    let pdf = path.to_owned();
                    let target = watch.as_ref().and_then(|w| w.editor());
                    source_job = Some(editor_worker.start(move |cancel| {
                        crate::synctex::inverse(&pdf, page, point, target, cancel)
                    }));
                }
            }
            44 => {
                viewer.document(path, kind);
                continue;
            }
            0 => {
                menu = !menu;
                focus = 0;
                continue;
            }
            1 => n = n.saturating_sub(cols.into()).max(1),
            2 => {
                if let Some(count) = total
                    && n.saturating_add(cols.into()) <= count
                {
                    n += u32::from(cols);
                }
            }
            3 | 4 => {
                spread = action == 4;
                scrolling = false;
                offset = 0;
            }
            28 => {
                scrolling = true;
                spread = false;
            }
            29..=34 => {
                let d = match action {
                    29 => -1,
                    30 => 1,
                    31 => -i32::from(strip.height.max(1)),
                    32 => i32::from(strip.height.max(1)),
                    _ => {
                        // Keep isolated ticks immediate. During a burst, paint at
                        // least twice per viewport and retain every row of travel.
                        let limit = (i32::from(strip.height) / 2 / scroll_lines).max(1);
                        let rows = scroll_lines * crate::terminal_input::wheel_steps(limit)?;
                        if action == 33 { -rows } else { rows }
                    }
                };
                if sixel.is_some() && matches!(action, 33 | 34) {
                    motion.push(d);
                    continue;
                }
                strip.shift(&mut n, &mut offset, d);
                if d > 0 && strip.end(n, offset) {
                    finished = true;
                    dirty = true;
                }
            }
            5 => break,
            6 => {
                n = 1;
                offset = 0;
            }
            7 => n = total.unwrap_or(n),
            8 | 9 => crop.step(action == 8),
            39 => dialog = Some(controls::Dialog::Width),
            40 => crop = Crop::default(),
            41..=43 => {
                let appearance = &mut checkpoint.scan_appearance;
                if action == 43 {
                    palette = Some(if comic {
                        crate::reader::theme_picker::Picker::new(reading_theme)
                    } else {
                        crate::reader::theme_picker::Picker::for_scan(reading_theme, page_colors)
                    });
                    menu = false;
                    message.clear();
                    continue;
                }
                let step = if action == 41 { 1 } else { 3 };
                appearance.quarter_turns = (appearance.quarter_turns % 4 + step) % 4;
                crop.x = 128;
                crop.y = 0;
                message = format!(
                    "{}° · {}",
                    u16::from(appearance.quarter_turns) * 90,
                    if appearance.terminal_paper {
                        "Reading theme"
                    } else if appearance.inverted {
                        "Inverted colors"
                    } else {
                        "Original colors"
                    }
                );
                dirty = true;
            }
            10 => crop.x = crop.x.saturating_sub(64),
            11 => crop.x = crop.x.saturating_add(64),
            12 => crop.y = crop.y.saturating_sub(64),
            13 => crop.y = crop.y.saturating_add(64),
            18..=22 => {
                if let Some(store) = store.as_ref() {
                    if action == 21 && selectable {
                        // A can also be selected from the reading menu.
                        let background = note_background
                            .unwrap_or_else(|| ratatui::buffer::Buffer::empty(content));
                        match text.list(term, store, path, total, &background) {
                            Ok(Some(region)) => {
                                let previous = Location {
                                    page: n,
                                    offset,
                                    crop,
                                };
                                let mut target = text::location(
                                    &region,
                                    crop,
                                    appearance.quarter_turns,
                                    scrolling,
                                );
                                target.page = target.page.min(total.unwrap_or(target.page)).max(1);
                                history.record(previous, target);
                                n = target.page;
                                offset = target.offset;
                                crop = target.crop;
                                reveal = Some(region);
                                dirty = true;
                            }
                            Ok(None) => (),
                            Err(e) => message = e.to_string(),
                        }
                        menu = false;
                        continue;
                    }
                    match annotations::open(term, action, store, path, &mut checkpoint, total) {
                        Ok((page, msg)) => {
                            if let Some(page) = page {
                                n = page.min(total.unwrap_or(page)).max(1);
                            }
                            message = msg;
                        }
                        Err(e) => message = e.to_string(),
                    }
                    text.notes = store.notes().unwrap_or_default();
                } else {
                    message = "Local reading state unavailable".into();
                }
            }
            47 => {
                if let Err(e) = crate::print::pdf(path) {
                    crate::prompt::message(term, "Print document", &e.to_string())?;
                }
            }
            23 => {
                if let Err(e) = crate::stats::show(
                    term,
                    store.as_ref(),
                    opened,
                    total.map_or(0., |count| {
                        scan_percent(n, offset, count, scrolling, finished && end_visible)
                    }),
                ) {
                    message = e.to_string();
                }
            }
            26 | 27 => {
                let before =
                    crate::settings::book::BookSettings::effective(store.as_ref())?.reading_layout;
                crate::preferences::show(
                    term,
                    if action == 26 {
                        crate::preferences::Open::Settings
                    } else {
                        crate::preferences::Open::Help
                    },
                    crate::preferences::Context::Book(
                        store.as_ref(),
                        if comic {
                            crate::preferences::BookKind::Comic
                        } else {
                            crate::preferences::BookKind::Pdf
                        },
                    ),
                )?;
                let updated = crate::settings::book::BookSettings::effective(store.as_ref())?;
                reading_theme = updated.fixed_theme(comic);
                page_colors = updated.page_colors();
                updated.apply_fixed_theme(&mut checkpoint.scan_appearance, comic);
                scroll_lines = i32::from(updated.scroll_lines.unwrap_or(1).clamp(1, 12));
                zen = updated.zen;
                zen_progress = updated.zen_progress;
                zen_full_height = updated.zen_full_height;
                splitter.preferred = updated.contents_width;
                if before != updated.reading_layout {
                    scrolling = updated.reading_layout.as_deref() == Some("scroll");
                    spread = updated.reading_layout.as_deref() == Some("spread");
                    offset = 0;
                    dirty = true;
                }
            }
            25 => {
                if let Err(e) = crate::appearance::cycle() {
                    message = e.to_string();
                }
                continue;
            }
            24 => dialog = Some(controls::Dialog::page()),
            16 if plates.is_some() => {
                message = "This scanned EPUB has no searchable text layer.".into()
            }
            16 => {
                dialog = Some(controls::Dialog::Search(crate::prompt::LineInput::new(
                    &search.query,
                )))
            }
            17 | 37 => {
                if let Some(page) = search.step(n, text.search_origin(), action == 17) {
                    found = true;
                    n = page;
                    offset = 0;
                    message = search.status();
                    text.message.clone_from(&message);
                }
            }
            38 => {
                if let Some(page) = search.choose(term, n)? {
                    found = true;
                    n = page;
                    offset = 0;
                    message = search.status();
                    text.message.clone_from(&message);
                }
            }
            35 | 36 => {
                let target = if action == 35 {
                    history.back(previous)
                } else {
                    history.forward(previous)
                };
                if let Some(target) = target {
                    n = target.page;
                    offset = target.offset;
                    crop = target.crop;
                } else {
                    message = if action == 35 {
                        "No earlier jump"
                    } else {
                        "No later jump"
                    }
                    .into();
                }
            }
            48 => {
                zen_full_height = !(zen && zen_full_height);
                zen = true;
                if let Some(store) = &store {
                    store.update_book_preferences(
                        |p: &mut crate::settings::book::BookSettings| {
                            p.zen = Some(zen);
                            p.zen_full_height = Some(zen_full_height);
                        },
                    )?;
                } else {
                    crate::settings::Settings::update(|s| {
                        s.zen = zen;
                        s.zen_full_height = zen_full_height;
                    })?;
                }
            }
            45 => {
                zen_progress = (zen && zen_full_height) || !zen_progress;
                if zen {
                    zen_full_height = false;
                }
                if let Some(store) = &store {
                    store.update_book_preferences(
                        |p: &mut crate::settings::book::BookSettings| {
                            p.zen_progress = Some(zen_progress);
                            if zen && zen_progress {
                                p.zen_full_height = Some(false);
                            }
                        },
                    )?;
                } else {
                    crate::settings::Settings::update(|s| {
                        s.zen_progress = zen_progress;
                        if zen && zen_progress {
                            s.zen_full_height = false;
                        }
                    })?;
                }
            }
            14 => {
                zen = !zen;
                if let Some(store) = &store {
                    store.update_book_preferences(
                        |p: &mut crate::settings::book::BookSettings| p.zen = Some(zen),
                    )?;
                } else {
                    crate::settings::Settings::update(|s| s.zen = zen)?;
                }
            }
            15 => {
                crate::settings::Settings::update(|s| s.opaque_background = !s.opaque_background)?;
            }
            _ => (),
        }
        if old.0 != n && !(29..=36).contains(&action) {
            crop.x = 128;
            crop.y = 0;
            offset = 0;
        }
        if found && let Some(region) = search.reveal(&mut text) {
            let target = text::location(&region, crop, appearance.quarter_turns, scrolling);
            crop = target.crop;
            offset = target.offset;
            reveal = Some(region);
        }
        menu = false;
        if action == 7 && scrolling {
            // The last raster might still be rendering. Its final viewport is
            // resolved from its actual dimensions when it becomes available.
            offset = u16::MAX;
        }
        if matches!(action, 6 | 7 | 17 | 19 | 21 | 24 | 37 | 38) {
            history.record(
                previous,
                Location {
                    page: n,
                    offset,
                    crop,
                },
            );
        }
        if action == 2 && total.is_some_and(|t| n.saturating_add(u32::from(cols)) > t) {
            finish_on_arrival = Some(n);
        } else if old != (n, spread, scrolling, offset) {
            finish_on_arrival = None;
        }
        dirty |= old != (n, spread, scrolling, offset);
    }
    if initial_zoom != crop.percent
        && let Err(e) = crate::settings::Settings::update(|s| s.scan_zoom = Some(crop.percent))
    {
        notices.push(e.to_string());
    }
    if let Some(sync) = annotation_sync.as_mut() {
        sync.finish(notices);
    }
    crate::stats::finish(store.as_ref(), opened, notices);
    if (dirty || save_failed)
        && let Some(store) = &store
        && let Err(e) = store.save_position(&checkpoint)
    {
        notices.push(e.to_string());
    }
    let percentage =
        total.map(|count| scan_percent(n, offset, count, scrolling, finished && end_visible));
    let shelf_percent = if base.is_none()
        && let (Some(count), Some(saved)) =
            (total, store.as_ref().and_then(|s| s.load().ok()).flatten())
        // A stale window may have yielded to a newer position on disk. Otherwise
        // history should show the visible percent even on a previously finished book.
        && (saved.anchor.block != n.saturating_sub(1) as usize || saved.scan_offset != offset)
    {
        let page = (saved.anchor.block.saturating_add(1)).min(count as usize) as u32;
        Some(scan_percent(
            page.max(1),
            saved.scan_offset,
            count,
            saved.scrolling,
            saved.finished,
        ))
    } else {
        percentage
    };
    Ok((
        if base.is_some_and(|p| p.text.cfi.is_none())
            && (n != start || finished != initial_finished || offset != initial_offset)
        {
            percentage.map(|percentage| botui_bookorbit::progress::Move {
                target: botui_bookorbit::progress::Target::Page(n),
                percentage,
            })
        } else {
            None
        },
        shelf_percent,
        exit,
    ))
}

fn scan_percent(n: u32, offset: u16, count: u32, scrolling: bool, at_finish: bool) -> f64 {
    if at_finish {
        100.
    } else if scrolling {
        ((f64::from(n - 1) + f64::from(offset) / 65535.) * 100. / f64::from(count)).min(99.)
    } else {
        (f64::from(n) * 100. / f64::from(count)).min(99.)
    }
}
