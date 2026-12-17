use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use comrak::nodes::{Ast, AstNode, Node, NodeValue};
use comrak::{Arena, Options, format_html, parse_document};

/// NOTES-B23: a note's content as it is kept: without the blank lines and spaces around it, except
/// the gap after a list marker that ends it. "- " and "- [ ] " are an item still to be written, and
/// without the gap the editor no longer sees them as one. `None` when nothing is left.
pub fn settle(content: &str) -> Option<String> {
    let end = content.trim_end();
    let gap = content[end.len()..].starts_with([' ', '\t']) && ends_in_marker(end);
    let kept = content[..end.len() + usize::from(gap)].trim_start();

    (!kept.is_empty()).then(|| kept.to_owned())
}

/// Whether the last line is a list marker and nothing more: `-`, `*`, `+`, `1.` or `1)`, perhaps
/// followed by a checkbox.
fn ends_in_marker(text: &str) -> bool {
    let line = text
        .rsplit('\n')
        .next()
        .unwrap_or_default()
        .trim_start_matches([' ', '\t']);
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let rest = match digits {
        0 => line.strip_prefix(['-', '*', '+']),
        _ => line[digits..].strip_prefix(['.', ')']),
    };

    match rest {
        Some("") => true,
        Some(rest) => {
            rest.starts_with([' ', '\t']) && matches!(rest.trim_start_matches([' ', '\t']), "[ ]" | "[x]" | "[X]")
        }
        None => false,
    }
}

/// NOTES-B07: a note's Markdown as HTML that is safe to put in a page. Blocks follow the direction of
/// their own text and carry their place in the source, so a click on one can open the editor there.
pub fn render(markdown: &str, mentioned: &[&str]) -> String {
    let mut options = options();
    // Places counted in letters, not bytes: the page turns them into a caret position.
    options.parse.sourcepos_chars = true;
    options.render.sourcepos = true;

    let arena = Arena::new();
    let root = parse_document(&arena, markdown, &options);
    let texts: Vec<_> = root
        .descendants()
        .filter(|node| matches!(node.data().value, NodeValue::Text(_)))
        .collect();

    for text in texts {
        mark_mentions(&arena, text, mentioned);
    }

    let mut html = String::new();
    // Writing into a string cannot fail.
    let _ = format_html(root, &options, &mut html);

    SAFE.clean(&html).to_string()
}

/// NOTES-B08: the longest of these names that `rest`, the text after an `@`, opens with as a whole name.
pub fn named<'a>(rest: &str, names: &[&'a str]) -> Option<&'a str> {
    names
        .iter()
        .copied()
        .filter(|name| {
            !name.is_empty()
                && rest
                    .strip_prefix(name)
                    .is_some_and(|after| !after.starts_with(char::is_alphanumeric))
        })
        .max_by_key(|name| name.len())
}

/// NOTES-B08: a mention reads as a pill. Only the page is told so, as `<mark>`: the note's own text,
/// and so its search index and its downloads, keep the plain `@Name`.
fn mark_mentions<'a>(arena: &'a Arena<'a>, node: Node<'a>, names: &[&str]) {
    let NodeValue::Text(text) = node.data().value.clone() else {
        return;
    };
    let piece = |value: &str| -> Node<'a> { arena.alloc(AstNode::from(NodeValue::Text(value.to_owned().into()))) };
    let place = node.data().sourcepos.start;
    let mut from = 0;
    let mut cursor_byte = 0;
    let mut cursor_col = place.column;

    for (at, _) in text.match_indices('@') {
        let Some(name) = (at >= from).then(|| named(&text[at + 1..], names)).flatten() else {
            continue;
        };
        let end = at + 1 + name.len();
        // Advance the char-column cursor incrementally so many mentions stay O(N) instead of O(N^2).
        cursor_col += text[cursor_byte..at].chars().count();
        cursor_byte = at;
        let column = cursor_col;
        let last = column + text[at..end].chars().count() - 1;
        let mark = arena.alloc(AstNode::from(Ast::new_with_sourcepos(
            NodeValue::Highlight,
            (place.line, column, place.line, last).into(),
        )));

        if at > from {
            node.insert_before(piece(&text[from..at]));
        }
        mark.append(piece(&text[at..end]));
        node.insert_before(mark);
        from = end;
    }

    if from > 0 {
        node.data_mut().value = NodeValue::Text(text[from..].to_owned().into());
    }
}

/// NOTES-B25: the Markdown with its `index`th checklist box flipped, counted as the page counts them.
/// `None` when there is no such box.
pub fn toggle_task(markdown: &str, index: usize) -> Option<String> {
    let arena = Arena::new();
    let mark = parse_document(&arena, markdown, &options())
        .descendants()
        .filter_map(|node| match &node.data().value {
            NodeValue::TaskItem(item) => Some(item.symbol_sourcepos.start),
            _ => None,
        })
        .nth(index)?;

    let line_start: usize = markdown.split_inclusive('\n').take(mark.line - 1).map(str::len).sum();
    let at = line_start + mark.column - 1;
    // Only a box's own mark is ever rewritten: anything else there means the place was misread...
    let flipped = match markdown.as_bytes().get(at)? {
        b' ' => "x",
        b'x' | b'X' => " ",
        _ => return None,
    };

    let mut toggled = markdown.to_owned();
    toggled.replace_range(at..=at, flipped);

    Some(toggled)
}

/// NOTES-B04: the words of a note without their Markdown, a line a block, for the search index.
pub fn plain_text(markdown: &str) -> String {
    let arena = Arena::new();
    let mut text = String::new();

    for node in parse_document(&arena, markdown, &options()).descendants() {
        let value = &node.data().value;

        if value.block() && !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }

        match value {
            NodeValue::Text(words) => text.push_str(words),
            NodeValue::Code(code) => text.push_str(&code.literal),
            NodeValue::CodeBlock(block) => text.push_str(&block.literal),
            NodeValue::SoftBreak | NodeValue::LineBreak => text.push(' '),
            _ => {}
        }
    }

    text
}

/// NOTES-B08: the words a reader reads, a line a block, without code: where a mention can be.
pub fn prose(markdown: &str) -> String {
    let arena = Arena::new();
    let mut text = String::new();

    for node in parse_document(&arena, markdown, &options()).descendants() {
        let value = &node.data().value;

        if (value.block() || matches!(value, NodeValue::SoftBreak | NodeValue::LineBreak)) && !text.ends_with('\n') {
            text.push('\n');
        }
        if let NodeValue::Text(words) = value {
            text.push_str(words);
        }
    }

    text
}

pub(super) fn options() -> Options<'static> {
    let mut options = Options::default();
    options.extension.table = true;
    options.extension.tasklist = true;
    options.extension.strikethrough = true;
    options.extension.autolink = true;
    options.render.hardbreaks = true;

    options
}

// Not `li`: an item sits on the list's side, marker and box included, whatever language it is in.
const BLOCKS: [&str; 10] = ["p", "h1", "h2", "h3", "h4", "h5", "h6", "blockquote", "th", "td"];

// The one allow-list between a note's text and the page: no images, no raw HTML, no styling hooks,
// and links that only leave over http, https or mail.
static SAFE: LazyLock<ammonia::Builder<'static>> = LazyLock::new(|| {
    let mut safe = ammonia::Builder::new();

    safe.rm_tags(["img"])
        .add_tags(["input", "mark"])
        .tag_attributes(HashMap::from([
            ("a", HashSet::from(["href"])),
            ("input", HashSet::from(["checked", "disabled"])),
            ("th", HashSet::from(["align"])),
            ("td", HashSet::from(["align"])),
        ]))
        .generic_attributes(HashSet::from(["data-sourcepos"]))
        .url_schemes(HashSet::from(["http", "https", "mailto"]))
        .url_relative(ammonia::UrlRelative::Deny)
        .link_rel(Some("noopener noreferrer"))
        .set_tag_attribute_value("a", "target", "_blank")
        .set_tag_attribute_value("input", "type", "checkbox");

    // A pill keeps its name's direction to itself, so a Latin name does not turn an Arabic line around.
    safe.set_tag_attribute_value("mark", "dir", "auto");

    for block in BLOCKS {
        safe.set_tag_attribute_value(block, "dir", "auto");
    }

    safe
});
