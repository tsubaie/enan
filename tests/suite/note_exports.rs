use app::http::handlers::{note_exports, sessions};
use app::models::{Note, User};
use app::support::export::{Document, Format};
use laravel::testing::prelude::*;

fn export(note: &Note, format: &str) -> laravel::Result<String> {
    route!(note_exports::show, note.id, format)
}

#[laravel::test]
async fn a_guest_cannot_download_a_note(app: Application) -> laravel::Result<()> {
    let note = Note::factory().create().await?;

    app.get(export(&note, "pdf")?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    Ok(())
}

#[laravel::test]
async fn notes_b29_a_note_downloads_as_a_pdf_and_as_a_word_file_named_after_it(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let note = Note::factory()
        .titled("محضر: المجلس/الربع الرابع")
        .written("## القرارات\n\n- [x] اعتماد **الميزانية**\n\n| البند | الموعد |\n|---|---|\n| العقود | غدًا |\n")
        .create()
        .await?;

    let pdf = app.get(export(&note, "pdf")?).acting_as(&user).await;
    pdf.assert_ok()
        .assert_header("content-type", "application/pdf")
        .assert_download("محضر  المجلس الربع الرابع.pdf");
    assert!(pdf.bytes().starts_with(b"%PDF-"));

    let word = app.get(export(&note, "docx")?).acting_as(&user).await;
    word.assert_ok().assert_download("محضر  المجلس الربع الرابع.docx");
    assert!(word.bytes().starts_with(b"PK"));

    Ok(())
}

#[laravel::test]
async fn notes_b29_only_the_two_kinds_of_file_are_offered(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let note = Note::factory().create().await?;

    app.get(export(&note, "exe")?).acting_as(&user).await.assert_not_found();

    Ok(())
}

// NOTES-A09: a note's words reach the page as words. Typst that could read a file is never run.
#[laravel::test]
async fn notes_b29_a_notes_text_is_never_run_as_typst(_app: Application) {
    let hostile =
        "#read(\"/etc/passwd\") #panic(\"run\") $x$ <label> @ref\n\n[`#panic()`](https://enan.test \"#panic()\")";
    let document = Document {
        title: "#panic(\"title\")",
        subtitle: "",
        markdown: hostile,
    };

    assert!(document.render(Format::Pdf).is_ok());
}

#[test]
fn notes_b29_an_arabic_note_is_written_right_to_left_table_included() {
    let word = |title| {
        let document = Document {
            title,
            subtitle: "",
            markdown: "| a | b |\n|---|---|\n| c | d |\n",
        };
        let file = document.render(Format::Docx).unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(file)).unwrap();

        std::io::read_to_string(zip.by_name("word/document.xml").unwrap()).unwrap()
    };

    let arabic = word("محضر");
    assert!(arabic.contains("<w:bidi />") && arabic.contains("<w:bidiVisual />"));

    let english = word("Minutes");
    assert!(!english.contains("<w:bidi />") && !english.contains("<w:bidiVisual />"));
}

#[test]
fn notes_b29_docx_strips_xml_control_characters_and_clamps_deep_lists() {
    let deep_list: String = (0..12)
        .map(|depth| format!("{}- level {depth}\n", "  ".repeat(depth)))
        .collect();
    let document = Document {
        title: "Board\u{000B}Minutes\u{001B}",
        subtitle: "2026\u{000C}-12-07",
        markdown: &format!("Body\u{0000}text\u{0007}\n\n```\ncode\u{001B}line\n```\n\n{deep_list}"),
    };

    let file = document.render(Format::Docx).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(file)).unwrap();
    let xml = std::io::read_to_string(zip.by_name("word/document.xml").unwrap()).unwrap();

    assert!(xml.contains("BoardMinutes"));
    assert!(xml.contains("Bodytext"));
    assert!(xml.contains("codeline"));
    assert!(!xml.chars().any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r')));
    assert!(!xml.contains("w:ilvl w:val=\"9\""));
}

#[test]
fn notes_b29_docx_divider_draws_only_a_bottom_line_not_a_box() {
    let document = Document {
        title: "اجتماع مع لجنة سداد",
        subtitle: "2026-12-02",
        markdown: "سياق الاجتماع\n\n---\n\nالملاحظات",
    };

    let file = document.render(Format::Docx).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(file)).unwrap();
    let xml = std::io::read_to_string(zip.by_name("word/document.xml").unwrap()).unwrap();

    let (_, after_pbdr) = xml.split_once("<w:pBdr>").expect("divider paragraph border");
    let (pbdr, _) = after_pbdr.split_once("</w:pBdr>").expect("closing pBdr");

    assert!(pbdr.contains("<w:bottom "), "{pbdr}");
    assert!(pbdr.contains(r#"w:val="single""#), "{pbdr}");
    assert!(pbdr.contains(r#"w:sz="6""#), "{pbdr}");
    assert!(pbdr.contains(r#"w:color="999999""#), "{pbdr}");
    assert!(!pbdr.contains("<w:top "), "{pbdr}");
    assert!(!pbdr.contains("<w:left "), "{pbdr}");
    assert!(!pbdr.contains("<w:right "), "{pbdr}");

    let styles = std::io::read_to_string(zip.by_name("word/styles.xml").unwrap()).unwrap();
    assert!(styles.contains("Sakkal Majalla"), "{styles}");
}
