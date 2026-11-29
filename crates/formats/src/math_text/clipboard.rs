//! A native MathML fraction or radical has meaningful operators with no
//! corresponding source bytes. Supply them when copying a whole expression.
use super::{ElementRef, SourceText, script};
use botui_core::publisher::ClipboardReplacements;

pub(super) fn record(
    root: ElementRef<'_>,
    sources: &[Vec<SourceText>],
    replacements: &mut ClipboardReplacements,
) {
    let formula = if let Some(semantics) = root
        .child_elements()
        .find(|el| el.value().name() == "semantics")
    {
        let Some(presentation) = semantics.child_elements().next() else {
            return;
        };
        presentation
    } else {
        root
    };
    if !formula
        .descendants()
        .filter_map(ElementRef::wrap)
        .any(|el| matches!(el.value().name(), "mfrac" | "msqrt" | "mroot"))
    {
        return;
    }
    record_term(formula, sources, replacements);
}

pub(super) fn record_term(
    formula: ElementRef<'_>,
    sources: &[Vec<SourceText>],
    replacements: &mut ClipboardReplacements,
) {
    let mut spans = formula
        .descendants()
        .filter_map(ElementRef::wrap)
        .filter_map(|el| el.attr("data-botui-text")?.parse::<usize>().ok())
        .filter_map(|i| sources.get(i))
        .flatten();
    let Some(first) = spans.next() else { return };
    let mut end = first.end;
    for span in spans {
        if span.start.block != first.start.block || span.start.byte < end {
            return;
        }
        end = span.end;
    }
    if let Some(value) = linear(formula, 0) {
        replacements
            .entry(first.start.block)
            .or_default()
            .push((first.start.byte..end, value));
    }
}

fn linear(node: ElementRef<'_>, depth: usize) -> Option<String> {
    if depth > 64 {
        return None;
    }
    let children = || node.child_elements();
    let name = node.value().name();
    if matches!(name, "mi" | "mn" | "mo" | "mtext" | "ms") {
        return Some(node.text().collect());
    }
    let mut iter = children();
    let parts = |el| linear(el, depth + 1);
    match name {
        "mrow" | "math" | "mstyle" => children().map(parts).collect(),
        "msqrt" => Some(format!(
            "√({})",
            children().map(parts).collect::<Option<String>>()?
        )),
        "mfrac" | "mroot" | "msup" | "msub" => {
            let a = iter.next()?;
            let b = iter.next()?;
            if iter.next().is_some() {
                return None;
            }
            let base = parts(a)?;
            let rhs = parts(b)?;
            let grouped = |mut el: ElementRef<'_>, value: String| {
                // Publishers can wrap an operand in any number of styling rows.
                while matches!(el.value().name(), "mrow" | "mstyle") {
                    let mut items = el.child_elements();
                    match (items.next(), items.next()) {
                        (Some(child), None) => el = child,
                        _ => break,
                    }
                }
                if matches!(el.value().name(), "mfrac" | "mrow" | "mstyle")
                    || (matches!(name, "msup" | "msub")
                        && matches!(el.value().name(), "msup" | "msub"))
                {
                    format!("({value})")
                } else {
                    value
                }
            };
            Some(match name {
                "mfrac" if node.attr("linethickness") != Some("0") => {
                    format!("{}/{}", grouped(a, base), grouped(b, rhs))
                }
                "mfrac" => format!(r"{{{base} \atop {rhs}}}"),
                "mroot" => format!("root({base}, {rhs})"),
                _ => {
                    let upper = name == "msup";
                    let suffix = script(&rhs, upper)
                        .unwrap_or_else(|| format!("{}({rhs})", if upper { "^" } else { "_" }));
                    format!("{}{suffix}", grouped(a, base))
                }
            })
        }
        _ => None,
    }
}
