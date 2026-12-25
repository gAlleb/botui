//! CommonMark reuses the ebook layout engine; both views address the original bytes.
use super::{Result, invalid};
use botui_core::{
    Anchor, Block, ContentsEntry, Document, Markdown, Reference, Target,
    publisher::{Chapter, SourceText, Stylesheets},
};
use pulldown_cmark::{BlockQuoteKind, CodeBlockKind, Event, Options, Parser, Tag, TagEnd, html};
use std::{borrow::Cow, fs::File, io::Read, ops::Range, path::Path, sync::Arc};

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
pub(super) fn open(path: &Path) -> Result<Document> {
    let mut raw = String::new();
    File::open(path)?
        .take((4 << 20) + 1)
        .read_to_string(&mut raw)?;
    if raw.len() > 4 << 20 {
        return Err(invalid("Markdown exceeds 4 MiB text limit").into());
    }
    Ok(parse(
        raw,
        path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Markdown"),
    ))
}

fn mark_passage(
    text: &str,
    range: Range<usize>,
    raw: &str,
    sources: &mut Vec<Vec<SourceText>>,
    passages: &mut Vec<SourceText>,
) -> usize {
    let source = SourceText {
        start: Anchor {
            block: 0,
            byte: range.start,
        },
        end: range.end,
        child: 0,
        display: (raw[range.clone()] != *text).then(|| text.to_owned()),
    };
    let id = sources.len();
    sources.push(vec![source.clone()]);
    passages.push(source);
    id
}

fn marked(
    text: &str,
    range: Range<usize>,
    raw: &str,
    sources: &mut Vec<Vec<SourceText>>,
    passages: &mut Vec<SourceText>,
    syntax: u8,
) -> String {
    let id = mark_passage(text, range, raw, sources, passages);
    format!(
        "<span data-botui-text='{id}' data-botui-syntax='{syntax}'>{}</span>",
        escape(text)
    )
}

// Inline code replaces line endings with spaces and may trim one padding space.
// Map those normalized characters individually so selections remain exact.
fn inline_code(
    text: &str,
    range: Range<usize>,
    raw: &str,
    sources: &mut Vec<Vec<SourceText>>,
    passages: &mut Vec<SourceText>,
) -> String {
    if let Some(at) = raw[range.clone()].find(text) {
        return marked(
            text,
            range.start + at..range.start + at + text.len(),
            raw,
            sources,
            passages,
            2,
        );
    }
    let ticks = raw[range.clone()]
        .bytes()
        .take_while(|b| *b == b'`')
        .count();
    let mut at = range.start + ticks;
    let end = range.end.saturating_sub(ticks);
    if raw
        .get(at..end)
        .is_some_and(|s| s.starts_with([' ', '\n', '\r']) && s.ends_with([' ', '\n', '\r']))
        && !text.chars().all(|c| c == ' ')
    {
        at += if raw[at..end].starts_with("\r\n") {
            2
        } else {
            1
        };
    }
    let mut out = String::new();
    for c in text.chars() {
        let len = if raw[at..end].starts_with("\r\n") {
            2
        } else {
            raw[at..end].chars().next().map_or(0, char::len_utf8)
        };
        if len == 0 {
            break;
        }
        out.push_str(&marked(
            &c.to_string(),
            at..at + len,
            raw,
            sources,
            passages,
            2,
        ));
        at += len;
    }
    out
}

// A small lexical highlighter: no compiled grammar bundle or runtime installation.
fn code(
    text: &str,
    range: Range<usize>,
    raw: &str,
    sources: &mut Vec<Vec<SourceText>>,
    passages: &mut Vec<SourceText>,
    language: &str,
) -> String {
    let range = raw[range.clone()].find(text).map_or(range.clone(), |at| {
        range.start + at..range.start + at + text.len()
    });
    if matches!(language, "md" | "markdown")
        && text.len() <= 65536
        && raw.get(range.clone()) == Some(text)
    {
        return markdown_code(text, range.start, raw, sources, passages);
    }
    let known = matches!(
        language,
        "rs" | "rust"
            | "py"
            | "python"
            | "js"
            | "javascript"
            | "ts"
            | "typescript"
            | "json"
            | "toml"
            | "sh"
            | "bash"
            | "c"
            | "cpp"
            | "go"
            | "java"
            | "yaml"
            | "yml"
            | "sql"
    );
    if !known || text.len() > 65536 || raw.get(range.clone()) != Some(text) {
        return marked(text, range, raw, sources, passages, 0);
    }
    let mut out = String::new();
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        let c = rest.chars().next().unwrap();
        let (len, tone) = if rest.starts_with("//")
            || (c == '#'
                && matches!(
                    language,
                    "py" | "python" | "sh" | "bash" | "yaml" | "yml" | "toml"
                ))
            || (rest.starts_with("--") && language == "sql")
        {
            (rest.find('\n').unwrap_or(rest.len()), 3)
        } else if c == '"' || c == '\'' || c == '`' {
            let mut escaped = false;
            let mut end = rest.len();
            for (i, ch) in rest.char_indices().skip(1) {
                if ch == c && !escaped {
                    end = i + ch.len_utf8();
                    break;
                }
                escaped = ch == '\\' && !escaped;
            }
            (end, 2)
        } else if c.is_alphanumeric() || c == '_' {
            let len = rest
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(rest.len());
            let word = &rest[..len];
            let tone = if c.is_ascii_digit() {
                4
            } else if matches!(
                word,
                "fn" | "let"
                    | "mut"
                    | "pub"
                    | "use"
                    | "impl"
                    | "struct"
                    | "enum"
                    | "match"
                    | "self"
                    | "Self"
                    | "const"
                    | "static"
                    | "async"
                    | "await"
                    | "def"
                    | "class"
                    | "import"
                    | "from"
                    | "as"
                    | "if"
                    | "else"
                    | "elif"
                    | "for"
                    | "while"
                    | "in"
                    | "return"
                    | "yield"
                    | "true"
                    | "false"
                    | "True"
                    | "False"
                    | "None"
                    | "null"
                    | "function"
                    | "var"
                    | "new"
                    | "export"
                    | "default"
                    | "interface"
                    | "type"
                    | "switch"
                    | "case"
                    | "break"
                    | "continue"
                    | "try"
                    | "catch"
                    | "throw"
                    | "package"
                    | "func"
                    | "SELECT"
                    | "FROM"
                    | "WHERE"
            ) {
                1
            } else {
                0
            };
            (len, tone)
        } else if c.is_whitespace() {
            (
                rest.find(|c: char| !c.is_whitespace())
                    .unwrap_or(rest.len()),
                0,
            )
        } else {
            (c.len_utf8(), 0)
        };
        out.push_str(&marked(
            &text[at..at + len],
            range.start + at..range.start + at + len,
            raw,
            sources,
            passages,
            tone,
        ));
        at += len;
    }
    out
}
// Highlight Markdown examples and source without changing any source bytes.
fn markdown_code(
    text: &str,
    start: usize,
    raw: &str,
    sources: &mut Vec<Vec<SourceText>>,
    passages: &mut Vec<SourceText>,
) -> String {
    let mut out = String::new();
    let mut at = start;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let tone = if trimmed.starts_with('#')
            || (!trimmed.trim().is_empty() && trimmed.trim().chars().all(|c| c == '=' || c == '-'))
        {
            1
        } else if trimmed.starts_with('>')
            || trimmed.starts_with("```")
            || trimmed.starts_with("~~~")
        {
            3
        } else {
            0
        };
        if tone != 0 {
            out.push_str(&marked(
                line,
                at..at + line.len(),
                raw,
                sources,
                passages,
                tone,
            ));
        } else {
            // Delimiters, inline code and URLs remain visible in a code sample.
            let mut offset = 0;
            while offset < line.len() {
                let rest = &line[offset..];
                let c = rest.chars().next().unwrap();
                let (len, tone) = if c == '`' {
                    (rest[1..].find('`').map_or(rest.len(), |i| i + 2), 2)
                } else if "*_~[]()!|".contains(c) {
                    (c.len_utf8(), 1)
                } else {
                    (
                        rest.char_indices()
                            .skip(1)
                            .find(|(_, c)| "`*_~[]()!|".contains(*c))
                            .map_or(rest.len(), |(i, _)| i),
                        0,
                    )
                };
                out.push_str(&marked(
                    &rest[..len],
                    at + offset..at + offset + len,
                    raw,
                    sources,
                    passages,
                    tone,
                ));
                offset += len;
            }
        }
        at += line.len();
    }
    out
}

// A dollar closing a supposed formula can actually open the next price, or
// belong to an inline code sample. Quote the ambiguous dollars before parsing
// so links, emphasis and code between prices retain their CommonMark meaning.
fn protect_literal_dollars(raw: &str, options: Options) -> (Cow<'_, str>, Vec<usize>) {
    let has_code = raw.contains('`');
    if !raw.contains('$') {
        return (Cow::Borrowed(raw), Vec::new());
    }
    let mut dollars = Vec::new();
    if raw
        .as_bytes()
        .windows(2)
        .any(|s| s[0] == b'$' && s[1].is_ascii_digit())
    {
        for (event, span) in Parser::new_ext(raw, options).into_offset_iter() {
            let Event::InlineMath(body) = event else {
                continue;
            };
            if !raw.as_bytes()[span.start + 1].is_ascii_digit() {
                continue;
            }
            // A closing dollar followed by a digit starts another price. A
            // currency label like USD$ after inline code can also close a
            // spurious formula without a second amount.
            let next_price = raw.as_bytes().get(span.end).is_some_and(u8::is_ascii_digit);
            let currency_after_code = body.contains('`')
                && body
                    .split_ascii_whitespace()
                    .next_back()
                    .is_some_and(|word| {
                        matches!(word.len(), 2 | 3) && word.bytes().all(|b| b.is_ascii_uppercase())
                    });
            if next_price || currency_after_code {
                dollars.extend([span.start, span.end - 1]);
            }
        }
    }
    if has_code {
        let mut previous = 0;
        for (event, code) in Parser::new_ext(raw, options - Options::ENABLE_MATH).into_offset_iter()
        {
            if !matches!(event, Event::Code(_)) || !raw[code.clone()].contains('$') {
                continue;
            }
            // Parse disjoint slices so the first broken sample cannot hide a
            // second price and sample later in the same paragraph.
            let start = previous;
            previous = code.end;
            if !raw[start..code.start].contains('$') {
                continue;
            }
            for (event, span) in Parser::new_ext(&raw[start..code.end], options).into_offset_iter()
            {
                let delimiters = match event {
                    Event::InlineMath(_) => 1,
                    Event::DisplayMath(_) => 2,
                    _ => continue,
                };
                if start + span.start < code.start && start + span.end > code.start {
                    let opener = start + span.start;
                    dollars.extend(opener..opener + delimiters);
                }
            }
        }
    }
    if dollars.is_empty() {
        return (Cow::Borrowed(raw), Vec::new());
    }
    dollars.sort_unstable();
    dollars.dedup();
    let mut escaped = String::with_capacity(raw.len() + dollars.len());
    let mut copied = 0;
    for at in &mut dollars {
        escaped.push_str(&raw[copied..*at]);
        copied = *at;
        *at = escaped.len();
        escaped.push('\\');
    }
    escaped.push_str(&raw[copied..]);
    (Cow::Owned(escaped), dollars)
}

// CommonMark consumes the backslash in LaTeX's alternate delimiters. Identify
// paired escapes in prose before the final parse, then let the math parser
// shield their contents from emphasis, links and other inline markup. Two
// bytes per delimiter keeps all offsets in the original Markdown coordinate space.
fn math_input(raw: &str, options: Options) -> Cow<'_, str> {
    let mut input = Cow::Borrowed(raw);
    if !(raw.contains(r"\(") || raw.contains(r"\[")) {
        return input;
    }
    let mut candidates = Vec::new();
    let mut code = false;
    let mut open = None;
    let mut block = 0;
    for (event, range) in Parser::new_ext(raw, options).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(_)) => code = true,
            Event::End(TagEnd::CodeBlock) => code = false,
            Event::Text(_)
                if !code && range.start > 0 && raw.as_bytes()[range.start - 1] == b'\\' =>
            {
                let at = range.start - 1;
                let ch = raw.as_bytes()[range.start];
                if !matches!(ch, b'(' | b')' | b'[' | b']')
                    || raw.as_bytes()[..range.start]
                        .iter()
                        .rev()
                        .take_while(|&&c| c == b'\\')
                        .count()
                        .is_multiple_of(2)
                {
                    continue;
                }
                match (ch, open) {
                    (b'(' | b'[', _) => open = Some((at, ch)),
                    (b')', Some((start, b'('))) | (b']', Some((start, b'['))) => {
                        let normalized = input.to_mut();
                        normalized.replace_range(start..start + 2, "$$");
                        normalized.replace_range(at..at + 2, "$$");
                        candidates.push((start..at + 2, block, false));
                        open = None;
                    }
                    _ => (),
                }
            }
            Event::End(
                TagEnd::Paragraph | TagEnd::Item | TagEnd::Heading(_) | TagEnd::TableCell,
            ) => {
                block += 1;
                open = None;
            }
            Event::Code(_) | Event::InlineMath(_) | Event::DisplayMath(_) | Event::Html(_) => {
                open = None
            }
            _ => (),
        }
    }
    // A malformed expression (for example an unclosed TeX brace) or a
    // neighbouring dollar can prevent the synthetic pair from parsing. Leave
    // such syntax to CommonMark with its original punctuation.
    if !candidates.is_empty() {
        let identify = |input: &str, candidates: &mut [(Range<usize>, usize, bool)]| {
            for (_, _, parsed) in candidates.iter_mut() {
                *parsed = false;
            }
            for (event, range) in Parser::new_ext(input, options).into_offset_iter() {
                if matches!(event, Event::DisplayMath(_))
                    && let Ok(i) =
                        candidates.binary_search_by_key(&range.start, |(r, _, _)| r.start)
                    && candidates[i].0.end == range.end
                {
                    candidates[i].2 = true;
                }
            }
        };
        identify(&input, &mut candidates);
        // Broken delimiters can pair across valid neighbors. Remove pairs that
        // cannot parse even by themselves, then recheck the surviving pairs in
        // their actual paragraph, list or block quote.
        let original_count = candidates.len();
        candidates.retain(|(range, _, parsed)| {
            if *parsed
                || Parser::new_ext(&input[range.clone()], options)
                    .into_offset_iter()
                    .any(|(e, r)| matches!(e, Event::DisplayMath(_)) && r == (0..range.len()))
            {
                return true;
            }
            for at in [range.start, range.end - 2] {
                input.to_mut().replace_range(at..at + 2, &raw[at..at + 2]);
            }
            false
        });
        if candidates.len() != original_count && !candidates.is_empty() {
            identify(&input, &mut candidates);
        }
        for block in candidates.chunk_by(|a, b| a.1 == b.1) {
            if block.iter().any(|(_, _, parsed)| !parsed) {
                for (range, _, _) in block {
                    for at in [range.start, range.end - 2] {
                        input.to_mut().replace_range(at..at + 2, &raw[at..at + 2]);
                    }
                }
            }
        }
    }
    input
}

fn parse(raw: String, fallback: &str) -> Document {
    let mut doc = Document::default();
    let mut sources = Vec::new();
    let mut passages = Vec::new();
    let mut events = Vec::new();
    let mut images = Vec::new();
    let mut language = None;
    let mut heading: Option<(usize, usize, String)> = None;
    let mut parents: Vec<(usize, usize)> = Vec::new();
    let mut links: Vec<(usize, String)> = Vec::new();
    let mut paragraphs = Vec::new();
    let mut separators = std::collections::HashMap::new();
    let mut lists: Vec<Option<u64>> = Vec::new();
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_GFM
        | Options::ENABLE_MATH;
    let (protected, inserted) = protect_literal_dollars(&raw, options);
    let original = |byte| byte - inserted.partition_point(|&at| at < byte);
    let input = math_input(&protected, options);
    let mut has_math = false;
    for (event, range) in Parser::new_ext(&input, options).into_offset_iter() {
        let range = original(range.start)..original(range.end);
        // These separators have no selectable source text of their own.
        // Key them to the next passage so formatting tags cannot swallow them.
        match &event {
            Event::SoftBreak | Event::End(TagEnd::TableCell) => {
                separators.insert(passages.len(), ' ');
            }
            Event::End(TagEnd::TableHead | TagEnd::TableRow) => {
                separators.insert(passages.len(), '\n');
            }
            _ => {}
        }
        if matches!(
            &event,
            Event::Start(
                Tag::Paragraph
                    | Tag::Heading { .. }
                    | Tag::Item
                    | Tag::CodeBlock(_)
                    | Tag::TableCell
            )
        ) {
            paragraphs.push(range.clone());
        }
        let display_math = matches!(event, Event::DisplayMath(_));
        match event {
            Event::Start(Tag::List(start)) => {
                lists.push(start);
                events.push(Event::Start(Tag::List(start)));
            }
            Event::End(TagEnd::List(ordered)) => {
                lists.pop();
                events.push(Event::End(TagEnd::List(ordered)));
            }
            Event::Start(Tag::Item) => {
                let marker = match lists.last_mut() {
                    Some(Some(number)) => {
                        let label = format!("{number}.");
                        *number = number.saturating_add(1);
                        label
                    }
                    _ => "•".into(),
                };
                // Task boxes replace the bullet; don't show two competing markers.
                let task = raw[range.clone()]
                    .lines()
                    .next()
                    .and_then(|line| line.trim_start().split_once(char::is_whitespace))
                    .is_some_and(|(_, text)| {
                        ["[ ]", "[x]", "[X]"].iter().any(|prefix| {
                            text.trim_start().strip_prefix(prefix).is_some_and(|rest| {
                                rest.is_empty() || rest.starts_with(char::is_whitespace)
                            })
                        })
                    });
                events.push(Event::InlineHtml(
                    format!(
                        "<li data-botui-marker='{}'>",
                        if task { "" } else { &marker }
                    )
                    .into(),
                ));
            }
            Event::Start(Tag::BlockQuote(Some(kind))) => {
                let (label, role) = match kind {
                    BlockQuoteKind::Note => ("Note", 12),
                    BlockQuoteKind::Tip => ("Tip", 13),
                    BlockQuoteKind::Important => ("Important", 14),
                    BlockQuoteKind::Warning => ("Warning", 15),
                    BlockQuoteKind::Caution => ("Caution", 16),
                };
                events.push(Event::InlineHtml(format!("<blockquote data-botui-role='{role}' data-botui-surface='{role}'><p class='alert-title'>{label}</p>").into()));
            }
            Event::Start(Tag::Heading { level, .. }) => {
                heading = Some((level as usize, range.start, String::new()));
                events.push(Event::Start(Tag::Heading {
                    level,
                    id: None,
                    classes: vec![],
                    attrs: vec![
                        (
                            "data-botui-role".into(),
                            Some((level as usize).to_string().into()),
                        ),
                        (
                            "data-botui-surface".into(),
                            Some((level as usize).to_string().into()),
                        ),
                    ],
                }));
            }
            Event::End(TagEnd::Heading(level)) => {
                if let Some((depth, byte, title)) = heading.take() {
                    while parents.last().is_some_and(|p| p.0 >= depth) {
                        parents.pop();
                    }
                    let mut entry = ContentsEntry::passage(Anchor { block: 0, byte }, title);
                    entry.parent = parents.last().map(|p| p.1);
                    parents.push((depth, doc.contents.len()));
                    doc.contents.push(entry);
                }
                events.push(Event::End(TagEnd::Heading(level)));
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                language = Some(match &kind {
                    CodeBlockKind::Fenced(s) => s
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase(),
                    _ => String::new(),
                });
                let label = language
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("text");
                events.push(Event::InlineHtml(format!("<div class='code-label' data-botui-role='10' data-botui-surface='10'>{}</div>", escape(label)).into()));
                events.push(Event::Start(Tag::CodeBlock(kind)));
            }
            Event::End(TagEnd::CodeBlock) => {
                language = None;
                events.push(Event::End(TagEnd::CodeBlock));
            }
            Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => {
                if let Some((_, _, title)) = &mut heading {
                    title.push_str(&text);
                }
                let fragment = if let Some(lang) = &language {
                    code(&text, range, &raw, &mut sources, &mut passages, lang)
                } else {
                    marked(&text, range, &raw, &mut sources, &mut passages, 0)
                };
                events.push(Event::InlineHtml(fragment.into()));
            }
            Event::InlineMath(text) | Event::DisplayMath(text) => {
                let original = &raw[range.clone()];
                has_math = true;
                let display = display_math && !original.starts_with(r"\(");
                let delimiter = if display_math { 2 } else { 1 };
                let bytes = range.start + delimiter..range.end - delimiter;
                if let Some((_, _, title)) = &mut heading {
                    title.push_str(&text);
                }
                let id = mark_passage(&text, bytes, &raw, &mut sources, &mut passages);
                let class = if display { "display" } else { "inline" };
                events.push(Event::InlineHtml(
                    format!(
                        "<span class='math {class}' data-botui-text='{id}'>{}</span>",
                        escape(&text)
                    )
                    .into(),
                ));
            }
            Event::Code(text) => {
                if let Some((_, _, title)) = &mut heading {
                    title.push_str(&text);
                }
                let span = inline_code(&text, range, &raw, &mut sources, &mut passages);
                events.push(Event::InlineHtml(format!("<code>{span}</code>").into()));
            }
            Event::Start(Tag::Image {
                dest_url, title, ..
            }) => {
                let index = doc.references.len();
                doc.references.push(Reference {
                    source: 0,
                    bytes: Some(range.clone()),
                    backlink: false,
                    label: if title.is_empty() {
                        dest_url.to_string()
                    } else {
                        title.to_string()
                    },
                    target: Target::Image(dest_url.to_string()),
                });
                let marker = images.len();
                images.push(Some(index));
                events.push(Event::InlineHtml(
                    format!(
                        "<img data-botui-image='{marker}' alt='{}' />",
                        escape(&dest_url)
                    )
                    .into(),
                ));
            }
            Event::End(TagEnd::Image) => (),
            Event::Start(Tag::Link { dest_url, .. }) => {
                links.push((range.start, dest_url.to_string()));
                events.push(Event::InlineHtml("<u>".into()));
            }
            Event::End(TagEnd::Link) => {
                if let Some((start, target)) = links.pop()
                    && super::resources::web(&target)
                {
                    doc.references.push(Reference {
                        source: 0,
                        bytes: Some(start..range.end),
                        backlink: false,
                        label: target.clone(),
                        target: Target::Web(target),
                    });
                }
                events.push(Event::InlineHtml("</u>".into()));
            }
            Event::TaskListMarker(done) => {
                events.push(Event::InlineHtml(if done { "☑ " } else { "☐ " }.into()))
            }
            other => events.push(other),
        }
    }
    let mut body = String::new();
    html::push_html(&mut body, events.into_iter());
    body = body
        .replace(
            "<blockquote>",
            "<blockquote data-botui-role='8' data-botui-surface='8'>",
        )
        .replace(
            "<pre>",
            "<pre data-botui-role='10' data-botui-surface='10'>",
        )
        .replace("<code>", "<code data-botui-role='10'>")
        .replace("<u>", "<u data-botui-role='7'>")
        .replace("<thead>", "<thead data-botui-role='9'>");
    body = body
        .replace("<th>", "<th data-botui-surface='9'>")
        .replace("<th style=", "<th data-botui-surface='9' style=");
    let style = concat!("<style>", include_str!("markdown.css"), "</style>");
    let sheets = Arc::new(Stylesheets::default());
    let mut html = format!("<!doctype html><html><head>{style}</head><body>{body}</body></html>");
    let mut replacements = Default::default();
    let mut formulas = Default::default();
    let mut formula_operands = std::collections::BTreeMap::new();
    if has_math {
        let mut dom = scraper::Html::parse_document(&html);
        super::tex::convert(&mut dom);
        super::tex::mark_operands(
            &mut dom,
            &mut sources,
            |_| Some(&raw),
            |span, operands| {
                formula_operands.insert(span.start.byte, operands);
            },
        );
        formulas = super::math_text::prepare(&mut dom, &mut sources, &mut replacements);
        html = format!("<!doctype html>\n{}", dom.root_element().html());
    }
    let mut rendered = Chapter::new(1, html, "markdown", sheets.clone(), sources);
    rendered.formulas = formulas;
    rendered.clipboard_replacements = replacements;
    rendered.images = images;
    rendered.preserve_structure = true;
    let mut source_spans = Vec::new();
    let source_body = code(
        &raw,
        0..raw.len(),
        &raw,
        &mut source_spans,
        &mut Vec::new(),
        "markdown",
    );
    let mut source = Chapter::new(
        1,
        format!(
            "<!doctype html><html><head>{style}</head><body><pre class='source'>{source_body}</pre></body></html>"
        ),
        "source",
        sheets,
        source_spans,
    );
    source.preserve_structure = true;
    source.images = rendered.images.clone();
    doc.title = doc
        .contents
        .first()
        .map_or_else(|| fallback.to_owned(), |e| e.title.clone());
    doc.blocks.push(Block {
        text: raw,
        heading: false,
    });
    doc.styled.insert(0, rendered.clone());
    doc.markdown = Some(Markdown {
        rendered,
        source,
        show_source: false,
        passages,
        formula_operands,
        paragraphs,
        paragraph_starts: Vec::new(),
        text: String::new(),
        mapping: Vec::new(),
    });
    doc.markdown
        .as_mut()
        .unwrap()
        .index(&doc.blocks[0].text, &separators);
    doc
}

#[cfg(test)]
mod tests {
    use super::*;
    use botui_core::{LayoutMode, Pager, TextRange};
    const SAMPLE: &str = "# Заголовок\n\nТекст **важное слово** и &amp; знак.\n\n> Цитата\n\n- первый\n- [x] готово\n\n| Имя | Число |\n| --- | --- |\n| тест | 42 |\n\n```rust\nlet answer = 42; // comment\n```\n\n![Схема](images/diagram.png)\n";
    #[test]
    fn escaped_unmatched_and_code_delimiters_keep_their_source_spelling() {
        let raw = r"Literal \\(one\\), `\(x\)` and $$z$$.

Malformed \( x_{ \).

Valid \(x^2\).

```latex
\[ source \]
```";
        let parsed = math_input(raw, Options::ENABLE_MATH);
        assert_eq!(parsed, raw.replace(r"\(x^2\)", "$$x^2$$"));
    }

    #[test]
    fn code_prices_and_malformed_delimiters_preserve_nearby_math_and_its_addresses() {
        let raw = r#"Cost $5, code `$x$`, formula $y^2$.

Cost $15, example `$q$`, then $20 and `$r$`,tax$.

Broken \(oops then a valid \(a^2\).

Broken \(x_{\) and valid \(b^2\).

| Cost and example | Formula |
| --- | --- |
| $10 and `$z$` | \(c^2\) |

> \[
> \frac{1}{2}
> \]"#;
        let doc = parse(raw.into(), "math");
        let pager = Pager::new(&doc, 80, 60, LayoutMode::Single);
        let lines = pager.lines(0);
        let visible = lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        for expected in [
            "Cost $5, code $x$, formula y².",
            "Cost $15, example $q$, then $20 and $r$,tax$.",
            "Broken (oops then a valid a².",
            "Broken (x_{) and valid b².",
            "$10 and $z$",
            "c²",
        ] {
            assert!(visible.contains(expected), "missing {expected}: {visible}");
        }
        assert_eq!(doc.styled[&0].formulas.len(), 1, "{visible}");
        for text in ["$5", "$x$", "a^2", "b^2", "$z$", "c^2"] {
            let range = pager.search_index(&doc).matches(text);
            assert_eq!(range.len(), 1, "{text}");
            assert_eq!(range[0].anchor.byte, raw.find(text).unwrap(), "{text}");
        }
        for code in ["$x$", "$z$", "$q$", "$r$"] {
            let at = raw.find(code).unwrap();
            let cells: Vec<_> = lines
                .iter()
                .flat_map(|line| line.text_cells(&doc))
                .filter(|cell| (at..at + code.len()).contains(&cell.source.start.byte))
                .collect();
            assert_eq!(cells.len(), code.len(), "{code}");
            assert_eq!(
                doc.clipboard_text(
                    cells
                        .first()
                        .unwrap()
                        .source
                        .union(cells.last().unwrap().source)
                ),
                code
            );
        }
    }

    #[test]
    fn price_ranges_preserve_markdown_and_original_link_and_formula_addresses() {
        let raw = r"Buy for $5; save 10% on [items](https://example.org/) priced US$9.

Between $5 **net**–$9 and $8 *base*–$10, use $2^3$ and \(x^2\).

Pay $5, see `cost` shown in USD$.

Then $20 `sample`–$25 or $30 with `$var` and $y^2$.";
        let doc = parse(raw.into(), "prices");
        let pager = Pager::new(&doc, 100, 60, LayoutMode::Single);
        let lines = pager.lines(0);
        let visible = lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        for expected in [
            "Buy for $5; save 10% on items priced US$9.",
            "Between $5 net–$9 and $8 base–$10, use 2³ and x².",
            "Pay $5, see cost shown in USD$.",
            "Then $20 sample–$25 or $30 with $var and y².",
        ] {
            assert!(visible.contains(expected), "missing {expected}: {visible}");
        }
        let link = "[items](https://example.org/)";
        let at = raw.find(link).unwrap();
        assert_eq!(doc.references.len(), 1);
        assert_eq!(doc.references[0].bytes, Some(at..at + link.len()));
        for word in [
            "items", "net", "$9", "$10", "cost", "sample", "$var", "2^3", "y^2",
        ] {
            let matches = pager.search_index(&doc).matches(word);
            assert_eq!(
                matches.first().map(|m| m.anchor.byte),
                raw.find(word),
                "{word}"
            );
        }
    }

    #[test]
    fn math_uses_ebook_layout_and_original_markdown_addresses() {
        let raw = r#"Пусть $E=mc^2$ и \( \alpha + \beta \).

$$
A=\begin{pmatrix} a & b \\ c & d \end{pmatrix}
$$

\[
\frac{up}{dn}
\]

| Formula | Source |
| --- | --- |
| $x_1$ | `$x^2$` |

Prices: $10, coffee $5. Range $10–$20.

```latex
$x^2$ \[ untouched \]
```
"#;
        let mut doc = parse(raw.into(), "math");
        assert_eq!(doc.styled[&0].formulas.len(), 2);
        let pager = Pager::new(&doc, 70, 150, LayoutMode::Single);
        let rows = pager.lines(0);
        let lines: Vec<_> = rows.iter().map(|row| row.text.trim()).collect();
        let visible = lines.join("\n");
        for wanted in [
            "mc²",
            "α",
            "β",
            "⎛",
            "⎠",
            "x₁",
            "Prices: $10, coffee $5. Range $10–$20.",
            r"$x^2$ \[ untouched \]",
        ] {
            assert!(visible.contains(wanted), "missing {wanted}: {visible}");
        }
        assert!(
            lines
                .windows(3)
                .any(|r| r[0] == "up" && r[1].contains('─') && r[2] == "dn"),
            "{visible}"
        );
        let start = raw.find("E=mc^2").unwrap();
        let formula = TextRange::new(
            Anchor {
                block: 0,
                byte: start,
            },
            Anchor {
                block: 0,
                byte: start + 6,
            },
        );
        assert!(
            rows.iter()
                .flat_map(|r| r.text_cells(&doc))
                .any(|c| { c.source.start == formula.start && c.source.end.byte == start + 1 })
        );
        assert_eq!(doc.clipboard_text(formula), "E=mc^2");
        let hits = pager.search_index(&doc).matches("E=mc^2");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].anchor, formula.start);
        doc.toggle_markdown();
        let pager = Pager::new(&doc, 80, 150, LayoutMode::Single);
        assert!(
            pager
                .lines(0)
                .iter()
                .any(|r| r.text.contains(r"$E=mc^2$ и \( \alpha"))
        );
    }

    #[test]
    fn fraction_operands_and_text_copy_share_exact_markdown_offsets() {
        let raw = "$$\n\\frac{71}{293}\n$$";
        let doc = parse(raw.into(), "fraction");
        let range = |s: &str| {
            let byte = raw.find(s).unwrap();
            TextRange::new(
                Anchor { block: 0, byte },
                Anchor {
                    block: 0,
                    byte: byte + s.len(),
                },
            )
        };
        let formula = doc.styled[&0].formulas.values().next().unwrap();
        let denominator = formula.tokens.last().unwrap();
        assert_eq!(denominator.len(), 3);
        assert_eq!(denominator[1].union(denominator[2]), range("93"));
        assert_eq!(doc.clipboard_text(range("93")), "93");
        assert_eq!(doc.clipboard_text(range("71")), "71");
        let all = range("71").union(range("293"));
        assert_eq!(doc.clipboard_text(all), r"\frac{71}{293}");
        assert!(formula.range.contains(range(r"\frac").start));
        let pager = Pager::new(&doc, 60, 15, LayoutMode::Single);
        let selected: Vec<_> = pager
            .lines(0)
            .iter()
            .flat_map(|line| line.text_cells(&doc))
            .filter(|cell| cell.source.intersects(range("93")))
            .map(|cell| cell.source)
            .collect();
        assert_eq!(selected, denominator[1..]);
        let root = parse(r"$$\sqrt[3]{7}$$".into(), "root");
        let glyphs: Vec<_> = root.styled[&0]
            .formulas
            .values()
            .next()
            .unwrap()
            .tokens
            .iter()
            .map(|token| root.clipboard_text(token[0]))
            .collect();
        assert_eq!(glyphs, ["7", "3"]);
    }

    #[test]
    fn markdown_hierarchy_panels_and_examples_survive_reflow_and_source_toggle() {
        let raw = "# Level one\n\n## Level two\n\n### Level three\n\n#### Level four\n\n##### Level five\n\n###### Level six\n\n> Quoted **words**\n\n| Name | Value |\n| --- | --- |\n| Answer | 42 |\n\n```markdown\n# Sample heading\n\n**Strong** and `inline`\n```\n\nAfter the panel.\n";
        let mut doc = parse(raw.into(), "sample");
        for width in [32, 80] {
            let pager = Pager::new(&doc, width, 500, LayoutMode::Single);
            let rows = pager.lines(0);
            for (level, word) in ["one", "two", "three", "four", "five", "six"]
                .iter()
                .enumerate()
            {
                let row = rows
                    .iter()
                    .find(|r| r.text.contains(&format!("Level {word}")))
                    .unwrap();
                assert!(
                    row.text
                        .trim_start()
                        .starts_with(['①', '②', '③', '④', '⑤', '⑥'])
                );
                assert!(
                    row.spans
                        .iter()
                        .any(|s| s.source.is_some() && s.face.role == (level + 1) as u8)
                );
                assert_eq!(row.surfaces.len(), 1);
                assert!(
                    matches!(row.surfaces[0], botui_core::Surface::Background { width: w, .. } if w == width)
                );
            }
            for label in ["Quoted", "Name", "# Sample heading", "**Strong**"] {
                let row = rows.iter().find(|r| r.text.contains(label)).unwrap();
                assert!(
                    !row.surfaces.is_empty(),
                    "missing panel for {label}: {row:?}"
                );
            }
            let sample = rows
                .iter()
                .find(|r| r.text.contains("# Sample heading"))
                .unwrap();
            assert!(sample.spans.iter().any(|s| s.face.syntax == 1));
            let after = rows
                .iter()
                .find(|r| r.text.contains("After the panel."))
                .unwrap();
            assert!(after.surfaces.is_empty());
            assert!(after.spans.iter().all(|s| s.face.role == 0));
            let at = raw.find("Strong").unwrap();
            let range = TextRange::new(
                Anchor { block: 0, byte: at },
                Anchor {
                    block: 0,
                    byte: at + 6,
                },
            );
            assert_eq!(doc.text_range(range), "Strong");
            assert!(
                rows.iter()
                    .flat_map(|r| r.text_cells(&doc))
                    .any(|c| c.source.intersects(range))
            );
        }
        doc.toggle_markdown();
        let pager = Pager::new(&doc, 80, 500, LayoutMode::Single);
        let rows = pager.lines(0);
        assert!(rows.iter().any(|r| r.text.contains("###### Level six")));
        assert!(
            rows.iter()
                .any(|r| r.spans.iter().any(|s| s.face.syntax == 1))
        );
        assert!(rows.iter().all(|r| r.surfaces.is_empty()));
    }

    #[test]
    fn lists_rules_and_alerts_have_visible_structure_and_exact_text_addresses() {
        let raw = "3. First\n4. Second\n   - Nested bullet\n\n- [x] Done\n- [ ] Pending\n\n---\n\n> [!WARNING]\n> Keep **this text**.\n\nAfter.\n";
        let doc = parse(raw.into(), "blocks");
        for width in [24, 80] {
            let pager = Pager::new(&doc, width, 500, LayoutMode::Single);
            let rows = pager.lines(0);
            let text = rows
                .iter()
                .map(|r| r.text.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            for expected in [
                "3. First",
                "4. Second",
                "• Nested bullet",
                "☑ Done",
                "☐ Pending",
                "Warning",
                "Keep this text.",
            ] {
                assert!(text.contains(expected), "missing {expected}: {text}");
            }
            assert!(!text.contains("[!WARNING]"));
            assert!(!text.contains("• ☑"));
            assert!(rows.iter().any(|r| r.text.chars().filter(|&c| c == '─').count() >= usize::from(width) - 2));
            let warning = rows
                .iter()
                .find(|r| r.text.contains("Keep this text."))
                .unwrap();
            assert!(
                warning
                    .surfaces
                    .iter()
                    .any(|s| matches!(s, botui_core::Surface::Background { role: 15, .. }))
            );
            let byte = raw.find("this text").unwrap();
            let range = TextRange::new(
                Anchor { block: 0, byte },
                Anchor {
                    block: 0,
                    byte: byte + 9,
                },
            );
            let cells: Vec<_> = warning
                .text_cells(&doc)
                .into_iter()
                .filter(|c| c.source.intersects(range))
                .collect();
            assert_eq!(cells.first().unwrap().source.start, range.start);
            assert_eq!(cells.last().unwrap().source.end, range.end);
            assert_eq!(doc.text_range(range), "this text");
        }
    }

    #[test]
    fn normalized_inline_code_keeps_character_addresses() {
        let raw = "Before ` a\nb ` after";
        let doc = parse(raw.into(), "code");
        let b = Anchor {
            block: 0,
            byte: raw.find("b ").unwrap(),
        };
        assert_eq!(doc.text_range(doc.character_at(b).unwrap()), "b");
        let pager = Pager::new(&doc, 80, 30, LayoutMode::Single);
        assert!(
            pager
                .lines(0)
                .iter()
                .any(|l| l.text.contains("Before a b after"))
        );
    }
    #[test]
    fn formatted_search_words_and_copy_share_soft_breaks_and_cell_boundaries() {
        let text = "The book **is**\nabout Mars.  \nEnd.\n\n| City | Country |\n|---|---|\n| Paris | France |\n| Москва | Россия |";
        let mut doc = parse(text.into(), "test");
        let all = TextRange::new(
            Anchor::default(),
            Anchor {
                block: 0,
                byte: text.len(),
            },
        );
        let pager = Pager::new(&doc, 80, 25, LayoutMode::Single);
        let index = pager.search_index(&doc);
        assert_eq!(
            doc.clipboard_text(all),
            "The book is about Mars.\nEnd.\nCity Country\nParis France\nМосква Россия"
        );
        assert!(index.matches("ParisFrance").is_empty());
        assert!(index.matches("Mars. End.").is_empty());
        for phrase in ["is about", "City Country", "Paris France", "Москва Россия"] {
            let hits = index.matches(phrase);
            assert_eq!(hits.len(), 1, "{phrase}");
            let word = phrase.split_whitespace().next().unwrap();
            assert_eq!(hits[0].anchor.byte, text.find(word).unwrap());
            assert_eq!(doc.text_range(doc.word_at(hits[0].anchor).unwrap()), word);
            let highlighted = pager
                .lines(0)
                .iter()
                .filter_map(|line| index.visible_range(&hits[0], line).map(|r| &line.text[r]))
                .collect::<String>();
            for token in phrase.split_whitespace() {
                assert!(highlighted.contains(token), "{phrase} in {highlighted:?}");
            }
        }
        doc.toggle_markdown();
        assert_eq!(doc.clipboard_text(all), text);
        let source = Pager::new(&doc, 80, 25, LayoutMode::Single).search_index(&doc);
        assert!(source.matches("Paris France").is_empty());
    }

    #[test]
    fn paragraph_stops_follow_the_active_view_and_skip_empty_cells() {
        let text = "# Title\n\n- **Москва**\n  - вложенный\n\n| A | B |\n|---|---|\n|   | Done |\n";
        let mut doc = parse(text.into(), "test");
        for source in [false, true, false] {
            if source != doc.markdown.as_ref().unwrap().show_source {
                doc.toggle_markdown();
            }
            let starts = &doc.markdown.as_ref().unwrap().paragraph_starts;
            assert!(starts.windows(2).all(|s| s[0] < s[1]));
            if source {
                assert_eq!(starts[0], 0);
                assert_eq!(starts[1], text.find("- **").unwrap());
            } else {
                let expected = ["Title", "Москва", "вложенный", "A", "B", "Done"]
                    .map(|s| text.find(s).unwrap());
                assert_eq!(starts, &expected);
            }
        }
    }

    #[test]
    fn large_markdown_walk_uses_the_precomputed_paragraph_stops() {
        let line = "Пример **text**.\n\n";
        let doc = parse(line.repeat(4096), "test");
        let mut at = Anchor::default();
        for i in 1..4096 {
            at = doc.move_paragraph(at, true);
            assert_eq!(at.byte, i * line.len());
        }
        for i in (0..4095).rev() {
            at = doc.move_paragraph(
                Anchor {
                    byte: at.byte + 2,
                    ..at
                },
                false,
            );
            assert_eq!(at.byte, i * line.len());
        }
    }

    #[test]
    fn visible_words_paragraphs_and_entities_skip_markdown_delimiters() {
        let text = "Alpha **bravo** charlie. Привет мир.\n\nNext paragraph with &amp; and `code`.";
        let doc = parse(text.into(), "test");
        let alpha = Anchor::default();
        let bravo = doc.move_text(alpha, true, true);
        assert_eq!(doc.text_range(doc.word_at(bravo).unwrap()), "bravo");
        assert_eq!(
            doc.move_text(Anchor { block: 0, byte: 5 }, true, false),
            bravo
        );
        assert_eq!(
            doc.text_range(doc.paragraph_at(bravo).unwrap()),
            "Alpha bravo charlie. Привет мир."
        );
        assert_eq!(
            doc.move_paragraph(bravo, true).byte,
            text.find("Next").unwrap()
        );
        let amp = Anchor {
            block: 0,
            byte: text.find("&amp;").unwrap(),
        };
        let range = doc.character_at(amp).unwrap();
        assert_eq!(doc.text_range(range), "&");
        assert_eq!(range.end.byte - range.start.byte, 5);
    }
    #[test]
    fn formatted_and_source_keep_identical_utf8_anchors() {
        let mut doc = parse(SAMPLE.into(), "fallback");
        assert_eq!(doc.title, "Заголовок");
        let start = SAMPLE.find("важное слово").unwrap();
        let range = TextRange::new(
            Anchor {
                block: 0,
                byte: start,
            },
            Anchor {
                block: 0,
                byte: start + "важное слово".len(),
            },
        );
        for source in [false, true, false] {
            if doc.markdown.as_ref().unwrap().show_source != source {
                doc.toggle_markdown();
            }
            for width in [32, 80] {
                let pager = Pager::new(&doc, width, 500, LayoutMode::Single);
                let rows = pager.lines(0);
                assert!(
                    rows.iter().any(|l| l.text.contains("важное")),
                    "rows: {rows:?}"
                );
                let cells: Vec<_> = rows
                    .iter()
                    .flat_map(|l| l.text_cells(&doc))
                    .filter(|c| c.source.intersects(range))
                    .collect();
                assert!(!cells.is_empty());
                assert_eq!(cells.first().unwrap().source.start, range.start);
                assert_eq!(cells.last().unwrap().source.end, range.end);
                if !source {
                    assert!(
                        rows.iter()
                            .any(|l| l.spans.iter().any(|s| s.face.syntax == 1)),
                        "no syntax: {rows:?}"
                    );
                    assert!(
                        rows.iter().any(|l| !l.figures.is_empty()),
                        "no image: {rows:?}"
                    );
                    assert!(rows.iter().any(|l| l.text.contains("42")));
                    let hits = pager.search_index(&doc).find("Текст важное слово и & знак");
                    assert_eq!(hits.len(), 1);
                    assert_eq!(hits[0].0.byte, SAMPLE.find("Текст").unwrap());
                }
            }
            assert_eq!(doc.text_range(range), "важное слово");
        }
        let full = doc.text_range(TextRange::new(
            Anchor::default(),
            Anchor {
                block: 0,
                byte: SAMPLE.len(),
            },
        ));
        assert!(full.contains("Текст важное слово и & знак."), "{full}");
        assert!(!full.contains("**"));
    }
}
