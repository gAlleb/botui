use botui_core::Block;
use ego_tree::iter::Edge;
use scraper::{Html, Node};
use xmlparser::{ElementEnd, Token, Tokenizer};

/// HTML ignores the slash in a non-void tag like `<title/>` and can consume
/// the rest of the chapter as title text. Expand XML empty elements for display;
/// CFI mapping still reads the original XHTML.
pub(super) fn parse_document(source: &str) -> Html {
    if !source.contains("/>") {
        return Html::parse_document(source);
    }
    let mut expanded = String::new();
    let mut copied = 0;
    let mut name = "";
    for token in Tokenizer::from(source).map_while(Result::ok) {
        match token {
            Token::ElementStart { span, .. } => name = &source[span.start() + 1..span.end()],
            Token::ElementEnd {
                end: ElementEnd::Empty,
                span,
            } => {
                // An explicit HTML </br> would introduce a second line break.
                if matches!(
                    name,
                    "area"
                        | "base"
                        | "br"
                        | "col"
                        | "embed"
                        | "hr"
                        | "img"
                        | "input"
                        | "link"
                        | "meta"
                        | "param"
                        | "source"
                        | "track"
                        | "wbr"
                ) {
                    continue;
                }
                expanded.push_str(&source[copied..span.start()]);
                expanded.push_str("></");
                expanded.push_str(name);
                expanded.push('>');
                copied = span.end();
            }
            _ => {}
        }
    }
    if copied == 0 {
        return Html::parse_document(source);
    }
    expanded.push_str(&source[copied..]);
    Html::parse_document(&expanded)
}

/// Collapse book whitespace and remove control bytes before text reaches a terminal.
pub(super) fn clean(input: &str) -> String {
    let mut out = String::new();
    append_text(&mut out, input);
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

// Keep one pending ASCII space. Its byte position is also the beginning of
// the next inline run, so extracting thousands of offsets stays linear.
pub(super) fn append_text(out: &mut String, text: &str) {
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
        } else if !ch.is_control() {
            out.push(ch);
        }
    }
}

fn heading(name: &str) -> bool {
    matches!(name, "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
}

fn boundary(name: &str) -> bool {
    heading(name)
        || matches!(
            name,
            "p" | "div"
                | "section"
                | "article"
                | "blockquote"
                | "li"
                | "br"
                | "tr"
                | "pre"
                | "hr"
                | "figcaption"
                | "dt"
                | "dd"
        )
}

fn flush(buffer: &mut String, is_heading: bool, blocks: &mut Vec<Block>) {
    if buffer.ends_with(' ') {
        buffer.pop();
    }
    if !buffer.is_empty() {
        blocks.push(Block {
            text: std::mem::take(buffer),
            heading: is_heading,
        });
    }
}

pub(super) struct RawLink {
    pub node: ego_tree::NodeId,
    pub block: usize,
    pub byte: usize,
    pub backlink: bool,
    pub id: Option<String>,
    pub image: bool,
    pub label: String,
    pub href: String,
}
impl RawLink {
    pub fn text_range(&self, blocks: &[Block]) -> Option<std::ops::Range<usize>> {
        if self.image || self.label.is_empty() {
            return None;
        }
        let tail = blocks.get(self.block)?.text.get(self.byte..)?;
        let trimmed = tail.trim_start();
        let start = self.byte + tail.len() - trimmed.len();
        trimmed
            .starts_with(&self.label)
            .then_some(start..start + self.label.len())
    }
}
pub(super) type TextOrigins =
    std::collections::HashMap<ego_tree::NodeId, (botui_core::Anchor, usize)>;

#[derive(Default)]
pub(super) struct ChapterMarkers {
    pub explicit: std::collections::BTreeSet<usize>,
    pub headings: std::collections::BTreeSet<usize>,
    pub heading_levels: std::collections::BTreeMap<usize, u8>,
}

pub(super) fn append_blocks(
    dom: &Html,
    blocks: &mut Vec<Block>,
    links: &mut Vec<RawLink>,
    tables: &mut std::collections::BTreeMap<usize, botui_core::TableRow>,
) -> Vec<(String, botui_core::Anchor)> {
    extract(
        dom,
        blocks,
        links,
        tables,
        None,
        &mut ChapterMarkers::default(),
    )
}

pub(super) fn extract(
    dom: &Html,
    blocks: &mut Vec<Block>,
    links: &mut Vec<RawLink>,
    tables: &mut std::collections::BTreeMap<usize, botui_core::TableRow>,
    origins: Option<&mut TextOrigins>,
    chapters: &mut ChapterMarkers,
) -> Vec<(String, botui_core::Anchor)> {
    let Some(body) = dom
        .root_element()
        .child_elements()
        .find(|e| e.value().name() == "body")
    else {
        return vec![];
    };
    extract_element(body, blocks, links, tables, origins, chapters)
}

pub(super) fn extract_element(
    body: scraper::ElementRef<'_>,
    blocks: &mut Vec<Block>,
    links: &mut Vec<RawLink>,
    tables: &mut std::collections::BTreeMap<usize, botui_core::TableRow>,
    mut origins: Option<&mut TextOrigins>,
    chapters: &mut ChapterMarkers,
) -> Vec<(String, botui_core::Anchor)> {
    let mut ids = Vec::new();
    let mut buffer = String::new();
    let mut is_heading = false;
    let mut heading_start = 0;
    let mut hidden = None;
    let mut table_start = None;
    let mut table_rows = vec![];
    let mut columns = 0;
    let mut svg_index = 0;
    // Publishers may start a chapter at h1 or h2. Lower-ranked headings
    // within the same spine document are navigation targets within it.
    let mut primary_heading = None;
    let mut heading_starts = Vec::new();
    for edge in body.traverse() {
        match edge {
            Edge::Open(node) if hidden.is_none() => match node.value() {
                Node::Element(el) => {
                    let name = el.name();
                    if el.attr("hidden").is_none() {
                        let start = || blocks.len() + usize::from(!buffer.trim().is_empty());
                        if matches!(name, "h1" | "h2") {
                            let rank = name.as_bytes()[1];
                            if primary_heading.is_none_or(|level| rank < level) {
                                heading_starts.clear();
                                primary_heading = Some(rank);
                            }
                            if primary_heading == Some(rank) {
                                heading_starts.push(start());
                            }
                        }
                        if ["epub:type", "role"]
                            .iter()
                            .filter_map(|attr| el.attr(attr))
                            .flat_map(str::split_ascii_whitespace)
                            .any(|v| matches!(v, "chapter" | "part" | "doc-chapter" | "doc-part"))
                        {
                            chapters.explicit.insert(start());
                        }
                    }
                    if name == "svg" && el.attr("hidden").is_none() {
                        links.push(RawLink {
                            node: node.id(),
                            block: blocks.len(),
                            byte: 0,
                            backlink: false,
                            id: None,
                            image: true,
                            label: scraper::ElementRef::wrap(node)
                                .and_then(|e| {
                                    e.child_elements().find(|n| n.value().name() == "title")
                                })
                                .map(|e| clean(&e.text().collect::<String>()))
                                .unwrap_or_default(),
                            href: format!("{}{}", super::svg::INLINE, svg_index),
                        });
                        svg_index += 1;
                    }
                    if name == "tr" && el.attr("hidden").is_none() {
                        flush(&mut buffer, is_heading, blocks);
                        let cells: Vec<_> = scraper::ElementRef::wrap(node)
                            .into_iter()
                            .flat_map(|e| e.child_elements())
                            .filter(|c| matches!(c.value().name(), "td" | "th"))
                            .collect();
                        let header = cells.iter().any(|c| c.value().name() == "th");
                        table_start = Some((
                            blocks.len(),
                            header,
                            cells
                                .iter()
                                .map(|c| clean(&c.text().collect::<Vec<_>>().join(" ")))
                                .collect::<Vec<_>>(),
                        ));
                    }
                    if el.attr("hidden").is_none()
                        && !matches!(name, "script" | "style" | "template" | "noscript")
                        && let Some(id) = el.attr("id").or_else(|| el.attr("name"))
                    {
                        let next =
                            blocks.len() + usize::from(boundary(name) && !buffer.trim().is_empty());
                        ids.push((
                            id.to_owned(),
                            botui_core::Anchor {
                                block: next,
                                byte: if boundary(name) { 0 } else { buffer.len() },
                            },
                        ));
                    }
                    if (matches!(name, "script" | "style" | "template" | "svg" | "noscript")
                        && !super::tex::script(el))
                        || el.attr("hidden").is_some()
                    {
                        hidden = Some(node.id());
                    } else if matches!(name, "a" | "img" | "object") {
                        let image = name != "a";
                        if let Some(href) = el
                            .attr(if name == "object" {
                                "data"
                            } else if image {
                                "src"
                            } else {
                                "href"
                            })
                            .filter(|v| !v.trim().is_empty())
                        {
                            let label = if image {
                                el.attr("alt")
                                    .or_else(|| el.attr("title"))
                                    .unwrap_or("")
                                    .to_owned()
                            } else {
                                scraper::ElementRef::wrap(node)
                                    .map(|e| clean(&e.text().collect::<String>()))
                                    .unwrap_or_default()
                            };
                            links.push(RawLink {
                                node: node.id(),
                                block: blocks.len(),
                                byte: buffer.len(),
                                id: el.attr("id").or_else(|| el.attr("name")).map(str::to_owned),
                                backlink: ["epub:type", "role"]
                                    .iter()
                                    .filter_map(|attr| el.attr(attr))
                                    .flat_map(str::split_ascii_whitespace)
                                    .any(|v| matches!(v, "backlink" | "doc-backlink")),
                                image,
                                label,
                                href: href.to_owned(),
                            });
                        }
                    } else if boundary(name) {
                        flush(&mut buffer, is_heading, blocks);
                        if heading(name) {
                            is_heading = true;
                            heading_start = blocks.len();
                        }
                    } else if matches!(name, "td" | "th") {
                        buffer.push(' ');
                    }
                }
                Node::Text(text) => {
                    let byte = buffer.len();
                    append_text(&mut buffer, text);
                    if byte < buffer.len()
                        && let Some(origins) = origins.as_deref_mut()
                    {
                        origins.insert(
                            node.id(),
                            (
                                botui_core::Anchor {
                                    block: blocks.len(),
                                    byte,
                                },
                                buffer.len(),
                            ),
                        );
                    }
                }
                _ => {}
            },
            Edge::Close(node) => {
                if hidden == Some(node.id()) {
                    hidden = None;
                } else if hidden.is_none()
                    && node
                        .value()
                        .as_element()
                        .is_some_and(|el| el.name() == "table")
                {
                    for start in table_rows.drain(..) {
                        if let Some(row) = tables.get_mut(&start) {
                            row.columns = columns;
                        }
                    }
                    columns = 0;
                } else if hidden.is_none()
                    && let Some(el) = node.value().as_element()
                    && boundary(el.name())
                {
                    flush(&mut buffer, is_heading, blocks);
                    if el.name() == "tr"
                        && let Some((start, header, cells)) = table_start.take()
                        && start < blocks.len()
                        && !cells.is_empty()
                    {
                        columns = columns.max(cells.len());
                        table_rows.push(start);
                        tables.insert(
                            start,
                            botui_core::TableRow {
                                end: blocks.len(),
                                header,
                                cells,
                                columns: 0,
                            },
                        );
                    }
                    if heading(el.name()) {
                        if is_heading && blocks.len() > heading_start {
                            chapters
                                .heading_levels
                                .insert(blocks.len() - 1, el.name().as_bytes()[1] - b'0');
                        }
                        is_heading = false;
                    }
                }
            }
            _ => {}
        }
    }
    flush(&mut buffer, is_heading, blocks);
    chapters.headings.extend(heading_starts);
    ids
}
