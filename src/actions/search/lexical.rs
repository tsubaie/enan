use laravel::db::{self, Condition, Order};

use super::{Hit, SearchKind, normalize};

#[derive(Clone, Copy)]
pub(super) enum Pass<'a> {
    Direct,
    Typo,
    Aliases(&'a str),
}

impl Pass<'_> {
    pub fn fuzzy(self) -> bool {
        matches!(self, Self::Typo)
    }

    pub fn matches(self, phrase: &str, kind: &str) -> Condition {
        let Self::Aliases(profile) = self else {
            return matches(phrase, self.fuzzy());
        };
        // Require all words in one phrase, not a union of unrelated aliases.
        db::all([db::raw!(
            "id IN (
            SELECT a.entity_id FROM search_aliases a
            -- OFFSET 0 looks up only the matches; a plain join built the text of every record.
            CROSS JOIN LATERAL (SELECT source_revision,body FROM search_alias_sources
                WHERE entity_type={kind} AND entity_id=a.entity_id OFFSET 0) s
            WHERE a.entity_type={kind} AND profile={profile} AND failures=0
            -- Completing or snoozing bumps the revision but leaves the words as they were.
            AND (a.source_revision = s.source_revision
                OR content_hash = encode(sha256(convert_to(s.body,'UTF8')),'hex'))
            AND enan_document_v1(terms) @@ plainto_tsquery('simple', enan_terms_v1({phrase}))
            AND EXISTS (SELECT FROM unnest(string_to_array(terms,chr(10))) AS term
                WHERE enan_document_v1(term) @@ plainto_tsquery('simple', enan_terms_v1({phrase}))))"
        )])
    }
}

// Expression indexes and pg_trgm operators require PostgreSQL-specific expressions...
pub(super) fn matches(phrase: &str, fuzzy: bool) -> Condition {
    if fuzzy && phrase.len() < TRIGRAM_SAFE_LENGTH {
        let pattern = one_edit_pattern(phrase);
        return db::all([db::raw!("search_text ~ {pattern}")]);
    }
    if fuzzy {
        return db::any(phrase.as_bytes().windows(3).filter_map(|gram| {
            std::str::from_utf8(gram)
                .ok()
                .map(|word| db::col("search_text").like_case_sensitive(format!("%{word}%")))
        }));
    }
    let literal = db::col("search_text").contains(phrase);
    // A single Latin word already has every exact token match in its substring set...
    if phrase.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return db::col("search_text").like_case_sensitive(format!("%{phrase}%"));
    }
    if !phrase.chars().all(|c| c.is_alphanumeric() || c.is_whitespace()) {
        return literal;
    }
    // Two characters are too short for the trigram index, so a substring match reads every row. A word
    // prefix stays on the text index and still finds `q4` in `Q4/2026`, which is one token.
    if phrase.chars().count() == 2 && phrase.chars().any(|c| c.is_ascii_digit()) {
        return db::all([db::raw!(
            "enan_document_v1(search_text) @@ to_tsquery('simple', {phrase} || ':*')"
        )]);
    }
    let tokens = db::raw!("enan_document_v1(search_text) @@ plainto_tsquery('simple', enan_terms_v1({phrase}))");
    literal | tokens
}

// From this length one edit always leaves three letters in a row, so a shared trigram finds the word.
// Shorter words may share none (`bugdet`, `budget`).
const TRIGRAM_SAFE_LENGTH: usize = 8;

// Every spelling one edit from the word, matched as a whole word. Typo candidates are ASCII letters,
// so they need no escaping.
fn one_edit_pattern(word: &str) -> String {
    let mut spellings = Vec::new();
    for at in 0..=word.len() {
        let (head, tail) = word.split_at(at);
        spellings.push(format!("{head}.{tail}"));
        let Some(rest) = tail.get(1..) else { continue };
        spellings.push(format!("{head}{rest}"));
        spellings.push(format!("{head}.{rest}"));
        if let Some(after) = tail.get(2..) {
            spellings.push(format!("{head}{}{}{after}", &rest[..1], &tail[..1]));
        }
    }
    format!(r"\m(?:{})\M", spellings.join("|"))
}

fn is_arabic(phrase: &str) -> bool {
    phrase.chars().any(|c| ('ء'..='ي').contains(&c))
}

/// `title_line` is the line of `search_text` that holds the title: 2 for decisions, after their code.
pub(super) fn order(phrase: &str, fuzzy: bool, title_line: i32) -> Order {
    if fuzzy {
        return db::raw!("word_similarity({phrase}, search_text)").desc();
    }
    // The database picks the candidates, so it must rank word forms in titles above body matches too.
    // Stemming the query once is cheap; reshaping every matching title in SQL was not.
    let arabic = is_arabic(phrase);
    let stems = words(phrase)
        .map(|word| format!("%{}%", arabic_form(word)))
        .collect::<Vec<_>>()
        .join(" ");
    if !phrase.contains(' ') {
        return db::raw!(
            "CASE WHEN split_part(search_text, chr(10), {title_line}::int) = {phrase} THEN 10
            WHEN starts_with(search_text, {phrase}) THEN 9
            WHEN strpos(split_part(search_text, chr(10), {title_line}::int), {phrase}) > 0 THEN 8
            WHEN {arabic} AND split_part(search_text, chr(10), {title_line}::int) LIKE ALL(string_to_array({stems}, ' ')) THEN 6
            WHEN strpos(search_text, {phrase}) > 0 THEN 5
            ELSE 2 END"
        )
        .desc();
    }
    db::raw!(
        "CASE WHEN split_part(search_text, chr(10), {title_line}::int) = {phrase} THEN 10
        WHEN starts_with(search_text, {phrase}) THEN 9
        WHEN strpos(split_part(search_text, chr(10), {title_line}::int), {phrase}) > 0 THEN 8
        WHEN to_tsvector('simple', split_part(search_text, chr(10), {title_line}::int)) @@ plainto_tsquery('simple', {phrase}) THEN 7
        WHEN {arabic} AND split_part(search_text, chr(10), {title_line}::int) LIKE ALL(string_to_array({stems}, ' ')) THEN 6
        WHEN strpos(search_text, {phrase}) > 0 THEN 5
        WHEN to_tsvector('simple', search_text) @@ plainto_tsquery('simple', {phrase}) THEN 4
        ELSE 2 END"
    )
    .desc()
}

fn without_article(word: &str) -> &str {
    for prefix in [
        "وبال", "فبال", "وكال", "فكال", "وال", "فال", "بال", "كال", "ولل", "فلل", "لل", "ال",
    ] {
        if let Some(rest) = word.strip_prefix(prefix)
            && rest.chars().count() >= 3
        {
            return rest;
        }
    }
    word
}

// A copy of the first three rules of `enan_terms_v1` (the migration that indexes search terms), which
// decides what matches. Change them together.
fn arabic_form(word: &str) -> &str {
    let word = without_article(word);
    for suffix in ["تها", "تهم", "تنا", "ته", "ات", "ون", "ين", "ة", "ه"] {
        if let Some(base) = word.strip_suffix(suffix)
            && base.chars().count() >= 3
        {
            return base;
        }
    }
    word
}

// These comparisons only rank rows already admitted by PostgreSQL...
fn secondary_title(title: &str, phrase: &str) -> u8 {
    if !is_arabic(phrase) {
        return 0;
    }
    for (score, form) in [(7, without_article as fn(&str) -> &str), (6, arabic_form)] {
        if phrase
            .split_whitespace()
            .all(|term| words(title).any(|word| form(term) == form(word)))
        {
            return score;
        }
    }
    0
}

pub(super) fn typo_candidate(phrase: &str) -> bool {
    (5..=32).contains(&phrase.len()) && phrase.bytes().all(|byte| byte.is_ascii_alphabetic())
}

fn one_edit(a: &str, b: &str) -> bool {
    if a.len().abs_diff(b.len()) > 1 || !b.is_ascii() {
        return false;
    }
    let common = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a.as_bytes()[common..], &b.as_bytes()[common..]);
    match a.len().cmp(&b.len()) {
        std::cmp::Ordering::Greater => &a[1..] == b,
        std::cmp::Ordering::Less => a == &b[1..],
        std::cmp::Ordering::Equal => {
            a.is_empty() || a[1..] == b[1..] || (a.len() >= 2 && a[0] == b[1] && a[1] == b[0] && a[2..] == b[2..])
        }
    }
}

pub(super) fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

// Only return words already visible on this hit. Neither aliases nor raw model output
// belong in the response, even when they helped retrieve a record.
pub(super) fn translated_words(hit: &Hit, translations: &[String]) -> Vec<String> {
    let terms: Vec<_> = translations
        .iter()
        .flat_map(|phrase| words(phrase))
        .filter(|term| term.chars().count() > 1 && term.chars().any(char::is_alphabetic))
        .map(arabic_form)
        .collect();
    let mut found = Vec::new();
    for field in [Some(&hit.title), hit.excerpt.as_ref(), hit.subtitle.as_ref()]
        .into_iter()
        .flatten()
    {
        for word in words(&normalize(field)) {
            if terms.contains(&arabic_form(word)) && !found.iter().any(|item| item == word) {
                found.push(word.to_owned());
            }
        }
    }
    found
}

pub(super) fn all_terms(text: &str, phrase: &str) -> bool {
    phrase
        .split_whitespace()
        .all(|term| words(text).any(|word| word == term))
}

pub(super) fn grade(hit: &mut Hit, phrase: &str, original: &str, text: &str, metadata: &str, fuzzy: bool) {
    let title = normalize(&hit.title);
    let raw = original.trim().to_lowercase();
    let code = hit.kind == SearchKind::Decisions
        && text.split_once('\n').is_some_and(|(first, _)| first == phrase)
        && title.starts_with(phrase)
        && title != phrase;
    hit.relevance = if fuzzy {
        if words(&title).any(|word| one_edit(phrase, word)) {
            2
        } else if words(text).any(|word| one_edit(phrase, word)) {
            1
        } else {
            0
        }
    } else if code {
        12
    } else if hit.title.to_lowercase() == raw {
        11
    } else if title == phrase {
        10
    } else if title.starts_with(phrase) {
        9
    } else if title.contains(phrase) {
        8
    } else if all_terms(&title, phrase) {
        7
    } else if let score @ 6..=7 = secondary_title(&title, phrase) {
        score
    } else if metadata.contains(phrase) || all_terms(metadata, phrase) {
        6
    } else if text.contains(phrase) {
        5
    } else if all_terms(text, phrase) {
        4
    } else if hit.excerpt.is_some() {
        3
    } else {
        2
    };
}
