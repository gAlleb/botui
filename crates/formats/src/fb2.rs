use crate::{MAX_TEXT_BYTES, Result, decode_xml, invalid, xhtml::clean};
use botui_core::{Block, Document};
use roxmltree::{Document as Xml, Node};
use std::{fs::File, io::Read, path::Path};

pub(super) fn open(path: &Path) -> Result<Document> {
    let file = File::open(path)?;
    if file.metadata()?.len() > MAX_TEXT_BYTES {
        return Err(invalid("FB2 exceeds the size limit").into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_TEXT_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_TEXT_BYTES {
        return Err(invalid("FB2 exceeds the size limit").into());
    }
    parse(
        &bytes,
        &path.file_stem().unwrap_or_default().to_string_lossy(),
    )
}

fn text(node: Node<'_, '_>) -> String {
    let mut text = String::new();
    for child in node.descendants().filter(|n| n.is_text()) {
        text.push_str(child.text().unwrap_or_default());
    }
    clean(&text)
}

// Capture link offsets while applying the same whitespace rules as the block.
// The label alone cannot distinguish a footnote number from a digit in prose.
fn block_text(
    node: Node<'_, '_>,
    block: usize,
    links: &mut std::collections::HashMap<roxmltree::NodeId, (usize, usize)>,
) -> String {
    let mut out = String::new();
    for child in node.descendants().filter(Node::is_text) {
        if let Some(link) = child
            .ancestors()
            .take_while(|n| *n != node)
            .find(|n| n.has_tag_name("a"))
        {
            links.entry(link.id()).or_insert((block, out.len()));
        }
        crate::xhtml::append_text(&mut out, child.text().unwrap_or_default());
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

pub(super) fn parse(bytes: &[u8], fallback: &str) -> Result<Document> {
    let xml = decode_xml(bytes)?;
    let doc = Xml::parse(&xml)?;
    let root = doc.root_element();
    if !root.has_tag_name("FictionBook") {
        return Err(invalid("Missing FictionBook root element").into());
    }
    let title = root
        .children()
        .find(|n| n.has_tag_name("description"))
        .and_then(|d| d.children().find(|n| n.has_tag_name("title-info")))
        .and_then(|info| info.children().find(|n| n.has_tag_name("book-title")))
        .map(text)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| clean(fallback));
    let mut locations = botui_core::Locations::default();
    let mut blocks = Vec::new();
    let mut fixed_breaks = std::collections::BTreeSet::new();
    let mut inline = std::collections::BTreeMap::new();
    let mut contents = Vec::new();
    let mut raw = vec![];
    let mut link_starts = std::collections::HashMap::new();
    let mut tables = std::collections::BTreeMap::new();
    let mut ids = std::collections::HashMap::new();
    let mut note_targets = std::collections::HashMap::new();
    for body in root.children().filter(|n| n.has_tag_name("body")) {
        if matches!(body.attribute("name"), Some(name) if name.eq_ignore_ascii_case("notes") || name.eq_ignore_ascii_case("comments"))
        {
            for section in body.descendants().filter(|n| n.has_tag_name("section")) {
                if let Some(id) = section.attribute("id") {
                    note_targets.insert(id, section);
                }
            }
            continue;
        }
        let mut titled_sections = std::collections::HashMap::new();
        let paths = super::locations::FbPaths::new(body);
        // The preorder traversal emits a paragraph before visiting its inline children.
        let mut current_block = None;
        for node in body.descendants().filter(|n| n.is_element()) {
            if node.has_tag_name("empty-line") {
                fixed_breaks.insert(blocks.len());
            }
            if let Some(id) = node.attribute("id") {
                let block = current_block
                    .filter(|&(_, owner)| node.ancestors().any(|n| n.id() == owner))
                    .map_or(blocks.len(), |(at, _)| at);
                ids.insert(id, block);
            }
            if node.has_tag_name("title")
                && node
                    .parent_element()
                    .is_some_and(|p| p.has_tag_name("body") || p.has_tag_name("section"))
            {
                let parts: Vec<_> = node
                    .children()
                    .filter(|n| n.has_tag_name("p"))
                    .map(text)
                    .filter(|s| !s.is_empty())
                    .collect();
                let label = if parts.is_empty() {
                    text(node)
                } else {
                    parts.join(" ")
                };
                if !label.is_empty() {
                    let owner = node.parent_element().unwrap();
                    let mut entry = botui_core::ContentsEntry::passage(
                        botui_core::Anchor {
                            block: blocks.len(),
                            byte: 0,
                        },
                        label,
                    );
                    entry.parent = owner
                        .ancestors()
                        .skip(1)
                        .find_map(|parent| titled_sections.get(&parent.id()).copied());
                    // A title directly in <body> is front matter, alongside the outer sections.
                    if owner.has_tag_name("section") {
                        titled_sections.insert(owner.id(), contents.len());
                    }
                    contents.push(entry);
                }
            }
            if matches!(node.tag_name().name(), "a" | "image") {
                if let Some(attr) = node.attributes().find(|a| a.name() == "href") {
                    let parent_is_block = node.ancestors().skip(1).any(|n| {
                        n.has_tag_name("p") || n.has_tag_name("v") || n.has_tag_name("subtitle")
                    });
                    let block = if parent_is_block
                        && (!node.has_tag_name("image")
                            || node
                                .ancestors()
                                .skip(1)
                                .find(|n| {
                                    n.has_tag_name("p")
                                        || n.has_tag_name("v")
                                        || n.has_tag_name("subtitle")
                                })
                                .is_some_and(|n| !text(n).is_empty()))
                    {
                        blocks.len().saturating_sub(1)
                    } else {
                        blocks.len()
                    };
                    let start = link_starts.remove(&node.id());
                    let block = start.map_or(block, |(block, _)| block);
                    raw.push((
                        block,
                        node.has_tag_name("image"),
                        text(node),
                        attr.value(),
                        start.map(|(_, byte)| byte),
                    ));
                }
                continue;
            }
            if node.has_tag_name("tr") {
                let mut header = false;
                let cells: Vec<_> = node
                    .children()
                    .filter(|c| c.has_tag_name("td") || c.has_tag_name("th"))
                    .map(|c| {
                        header |= c.has_tag_name("th");
                        text(c)
                    })
                    .collect();
                let count = cells.iter().filter(|s| !s.is_empty()).count();
                if count > 0 {
                    tables.insert(
                        blocks.len(),
                        botui_core::TableRow {
                            end: blocks.len() + count,
                            columns: cells.len(),
                            cells,
                            header,
                        },
                    );
                }
            }
            let heading = match node.tag_name().name() {
                "title"
                    if !node
                        .children()
                        .any(|n| n.is_element() && n.has_tag_name("p")) =>
                {
                    true
                }
                "p" => node
                    .parent_element()
                    .is_some_and(|p| p.has_tag_name("title")),
                "subtitle" => true,
                "v" | "text-author" | "td" | "th" => false,
                _ => continue,
            };
            let content = block_text(node, blocks.len(), &mut link_starts);
            if !content.is_empty() {
                if matches!(node.tag_name().name(), "v" | "text-author") {
                    fixed_breaks.extend([blocks.len(), blocks.len() + 1]);
                }
                if let Some(runs) = paths.paragraph(node, &content) {
                    locations.0.insert(blocks.len(), runs);
                }
                current_block = Some((blocks.len(), node.id()));
                let spans = faces(node, blocks.len());
                if spans.iter().any(|s| s.face != Default::default()) {
                    inline.insert(blocks.len(), spans);
                }
                blocks.push(Block {
                    text: content,
                    heading,
                });
            }
        }
    }
    if blocks.is_empty() {
        let binaries: std::collections::HashSet<_> = root
            .children()
            .filter(|n| {
                n.has_tag_name("binary")
                    && n.attribute("content-type")
                        .is_some_and(super::resources::raster)
                    && n.text().is_some_and(|s| !s.trim().is_empty())
            })
            .filter_map(|n| n.attribute("id"))
            .collect();
        for (block, image, label, href, _) in &mut raw {
            if *image
                && href
                    .strip_prefix('#')
                    .is_some_and(|id| binaries.contains(id))
            {
                *block = blocks.len();
                blocks.push(Block {
                    text: if label.is_empty() {
                        format!("Plate {}", blocks.len() + 1)
                    } else {
                        label.clone()
                    },
                    heading: false,
                });
            }
        }
        if blocks.is_empty() {
            return Err(invalid("No readable text or illustrations in this FB2").into());
        }
    }
    use botui_core::{Anchor, Reference, Target};
    let references = raw
        .into_iter()
        .filter_map(|(source, image, label, href, start)| {
            let label = if label.is_empty() {
                href.trim_start_matches('#').into()
            } else {
                label
            };
            let target = if let Some(id) = href.strip_prefix('#') {
                if image {
                    Target::Image(id.into())
                } else if let Some(n) = note_targets.get(id) {
                    let parts: Vec<_> = n
                        .descendants()
                        .filter(|n| n.has_tag_name("p"))
                        .map(text)
                        .collect();
                    Target::Note(parts.join("\n\n"))
                } else {
                    Target::Passage(Anchor {
                        block: *ids.get(id).filter(|&&i| i < blocks.len())?,
                        byte: 0,
                    })
                }
            } else if super::resources::web(href) && !image {
                Target::Web(href.into())
            } else {
                return None;
            };
            let bytes = start.and_then(|start| {
                let text = &blocks.get(source)?.text;
                let tail = text.get(start..)?.trim_start();
                let from = text.len() - tail.len();
                tail.starts_with(&label).then_some(from..from + label.len())
            });
            Some(Reference {
                bytes,
                backlink: false,
                source: if image {
                    source.min(blocks.len())
                } else {
                    source.min(blocks.len() - 1)
                },
                label,
                target,
            })
        })
        .collect();
    Ok(Document {
        epub_spine: Default::default(),
        markdown: None,
        fixed_breaks,
        heading_levels: Default::default(),
        chapter_starts: contents
            .iter()
            .filter_map(|entry| entry.anchor().map(|at| at.block))
            .collect(),
        inline,
        styled: Default::default(),
        image_pages: vec![],
        image_sizes: root
            .children()
            .filter(|n| n.has_tag_name("binary"))
            .filter_map(|n| {
                use base64::{Engine, engine::general_purpose::STANDARD};
                let id = n.attribute("id")?;
                // Only read the header, even when the embedded binary is several MiB.
                let prefix: Vec<_> = n
                    .text()?
                    .bytes()
                    .filter(|b| !b.is_ascii_whitespace())
                    .take(32768)
                    .collect();
                let header = STANDARD.decode(prefix).ok()?;
                let size = imagesize::blob_size(&header).ok()?;
                Some((id.to_owned(), (size.width, size.height)))
            })
            .collect(),
        tables,
        references,
        epub_anchors: Default::default(),
        contents,
        title,
        blocks,
        locations,
    })
}

// Match clean() byte for byte so emphasis never changes progress/link addresses.
fn faces(node: Node<'_, '_>, block: usize) -> Vec<botui_core::publisher::TextSpan> {
    if !node
        .descendants()
        .any(|n| matches!(n.tag_name().name(), "emphasis" | "strong" | "strikethrough"))
    {
        return Vec::new();
    }
    use botui_core::{
        Anchor,
        publisher::{Face, TextSpan},
    };
    let mut out = String::new();
    let mut spans: Vec<TextSpan> = Vec::new();
    for text in node.descendants().filter(|n| n.is_text()) {
        let mut face = Face::default();
        for parent in text.ancestors().take_while(|n| n.id() != node.id()) {
            match parent.tag_name().name() {
                "emphasis" => face.italic = true,
                "strong" => face.bold = true,
                "strikethrough" => face.strike = true,
                _ => {}
            }
        }
        let start = out.len();
        for ch in text.text().unwrap_or_default().chars() {
            if ch.is_whitespace() {
                if !out.is_empty() && !out.ends_with(' ') {
                    out.push(' ');
                }
            } else if !ch.is_control() {
                out.push(ch);
            }
        }
        if out.len() > start {
            if let Some(last) = spans.last_mut().filter(|s| s.face == face) {
                last.bytes.end = out.len();
                last.source_end = out.len();
            } else {
                spans.push(TextSpan {
                    bytes: start..out.len(),
                    source: Some(Anchor { block, byte: start }),
                    source_end: out.len(),
                    face,
                });
            }
        }
    }
    if out.ends_with(' ') {
        out.pop();
        if let Some(last) = spans.last_mut() {
            last.bytes.end = out.len();
            last.source_end = out.len();
        }
        spans.retain(|s| !s.bytes.is_empty());
    }
    spans
}

#[cfg(test)]
mod tests {
    #[test]
    fn repaired_words_keep_both_halves_selectable_with_and_without_inline_styles() {
        use botui_core::{Anchor, LayoutMode, Pager, TextRange};
        for prefix in ["guar", "<emphasis>guar</emphasis>"] {
            let pair = format!(
                "<p>A pretty long sentence with {prefix}-</p><p>anteed word in the next line.</p>"
            );
            let book = format!(
                "<FictionBook><body><section>{}</section></body></FictionBook>",
                pair.repeat(8)
            );
            let doc = super::parse(book.as_bytes(), "").unwrap();
            let left = Anchor {
                block: 0,
                byte: doc.blocks[0].text.find("guar").unwrap(),
            };
            let right = Anchor { block: 1, byte: 0 };
            let range = TextRange::new(
                left,
                Anchor {
                    byte: "anteed".len(),
                    ..right
                },
            );
            let mut pager = Pager::new(&doc, 80, 30, LayoutMode::Single);
            for width in [80, 16, 36] {
                pager.relayout(&doc, width, 30, LayoutMode::Single);
                let index = pager.search_index(&doc);
                let hit = &index.matches("guaranteed")[0];
                assert_eq!(hit.anchor, left);
                assert_eq!(pager.word_at(&doc, left), Some(range));
                assert_eq!(pager.word_at(&doc, right), Some(range));
                assert_eq!(pager.clipboard_text(&doc, range), "guaranteed");
                assert_eq!(pager.text_range(&doc, range), "guaranteed");
                let visual = pager
                    .lines(0)
                    .iter()
                    .filter_map(|line| index.visible_range(hit, line).map(|r| &line.text[r]))
                    .collect::<String>();
                assert_eq!(visual, "guaranteed");
                let cells = pager
                    .lines(0)
                    .iter()
                    .flat_map(|line| line.text_cells(&doc))
                    .filter(|cell| range.intersects(cell.source))
                    .map(|cell| doc.text_range(cell.source))
                    .collect::<String>();
                assert_eq!(cells, "guaranteed");
            }
            let literal = Pager::with_reflow(&doc, 80, 30, LayoutMode::Single, false);
            assert!(literal.search_index(&doc).matches("guaranteed").is_empty());
            assert_eq!(literal.clipboard_text(&doc, range), "guar-\n\nanteed");
            assert_eq!(
                literal.text_range(&doc, literal.word_at(&doc, right).unwrap()),
                "anteed"
            );
        }
    }

    #[test]
    fn wrapped_table_cells_keep_their_own_selection_and_search_addresses() {
        use botui_core::{LayoutMode, Pager};
        let doc = super::parse(b"<FictionBook><body><section><table><tr><td>Berlin Alexanderplatz</td><td/><td>Germany</td></tr></table></section></body></FictionBook>", "").unwrap();
        for width in [12, 36, 90] {
            let pager = Pager::new(&doc, width, 30, LayoutMode::Single);
            let index = pager.search_index(&doc);
            let mut cells = [String::new(), String::new()];
            for line in pager.lines(0) {
                for cell in line.text_cells(&doc) {
                    cells[cell.source.start.block].push_str(&doc.text_range(cell.source));
                }
            }
            assert_eq!(cells[0].replace(' ', ""), "BerlinAlexanderplatz");
            assert_eq!(cells[1], "Germany");
            for word in ["Alexanderplatz", "Germany"] {
                let hit = &index.matches(word)[0];
                let visible: String = pager
                    .lines(0)
                    .iter()
                    .filter_map(|line| {
                        index
                            .visible_range(hit, line)
                            .map(|range| &line.text[range])
                    })
                    .collect();
                assert_eq!(visible, word, "width {width}");
            }
        }
    }

    #[test]
    fn link_regions_follow_the_actual_xml_nodes_even_with_duplicate_labels() {
        use botui_core::{LayoutMode, Pager};
        let src = r##"<FictionBook xmlns:l="http://www.w3.org/1999/xlink"><body><section>
            <p>В 1991 году <a l:href="#n"> 1 </a> и 1 <a l:href="#m"><emphasis>1</emphasis></a>.</p>
        </section></body><body name="notes">
            <section id="n"><p>Первое</p></section><section id="m"><p>Второе</p></section>
        </body></FictionBook>"##;
        let doc = super::parse(src.as_bytes(), "").unwrap();
        let text = &doc.blocks[0].text;
        let first = text.find("1 и").unwrap();
        let last = text.rfind('1').unwrap();
        assert_eq!(doc.references.len(), 2);
        for (link, expected) in doc.references.iter().zip([first, last]) {
            assert_eq!(link.bytes, Some(expected..expected + 1));
            let pager = Pager::new(&doc, 80, 8, LayoutMode::Single);
            assert_eq!(pager.lines(0)[0].link_range(&doc, link), link.bytes);
        }
    }
}
