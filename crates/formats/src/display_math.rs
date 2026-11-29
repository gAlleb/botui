//! Retain a bounded presentation MathML tree before adapting it to terminal cells.
use botui_core::{
    Anchor, TextRange,
    publisher::{DisplayFormula, SourceText},
};
use scraper::{ElementRef, Html, Node};
use std::{collections::BTreeMap, fmt::Write, sync::Arc};

pub(super) fn display_formulas(
    dom: &Html,
    sources: &[Vec<SourceText>],
) -> BTreeMap<Anchor, Arc<DisplayFormula>> {
    let roots = dom
        .tree
        .nodes()
        .filter_map(ElementRef::wrap)
        .filter(|e| e.value().name() == "math" && e.attr("display") == Some("block"));
    let mut formulas = BTreeMap::new();
    let mut budget = 512 * 1024;
    for root in roots {
        let mut markup = String::new();
        let mut tokens = Vec::new();
        let mut remaining = 512;
        if serialize(root, sources, &mut markup, &mut tokens, 0, &mut remaining).is_none() {
            continue;
        }
        let Some(mut range) = tokens.iter().flatten().copied().reduce(TextRange::union) else {
            continue;
        };
        // Decorations in a converted TeX formula can retain the address of the
        // whole expression while its operands carry narrower source ranges.
        if let Some(span) = root
            .ancestors()
            .filter_map(ElementRef::wrap)
            .find_map(|el| {
                let owner = el.attr("data-botui-equation")?.parse::<usize>().ok()?;
                sources.get(owner)?.first()
            })
        {
            range = range.union(TextRange::new(
                span.start,
                Anchor {
                    byte: span.end,
                    ..span.start
                },
            ));
        }
        let cost = markup.len()
            + tokens
                .iter()
                .map(|v| v.len() * size_of::<TextRange>())
                .sum::<usize>();
        if cost > budget {
            break;
        }
        budget -= cost;
        formulas.insert(
            range.start,
            Arc::new(DisplayFormula {
                markup,
                range,
                tokens,
            }),
        );
    }
    formulas
}

fn serialize(
    el: ElementRef<'_>,
    sources: &[Vec<SourceText>],
    out: &mut String,
    tokens: &mut Vec<Vec<TextRange>>,
    depth: usize,
    remaining: &mut usize,
) -> Option<()> {
    if depth > 32 || out.len() > 16 * 1024 {
        return None;
    }
    *remaining = remaining.checked_sub(1)?;
    let name = el.value().name();
    // Annotation payloads often contain a second copy of the same expression.
    if matches!(name, "annotation" | "annotation-xml") {
        return Some(());
    }
    if !name.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    write!(out, "<{name}").ok()?;
    for attr in [
        "display",
        "mathvariant",
        "displaystyle",
        "stretchy",
        "fence",
        "accent",
        "accentunder",
        "movablelimits",
        "columnalign",
        "dir",
        "open",
        "close",
        "separators",
        "linethickness",
        "rowspan",
        "columnspan",
    ] {
        if let Some(value) = el.attr(attr) {
            if value.len() > 64 || value.contains(['<', '>', '&', '"']) {
                return None;
            }
            if matches!(attr, "rowspan" | "columnspan")
                && !(1..=32).contains(&value.parse::<usize>().ok()?)
            {
                return None;
            }
            if attr == "linethickness"
                && !matches!(value, "0" | "0px" | "thin" | "medium" | "thick")
            {
                return None;
            }
            write!(out, " {attr}=\"{value}\"").ok()?;
        }
    }
    if matches!(name, "mi" | "mn" | "mo" | "ms" | "mtext") {
        let owner = el
            .attr("data-botui-text")
            .and_then(|n| n.parse::<usize>().ok())
            .or_else(|| {
                el.ancestors()
                    .filter_map(ElementRef::wrap)
                    .find_map(|p| p.attr("data-botui-equation")?.parse().ok())
            })?;
        let spans = sources.get(owner)?;
        let first = spans.first()?;
        let last = spans.last()?;
        let range = TextRange::new(
            first.start,
            Anchor {
                byte: last.end,
                ..last.start
            },
        );
        // MathML tokens contain direct text. Bound it before allocating the
        // per-character source map or descending through any hidden children.
        if el.child_elements().next().is_some() {
            return None;
        }
        let size = el.text().try_fold(0usize, |len, t| {
            len.checked_add(t.len()).filter(|&n| n <= 4096)
        })?;
        let mut token = String::with_capacity(size);
        token.extend(el.text());
        let points = if spans.len() == 1
            && first.display.is_none()
            && token.len() == range.end.byte - range.start.byte
            && el.attr("data-botui-text").is_some()
        {
            token
                .char_indices()
                .map(|(i, c)| {
                    TextRange::new(
                        Anchor {
                            byte: first.start.byte + i,
                            ..first.start
                        },
                        Anchor {
                            byte: first.start.byte + i + c.len_utf8(),
                            ..first.start
                        },
                    )
                })
                .collect()
        } else {
            vec![range]
        };
        tokens.push(points);
        write!(out, " mathcolor=\"#{:06x}\"", tokens.len()).ok()?;
    }
    out.push('>');
    for child in el.children() {
        if let Some(e) = ElementRef::wrap(child) {
            serialize(e, sources, out, tokens, depth + 1, remaining)?;
        } else if let Node::Text(t) = child.value() {
            if t.len() > 4096 {
                return None;
            }
            for c in t.chars() {
                match c {
                    '&' => out.push_str("&amp;"),
                    '<' => out.push_str("&lt;"),
                    '>' => out.push_str("&gt;"),
                    c => out.push(c),
                }
            }
        }
    }
    write!(out, "</{name}>").ok()?;
    (out.len() <= 16 * 1024).then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_tokens_deep_trees_and_unbounded_spans_keep_the_text_representation() {
        let token = "<mi data-botui-text='0'>x</mi>";
        let source = vec![vec![SourceText {
            display: None,
            start: Anchor::default(),
            end: 1,
            child: 0,
        }]];
        let count = |body: &str| {
            let dom = Html::parse_document(&format!("<math display='block'>{body}</math>"));
            display_formulas(&dom, &source).len()
        };
        assert_eq!(count(token), 1);
        assert_eq!(
            count(&format!(
                "<mi data-botui-text='0'>{}</mi>",
                "x".repeat(4097)
            )),
            0
        );
        assert_eq!(
            count(&format!(
                "{}{token}{}",
                "<mrow>".repeat(40),
                "</mrow>".repeat(40)
            )),
            0
        );
        assert_eq!(
            count(&format!(
                "<mtable><mtr><mtd columnspan='65534'>{token}</mtd></mtr></mtable>"
            )),
            0
        );
    }
}
