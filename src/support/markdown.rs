use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use comrak::nodes::NodeValue;
use comrak::{Arena, Options, markdown_to_html, parse_document};

/// NOTES-B07: a note's Markdown as HTML that is safe to put in a page. Blocks follow the direction of
/// their own text and carry their place in the source, so a click on one can open the editor there.
pub fn render(markdown: &str) -> String {
    let mut options = options();
    // Places counted in letters, not bytes: the page turns them into a caret position.
    options.parse.sourcepos_chars = true;
    options.render.sourcepos = true;

    SAFE.clean(&markdown_to_html(markdown, &options)).to_string()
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
        .add_tags(["input"])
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

    for block in BLOCKS {
        safe.set_tag_attribute_value(block, "dir", "auto");
    }

    safe
});
