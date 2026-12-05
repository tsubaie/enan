use app::support::markdown::{plain_text, render, toggle_task};

#[test]
fn notes_a09_scripts_images_raw_html_and_unsafe_links_never_reach_the_page() {
    let html = render(
        "<script>alert(1)</script>\n\n<b onclick=\"x()\">raw</b>\n\n![cat](https://x.test/cat.png)\n\n[bad](javascript:alert(1)) [here](/people) [ok](https://enan.test)",
        &[],
    );

    assert!(!html.contains("script"), "{html}");
    assert!(!html.contains("onclick"), "{html}");
    assert!(!html.contains("<b>"), "{html}");
    assert!(!html.contains("<img"), "{html}");
    assert!(!html.contains("javascript:"), "{html}");
    assert!(!html.contains("/people"), "{html}");
    assert!(
        html.contains(r#"href="https://enan.test" target="_blank" rel="noopener noreferrer">ok</a>"#),
        "{html}"
    );
    assert_eq!(html.matches("href=").count(), 1, "{html}");
}

#[test]
fn notes_a09_every_block_takes_the_direction_of_its_own_text_and_says_where_it_came_from() {
    let html = render("# عنوان\n\nfirst line\nsecond line\n\n- item\n\n> quote", &[]);

    assert!(html.contains(r#"<h1 data-sourcepos="1:1-1:7" dir="auto">"#), "{html}");
    assert!(html.contains(r#"<p data-sourcepos="3:1-4:11" dir="auto">"#), "{html}");
    // NOTES-B07: a single line break is kept.
    assert!(html.contains("first line<br"), "{html}");
    // An item stays on the list's side, so its marker and its text keep one edge.
    assert!(html.contains(r#"<li data-sourcepos="6:1-6:6">item</li>"#), "{html}");
    assert!(html.contains("<blockquote"), "{html}");
    assert!(!html.contains("class="), "{html}");
}

#[test]
fn notes_b07_tables_strikethrough_bare_links_and_checklists_are_rendered() {
    let html = render(
        "| a | b |\n|---|---|\n| 1 | 2 |\n\n~~gone~~ https://enan.test\n\n- [ ] open\n- [x] done",
        &[],
    );

    assert!(html.contains("<table"), "{html}");
    assert!(html.contains(">gone</del>"), "{html}");
    assert!(html.contains(r#"href="https://enan.test""#), "{html}");
    assert_eq!(html.matches(r#"type="checkbox""#).count(), 2, "{html}");
    assert_eq!(html.matches("checked").count(), 1, "{html}");
}

#[test]
fn notes_b25_a_checklist_with_blank_lines_between_its_items_still_has_its_boxes() {
    // The text of such an item is a paragraph after the box; the page's styles keep the two on one line.
    let html = render("- [ ] a\n\n- [x] b", &[]);

    assert_eq!(html.matches("> \n<p").count(), 2, "{html}");
    assert_eq!(toggle_task("- [ ] a\n\n- [x] b", 1).unwrap(), "- [ ] a\n\n- [ ] b");
}

#[test]
fn notes_b25_a_box_is_flipped_in_the_source_wherever_it_sits() {
    let note =
        "مهام 🙂\n\n- [ ] first\n  - [x] nested\n\n> - [ ] quoted\n\n```\n- [ ] code, not a box\n```\n\n- [X] last";

    assert_eq!(
        toggle_task(note, 0).unwrap(),
        note.replace("- [ ] first", "- [x] first")
    );
    assert_eq!(
        toggle_task(note, 1).unwrap(),
        note.replace("- [x] nested", "- [ ] nested")
    );
    assert_eq!(
        toggle_task(note, 2).unwrap(),
        note.replace("> - [ ] quoted", "> - [x] quoted")
    );
    // The fenced one is text, so the fourth box is the last line's.
    assert_eq!(toggle_task(note, 3).unwrap(), note.replace("- [X] last", "- [ ] last"));
    assert_eq!(toggle_task(note, 4), None);
    assert_eq!(render(note, &[]).matches(r#"type="checkbox""#).count(), 4);
}

#[test]
fn notes_b25_a_box_after_arabic_and_windows_line_endings_is_still_found() {
    let note = "عنوان\r\n\r\n- [ ] بند أول\r\n- [ ] ثانٍ";

    assert_eq!(toggle_task(note, 1).unwrap(), "عنوان\r\n\r\n- [ ] بند أول\r\n- [x] ثانٍ");
}

#[test]
fn notes_b04_the_search_index_reads_the_words_and_not_the_markdown() {
    assert_eq!(
        plain_text(
            "# Budget\n\n**Agreed** with [the board](https://enan.test)\nnext week\n\n- [x] `send` it\n\n```\nlet a = 1;\n```"
        ),
        "Budget\nAgreed with the board next week\nsend it\nlet a = 1;\n"
    );
}

#[test]
fn notes_b08_a_mention_reads_as_a_pill_and_the_longest_name_wins() {
    let html = render(
        "Met @Ali Hassan and @Ali, not @Alice.\n\n`@Ali`",
        &["Ali", "Ali Hassan"],
    );

    assert!(
        html.contains(
            r#"Met <mark data-sourcepos="1:5-1:15" dir="auto">@Ali Hassan</mark> and <mark data-sourcepos="1:21-1:24" dir="auto">@Ali</mark>, not @Alice."#
        ),
        "{html}"
    );
    assert!(html.contains(">@Ali</code>"), "{html}");
    // Nobody writes a pill by hand.
    assert!(!render("==@Ali== <mark>x</mark>", &[]).contains("<mark"));
}
