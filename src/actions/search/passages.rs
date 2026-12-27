use super::*;

pub(super) fn passage(content: Option<&str>, phrase: &str, include_context: bool) -> Option<String> {
    if phrase.is_empty() {
        return None;
    }
    let plain = crate::support::markdown::plain_text(content?);
    let text = plain.trim();
    if text.is_empty() {
        return None;
    }
    let normalized = normalize(text);
    // Normalizing drops vowel marks, so a byte offset in `normalized` is not one in `text`.
    let position = normalized
        .find(phrase)
        .and_then(|found| {
            let mut kept = 0;
            text.chars().position(|letter| {
                kept += normalize(letter.encode_utf8(&mut [0; 4])).len();
                kept > found
            })
        })
        .or_else(|| {
            text.split_inclusive('\n')
                .scan(0, |offset, line| {
                    let start = *offset;
                    *offset += line.len();
                    Some((start, normalize(line)))
                })
                .find(|(_, line)| lexical::all_terms(line, phrase))
                .map(|(start, _)| text[..start].chars().count())
        });
    if position.is_none() && !include_context && !phrase.chars().any(|c| ('ء'..='ي').contains(&c)) {
        return None;
    }
    let start = position.unwrap_or_default().saturating_sub(35);
    let excerpt = text.chars().skip(start).take(220).collect::<String>();
    Some(format!(
        "{}{}{}",
        if start > 0 { "…" } else { "" },
        excerpt.trim(),
        if text.chars().nth(start + 220).is_some() {
            "…"
        } else {
            ""
        }
    ))
}
