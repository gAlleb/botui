//! Connect converted MathML operands to the immutable TeX source. The TeX
//! converter does not emit source locations. Match its leaves against literal
//! input and single-symbol commands, keeping the formula address for generated
//! material such as the implicit fences in a pmatrix.
use botui_core::publisher::SourceText;
use math_core::{LatexToMathML, MathDisplay};
use scraper::{ElementRef, Html, Node};
use std::{collections::HashMap, ops::Range};

pub(crate) fn mark_operands<'a>(
    dom: &mut Html,
    sources: &mut Vec<Vec<SourceText>>,
    block: impl Fn(usize) -> Option<&'a str>,
    mut complete: impl FnMut(&SourceText, Range<usize>),
) {
    let mut commands = HashMap::new();
    let converter = LatexToMathML::new(Default::default(), Vec::new()).expect("no custom macros");
    let mut marked = Vec::new();
    for host in dom.tree.nodes().filter_map(ElementRef::wrap) {
        let Some(span) = host
            .attr("data-botui-equation")
            .and_then(|owner| sources.get(owner.parse::<usize>().ok()?))
            .and_then(|owner| owner.first())
        else {
            continue;
        };
        let Some(raw) = block(span.start.block) else {
            continue;
        };
        // EPUB's canonical block omits trailing paragraph whitespace, even if
        // that whitespace belonged to the last text node in the source DOM.
        let Some(tex) = raw.get(span.start.byte..span.end.min(raw.len())) else {
            continue;
        };
        // Block quote prefixes and other normalized Markdown can interrupt the
        // source. Do not claim exact offsets if the parser changed the bytes.
        if span.display.is_some() || tex.len() > 16 * 1024 {
            continue;
        }
        let projected = project(tex, &converter, &mut commands);
        let leaves: Vec<_> = host
            .descendants()
            .filter_map(ElementRef::wrap)
            .filter(token)
            .map(|el| (el.id(), el.text().collect::<String>()))
            .filter(|(_, value)| !value.is_empty())
            .take(513)
            .collect();
        if leaves.len() > 512 {
            continue;
        }
        let offsets = projected.locate(&leaves);
        let mut extent: Option<Range<usize>> = None;
        let first_leaf = marked.len();
        for ((id, value), offset) in leaves.iter().zip(offsets) {
            let Some(bytes) = offset.and_then(|at| projected.source(at, value.len())) else {
                continue;
            };
            let source = span.start.byte + bytes.start..span.start.byte + bytes.end;
            extent = Some(extent.map_or(source.clone(), |r| {
                r.start.min(source.start)..r.end.max(source.end)
            }));
            let mapped = SourceText {
                start: botui_core::Anchor {
                    byte: source.start,
                    ..span.start
                },
                end: source.end,
                display: (raw[source] != *value).then(|| value.clone()),
                child: 0,
            };
            marked.push((*id, mapped));
        }
        if leaves.len() > 1
            && marked.len() - first_leaf == leaves.len()
            && let Some(extent) = extent
        {
            complete(span, extent);
        }
    }
    for (id, span) in marked {
        if let Node::Element(el) = dom.tree.get_mut(id).unwrap().value() {
            crate::publisher::set_attr(el, "data-botui-text", &sources.len().to_string());
            sources.push(vec![span]);
        }
    }
}

fn token(el: &ElementRef<'_>) -> bool {
    matches!(el.value().name(), "mi" | "mn" | "mo" | "mtext" | "ms")
}

struct Projected {
    text: String,
    atoms: Vec<(Range<usize>, Range<usize>)>,
}

impl Projected {
    /// Agree in both directions before associating a repeated symbol with a byte.
    /// If TeX reordered the operands (e.g. the index of a radical), a distinct
    /// single occurrence is still unambiguous.
    fn locate(&self, leaves: &[(ego_tree::NodeId, String)]) -> Vec<Option<usize>> {
        let mut left = 0;
        let mut right = self.text.len();
        let mut forward: Vec<_> = leaves
            .iter()
            .map(|(_, value)| {
                let start = left + self.text[left..].find(value)?;
                left = start + value.len();
                Some(start)
            })
            .collect();
        for ((_, value), pos) in leaves.iter().zip(&mut forward).rev() {
            let backward = self.text[..right].rfind(value);
            if let Some(start) = backward {
                right = start;
            }
            if pos.is_none() || *pos != backward {
                let only = self.text.find(value);
                *pos = only.filter(|&start| {
                    self.text.rfind(value) == Some(start)
                        && leaves.iter().filter(|(_, v)| v == value).take(2).count() == 1
                });
            }
        }
        forward
    }

    fn source(&self, start: usize, len: usize) -> Option<Range<usize>> {
        let end = start + len;
        let first = self.atoms.partition_point(|(bytes, _)| bytes.end <= start);
        let last = self.atoms.partition_point(|(bytes, _)| bytes.start < end);
        let slice = &self.atoms[first..last];
        let (a, s) = slice.first()?;
        let (b, e) = slice.last()?;
        (a.start == start && b.end == end).then_some(s.start..e.end)
    }
}

fn project<'a>(
    tex: &'a str,
    converter: &LatexToMathML,
    commands: &mut HashMap<&'a str, Option<String>>,
) -> Projected {
    let mut input = String::new();
    let mut atoms = Vec::new();
    let mut pos = 0;
    while pos < tex.len() {
        let rest = &tex[pos..];
        let ch = rest.chars().next().unwrap();
        let start = pos;
        pos += ch.len_utf8();
        let value = match ch {
            '%' => {
                pos += tex[pos..].find('\n').unwrap_or(tex.len() - pos);
                continue;
            }
            '{' | '}' | '_' | '^' | '&' => continue,
            c if c.is_whitespace() => continue,
            '\\' => {
                let name = &tex[pos..];
                pos += if name.starts_with(|c: char| c.is_ascii_alphabetic()) {
                    name.bytes().take_while(u8::is_ascii_alphabetic).count()
                } else {
                    name.chars().next().map_or(0, char::len_utf8)
                };
                let command = &tex[start..pos];
                if matches!(command, r"\begin" | r"\end")
                    && let Some(name) = tex[pos..].strip_prefix('{')
                    && let Some(close) = name.find('}')
                {
                    pos += close + 2;
                    continue;
                }
                if command.len() > 64 || (commands.len() >= 512 && !commands.contains_key(command))
                {
                    continue;
                }
                // Only a command which the same engine translates to a
                // single token can claim that token's address.
                let Some(token) = commands.entry(command).or_insert_with(|| {
                    let output = converter
                        .convert_with_local_state(command, MathDisplay::Inline)
                        .ok()?;
                    let fragment = Html::parse_fragment(&output.mathml);
                    let mut leaves = fragment
                        .tree
                        .nodes()
                        .filter_map(ElementRef::wrap)
                        .filter(token);
                    let value = leaves.next()?.text().collect::<String>();
                    (leaves.next().is_none() && !value.is_empty()).then_some(value)
                }) else {
                    continue;
                };
                token
            }
            '-' => "−",
            _ => &tex[start..pos],
        };
        let offset = input.len();
        input.push_str(value);
        atoms.push((offset..input.len(), start..pos));
    }
    Projected { text: input, atoms }
}
