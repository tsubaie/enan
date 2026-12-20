//! NOTES-B29: a note as a file to keep or send: a PDF set by Typst, or a Word document. Both are
//! written from the same Markdown tree the page is, and run right-to-left when the note does.

use std::fmt::Write as _;
use std::io::Cursor;
use std::sync::LazyLock;

use comrak::nodes::{AstNode, ListType, NodeValue};
use comrak::{Arena, parse_document};
use docx_rs::{
    AbstractNumbering, BorderType, BreakType, Docx, Hyperlink, HyperlinkType, IndentLevel, Level, LevelJc, LevelText,
    NumberFormat, Numbering, NumberingId, Paragraph, ParagraphBorder, ParagraphBorderPosition, ParagraphBorders, Run,
    RunFonts, SpecialIndentType, Start, Style, StyleType, Table, TableCell, TableRow,
};
use typst::foundations::{Dict, IntoValue};
use typst_as_lib::{TypstEngine, TypstTemplateMainFile};
use typst_layout::PagedDocument;

use super::markdown::options;
use crate::config::filesystems::FONTS_DISK;

/// The kinds of file a note is offered as, named as their routes name them.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Pdf,
    Docx,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Docx => "docx",
        }
    }
}

/// What a note's file is made from.
pub struct Document<'a> {
    pub title: &'a str,
    /// A line under the title, such as the note's date.
    pub subtitle: &'a str,
    pub markdown: &'a str,
}

impl Document<'_> {
    pub fn render(&self, format: Format) -> laravel::Result<Vec<u8>> {
        match format {
            Format::Pdf => pdf(self),
            Format::Docx => docx(self),
        }
    }

    /// The side the whole file is set from, as the title's first letter says, or the text's.
    fn is_rtl(&self) -> bool {
        let strong = |text: &str| text.chars().find(|letter| letter.is_alphabetic()).map(is_rtl_letter);

        strong(self.title).or_else(|| strong(self.markdown)).unwrap_or(false)
    }
}

fn is_rtl_letter(letter: char) -> bool {
    matches!(letter, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
}

/// Only these leave the file as links, as on the page.
fn is_safe_link(url: &str) -> bool {
    ["http://", "https://", "mailto:"]
        .iter()
        .any(|scheme| url.starts_with(scheme))
}

fn is_task_list<'a>(list: &'a AstNode<'a>) -> bool {
    list.children()
        .any(|item| matches!(item.data().value, NodeValue::TaskItem(_)))
}

// ---------------------------------------------------------------------------------------- PDF

static BUNDLED_FONTS: [&[u8]; 2] = [
    include_bytes!("../../resources/fonts/IBMPlexSansArabic-Regular.ttf"),
    include_bytes!("../../resources/fonts/IBMPlexSansArabic-Bold.ttf"),
];

fn pdf_fonts() -> Vec<Vec<u8>> {
    let mut fonts: Vec<Vec<u8>> = BUNDLED_FONTS.iter().map(|bytes| bytes.to_vec()).collect();
    let dir = laravel::storage::disk(FONTS_DISK)
        .ok()
        .and_then(|disk| disk.path("").ok().flatten());

    // Load optional runtime .ttf/.otf fonts (such as Sakkal Majalla) from FONTS_DIR when present.
    if let Some(dir) = dir {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let is_font = path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ttf") || ext.eq_ignore_ascii_case("otf"));
            if is_font && let Ok(bytes) = std::fs::read(&path) {
                fonts.push(bytes);
            }
        }
    }

    fonts
}

static PAGE: LazyLock<TypstEngine<TypstTemplateMainFile>> = LazyLock::new(|| {
    TypstEngine::builder()
        .main_file(include_str!("export.typ"))
        .fonts(pdf_fonts())
        .build()
});

fn pdf(document: &Document) -> laravel::Result<Vec<u8>> {
    let arena = Arena::new();
    let mut body = String::new();
    typst_blocks(parse_document(&arena, document.markdown, &options()), &mut body);

    let mut inputs = Dict::new();
    inputs.insert("rtl".into(), document.is_rtl().into_value());
    inputs.insert("title".into(), document.title.into_value());
    inputs.insert("subtitle".into(), document.subtitle.into_value());
    inputs.insert("body".into(), body.into_value());

    let page: PagedDocument = PAGE
        .compile_with_input(inputs)
        .output
        .map_err(|error| laravel::Error::msg(format!("the note could not be set as a page: {error}")))?;

    typst_pdf::pdf(&page, &Default::default())
        .map_err(|errors| laravel::Error::msg(format!("the note's PDF could not be written: {errors:?}")))
}

fn typst_blocks<'a>(parent: &'a AstNode<'a>, out: &mut String) {
    for node in parent.children() {
        match &node.data().value {
            NodeValue::Paragraph => {
                typst_inlines(node, out);
                out.push_str("\n\n");
            }
            NodeValue::Heading(heading) => {
                let _ = write!(out, "#heading(level: {})[", heading.level);
                typst_inlines(node, out);
                out.push_str("]\n\n");
            }
            NodeValue::List(list) => {
                let tasks = is_task_list(node);

                match list.list_type {
                    _ if tasks => out.push_str("#list(marker: none"),
                    ListType::Ordered => {
                        let _ = write!(out, "#enum(start: {}", list.start);
                    }
                    ListType::Bullet => out.push_str("#list(tight: true"),
                }

                for item in node.children() {
                    out.push_str(", [");
                    if let NodeValue::TaskItem(task) = &item.data().value {
                        let _ = write!(out, "#todo({})#h(0.35em)", task.symbol.is_some());
                    }
                    typst_blocks(item, out);
                    out.push(']');
                }

                out.push_str(")\n\n");
            }
            NodeValue::BlockQuote => {
                out.push_str("#quote(block: true)[");
                typst_blocks(node, out);
                out.push_str("]\n\n");
            }
            NodeValue::CodeBlock(code) => {
                let _ = write!(out, "#raw(block: true, {})\n\n", typst_string(code.literal.trim_end()));
            }
            NodeValue::HtmlBlock(html) => {
                typst_text(html.literal.trim_end(), out);
                out.push_str("\n\n");
            }
            NodeValue::ThematicBreak(_) => out.push_str("#divider\n\n"),
            NodeValue::Table(table) => {
                let _ = write!(out, "#table(columns: {}", table.num_columns);

                for row in node.children() {
                    let header = matches!(&row.data().value, NodeValue::TableRow(row) if row.header);

                    for cell in row.children() {
                        out.push_str(if header { ", [#strong[" } else { ", [" });
                        typst_inlines(cell, out);
                        out.push_str(if header { "]]" } else { "]" });
                    }
                }

                out.push_str(")\n\n");
            }
            _ => typst_blocks(node, out),
        }
    }
}

fn typst_inlines<'a>(parent: &'a AstNode<'a>, out: &mut String) {
    for node in parent.children() {
        let wrap = |open: &str, out: &mut String| {
            out.push_str(open);
            typst_inlines(node, out);
            out.push(']');
        };

        match &node.data().value {
            NodeValue::Text(text) => typst_text(text, out),
            NodeValue::HtmlInline(html) => typst_text(html, out),
            NodeValue::SoftBreak | NodeValue::LineBreak => out.push_str("\\\n"),
            NodeValue::Code(code) => {
                let _ = write!(out, "#raw({})", typst_string(&code.literal));
            }
            NodeValue::Strong(_) => wrap("#strong[", out),
            NodeValue::Emph(_) => wrap("#emph[", out),
            NodeValue::Strikethrough(_) => wrap("#strike[", out),
            NodeValue::Link(link) if is_safe_link(&link.url) => {
                wrap(&format!("#link({})[", typst_string(&link.url)), out);
            }
            _ => typst_inlines(node, out),
        }
    }
}

// A note's words can never be read as Typst: every mark that could start markup or code is escaped.
fn typst_text(text: &str, out: &mut String) {
    for letter in text.chars().filter(|letter| !letter.is_control()) {
        if letter.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(letter);
    }
}

// Rust's escapes inside a quoted string are Typst's too.
fn typst_string(text: &str) -> String {
    format!(
        "{:?}",
        text.replace(|letter: char| letter.is_control() && letter != '\n', "")
    )
}

// --------------------------------------------------------------------------------------- Word

const BULLETS: usize = 1;
const NUMBERS: usize = 2;
const INDENT: i32 = 720;
// Default Word font with full Arabic support; falls back gracefully where not installed.
const WORD_FONT: &str = "Sakkal Majalla";
const WORD_CODE_FONT: &str = "Courier New";

fn docx(document: &Document) -> laravel::Result<Vec<u8>> {
    let rtl = document.is_rtl();
    let arena = Arena::new();
    let mut word = Word {
        file: Docx::new(),
        rtl,
        numbered: Vec::new(),
        mark: None,
    };

    word.put(
        word.paragraph()
            .style("Title")
            .add_run(Run::new().add_text(xml_text(document.title))),
    );
    word.put(
        word.paragraph()
            .add_run(Run::new().add_text(xml_text(document.subtitle)).color("666666")),
    );
    word.blocks(parse_document(&arena, document.markdown, &options()), 0, false);

    let fonts = RunFonts::new().ascii(WORD_FONT).hi_ansi(WORD_FONT).cs(WORD_FONT);
    let mut file = word
        .file
        .default_fonts(fonts)
        .default_size(22)
        .add_style(Style::new("Title", StyleType::Paragraph).name("Title").size(44).bold())
        .add_abstract_numbering(levels(BULLETS, |_| ("bullet", "•".to_owned())))
        .add_abstract_numbering(levels(NUMBERS, |level| ("decimal", format!("%{}.", level + 1))))
        .add_numbering(Numbering::new(BULLETS, BULLETS));

    for (level, size) in [(1, 36), (2, 30), (3, 26), (4, 24), (5, 22), (6, 22)] {
        let style = Style::new(format!("Heading{level}"), StyleType::Paragraph).name(format!("heading {level}"));
        file = file.add_style(style.size(size).bold());
    }

    // Each numbered list counts from its own start.
    for id in word.numbered {
        file = file.add_numbering(Numbering::new(id, NUMBERS));
    }

    let mut parts = file.build();
    if rtl {
        // The library has no word for a table whose columns run from the right...
        parts.document = String::from_utf8_lossy(&parts.document)
            .replace("<w:tblPr>", "<w:tblPr><w:bidiVisual />")
            .into_bytes();
    }

    let mut bytes = Cursor::new(Vec::new());
    parts
        .pack(&mut bytes)
        .map_err(|error| laravel::Error::msg(format!("the note's Word file could not be written: {error}")))?;

    Ok(bytes.into_inner())
}

fn levels(id: usize, mark: impl Fn(usize) -> (&'static str, String)) -> AbstractNumbering {
    (0..9).fold(AbstractNumbering::new(id), |numbering, level| {
        let (format, text) = mark(level);
        let indent = INDENT * (level as i32 + 1);

        numbering.add_level(
            Level::new(
                level,
                Start::new(1),
                NumberFormat::new(format),
                LevelText::new(text),
                LevelJc::new("left"),
            )
            .indent(Some(indent), Some(SpecialIndentType::Hanging(360)), None, None),
        )
    })
}

enum Mark {
    Listed(usize, usize),
    Task(bool),
}

#[derive(Clone, Default)]
struct Face {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link: Option<String>,
}

struct Word {
    file: Docx,
    rtl: bool,
    numbered: Vec<usize>,
    /// What the next paragraph opens with: a list item's first one carries the item's mark.
    mark: Option<Mark>,
}

impl Word {
    fn put(&mut self, paragraph: Paragraph) {
        self.file = std::mem::take(&mut self.file).add_paragraph(paragraph);
    }

    fn put_table(&mut self, table: Table) {
        self.file = std::mem::take(&mut self.file).add_table(table);
    }

    fn paragraph(&self) -> Paragraph {
        let mut paragraph = Paragraph::new();
        paragraph.property = paragraph.property.bidi(self.rtl);

        paragraph
    }

    fn blocks<'a>(&mut self, parent: &'a AstNode<'a>, depth: usize, quoted: bool) {
        for node in parent.children() {
            match &node.data().value {
                NodeValue::Paragraph => {
                    let paragraph = self.opened(depth, quoted);
                    let face = Face {
                        italic: quoted,
                        ..Face::default()
                    };

                    self.put(inlines(node, &face, paragraph));
                }
                NodeValue::Heading(heading) => {
                    let paragraph = self.paragraph().style(&format!("Heading{}", heading.level));

                    self.put(inlines(node, &Face::default(), paragraph));
                }
                NodeValue::List(list) => {
                    let numbering = match list.list_type {
                        ListType::Bullet => BULLETS,
                        ListType::Ordered => {
                            let id = NUMBERS + 1 + self.numbered.len();
                            self.numbered.push(id);
                            id
                        }
                    };

                    for item in node.children() {
                        self.mark = Some(match &item.data().value {
                            NodeValue::TaskItem(task) => Mark::Task(task.symbol.is_some()),
                            _ => Mark::Listed(numbering, depth),
                        });
                        self.blocks(item, depth + 1, quoted);
                    }
                    self.mark = None;
                }
                NodeValue::BlockQuote => self.blocks(node, depth, true),
                NodeValue::CodeBlock(code) => self.code(code.literal.trim_end(), depth),
                NodeValue::HtmlBlock(html) => self.code(html.literal.trim_end(), depth),
                NodeValue::ThematicBreak(_) => {
                    let mut rule = self.paragraph();
                    // `ParagraphProperty::set_border` initializes `ParagraphBorders::default()`, which turns on all
                    // four sides (drawing a box). Start from `with_empty()` so only the bottom line is drawn.
                    rule.property = rule.property.set_borders(
                        ParagraphBorders::with_empty().set(
                            ParagraphBorder::new(ParagraphBorderPosition::Bottom)
                                .val(BorderType::Single)
                                .size(6)
                                .color("999999"),
                        ),
                    );

                    self.put(rule);
                }
                NodeValue::Table(_) => {
                    let rows = node.children().map(|row| {
                        let header = matches!(&row.data().value, NodeValue::TableRow(row) if row.header);
                        let face = Face {
                            bold: header,
                            ..Face::default()
                        };

                        TableRow::new(
                            row.children()
                                .map(|cell| TableCell::new().add_paragraph(inlines(cell, &face, self.paragraph())))
                                .collect(),
                        )
                    });

                    self.put_table(Table::new(rows.collect()));
                }
                _ => self.blocks(node, depth, quoted),
            }
        }
    }

    /// A paragraph of running text at its place: under a list's mark, inside a quote, or neither.
    fn opened(&mut self, depth: usize, quoted: bool) -> Paragraph {
        let indent = INDENT * (depth as i32 + i32::from(quoted));
        let paragraph = self.paragraph();

        match self.mark.take() {
            Some(Mark::Listed(numbering, level)) => {
                // `levels()` defines OOXML numbering levels 0..=8.
                paragraph.numbering(NumberingId::new(numbering), IndentLevel::new(level.min(8)))
            }
            Some(Mark::Task(done)) => paragraph
                .indent(Some(indent), Some(SpecialIndentType::Hanging(360)), None, None)
                .add_run(Run::new().add_text(if done { "☒ " } else { "☐ " })),
            None if indent > 0 => paragraph.indent(Some(indent), None, None, None),
            None => paragraph,
        }
    }

    // Code keeps its lines and reads from the left whatever the note's language.
    fn code(&mut self, text: &str, depth: usize) {
        self.mark = None;

        let fonts = RunFonts::new()
            .ascii(WORD_CODE_FONT)
            .hi_ansi(WORD_CODE_FONT)
            .cs(WORD_CODE_FONT);
        let mut run = Run::new().fonts(fonts).size(20);

        for (index, line) in text.lines().enumerate() {
            if index > 0 {
                run = run.add_break(BreakType::TextWrapping);
            }
            run = run.add_text(xml_text(line));
        }

        let paragraph = Paragraph::new().add_run(run);

        self.put(match depth {
            0 => paragraph,
            _ => paragraph.indent(Some(INDENT * depth as i32), None, None, None),
        });
    }
}

fn inlines<'a>(parent: &'a AstNode<'a>, face: &Face, mut paragraph: Paragraph) -> Paragraph {
    for node in parent.children() {
        let said = |text: &str, face: &Face, paragraph: Paragraph| {
            let run = styled(Run::new().add_text(xml_text(text)), face);

            match &face.link {
                Some(url) => paragraph.add_hyperlink(Hyperlink::new(url, HyperlinkType::External).add_run(run)),
                None => paragraph.add_run(run),
            }
        };

        paragraph = match &node.data().value {
            NodeValue::Text(text) => said(text, face, paragraph),
            NodeValue::HtmlInline(html) => said(html, face, paragraph),
            NodeValue::Code(code) => said(
                &code.literal,
                &Face {
                    code: true,
                    ..face.clone()
                },
                paragraph,
            ),
            NodeValue::SoftBreak | NodeValue::LineBreak => {
                paragraph.add_run(Run::new().add_break(BreakType::TextWrapping))
            }
            NodeValue::Strong(_) => inlines(
                node,
                &Face {
                    bold: true,
                    ..face.clone()
                },
                paragraph,
            ),
            NodeValue::Emph(_) => inlines(
                node,
                &Face {
                    italic: true,
                    ..face.clone()
                },
                paragraph,
            ),
            NodeValue::Strikethrough(_) => inlines(
                node,
                &Face {
                    strike: true,
                    ..face.clone()
                },
                paragraph,
            ),
            NodeValue::Link(link) if is_safe_link(&link.url) => inlines(
                node,
                &Face {
                    link: Some(link.url.clone()),
                    ..face.clone()
                },
                paragraph,
            ),
            _ => inlines(node, face, paragraph),
        };
    }

    paragraph
}

/// Strips XML 1.0 illegal control characters so Word never rejects the generated `.docx`.
fn xml_text(text: &str) -> String {
    text.chars()
        .filter(|letter| !letter.is_control() || matches!(letter, '\t' | '\n' | '\r'))
        .collect()
}

fn styled(mut run: Run, face: &Face) -> Run {
    if face.bold {
        run = run.bold();
    }
    if face.italic {
        run = run.italic();
    }
    if face.strike {
        run = run.strike();
    }
    if face.code {
        run = run.fonts(
            RunFonts::new()
                .ascii(WORD_CODE_FONT)
                .hi_ansi(WORD_CODE_FONT)
                .cs(WORD_CODE_FONT),
        );
    }
    if face.link.is_some() {
        run = run.color("1D4ED8").underline("single");
    }

    run
}
