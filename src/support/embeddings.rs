use std::str::FromStr;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::ai::capabilities::EMBEDDING_DIMENSIONS;
use crate::models::AiProviderKind;
use crate::support::markdown::plain_text;

/// Bump whenever canonical text rendering changes so queries never mix incompatible encodings.
pub const RENDERER_VERSION: u32 = 1;
// Preserve existing single-vector profiles when only the paragraph boundaries change.
const ORIGINAL_CHUNKER_SUFFIX: &str = "|c1";
pub const CHUNKER_VERSION: u32 = 2;

pub fn note_profile(profile: &str) -> String {
    format!(
        "{}|c{CHUNKER_VERSION}",
        profile.strip_suffix(ORIGINAL_CHUNKER_SUFFIX).unwrap_or(profile)
    )
}

/// Target chunk length in Unicode scalar values (~400-600 bilingual tokens).
pub const NOTE_CHUNK_TARGET_CHARS: usize = 1_600;
/// Overlap between adjacent chunks in Unicode scalar values so boundary sentences stay intact.
pub const NOTE_CHUNK_OVERLAP_CHARS: usize = 200;
/// Hard safety cap on chunks emitted for a single long note.
pub const MAX_CHUNKS_PER_NOTE: usize = 64;
/// Hard safety cap on canonical text length for single-vector entities.
pub const MAX_SINGLE_RECORD_CHARS: usize = 16_000;

/// The six workspace modules eligible for semantic indexing (#187).
/// Voice captures, unapproved AI proposals, and soft-deleted records are explicitly excluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmbeddingEntity {
    Task,
    Note,
    Person,
    Committee,
    CommitteeDecision,
    Kpi,
}

impl EmbeddingEntity {
    pub const ALL: [Self; 6] = [
        Self::Task,
        Self::Note,
        Self::Person,
        Self::Committee,
        Self::CommitteeDecision,
        Self::Kpi,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Note => "note",
            Self::Person => "person",
            Self::Committee => "committee",
            Self::CommitteeDecision => "committee_decision",
            Self::Kpi => "kpi",
        }
    }

    pub const fn table_name(self) -> &'static str {
        match self {
            Self::Task => "task_embeddings",
            Self::Note => "note_chunks",
            Self::Person => "person_embeddings",
            Self::Committee => "committee_embeddings",
            Self::CommitteeDecision => "committee_decision_embeddings",
            Self::Kpi => "kpi_embeddings",
        }
    }

    pub const fn id_column(self) -> &'static str {
        match self {
            Self::Task => "task_id",
            Self::Note => "note_id",
            Self::Person => "person_id",
            Self::Committee => "committee_id",
            Self::CommitteeDecision => "committee_decision_id",
            Self::Kpi => "kpi_id",
        }
    }
}

impl FromStr for EmbeddingEntity {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "task" => Ok(Self::Task),
            "note" => Ok(Self::Note),
            "person" => Ok(Self::Person),
            "committee" => Ok(Self::Committee),
            "committee_decision" => Ok(Self::CommitteeDecision),
            "kpi" => Ok(Self::Kpi),
            _ => Err(()),
        }
    }
}

/// Canonical profile identifier stored alongside every vector so mismatched model spaces,
/// dimensions, hint modes, or text renderers are never compared.
pub fn embedding_profile(provider: AiProviderKind, model: &str) -> String {
    let hint_mode = match provider {
        AiProviderKind::Gemini => "asymmetric",
        _ => "symmetric",
    };

    format!(
        "{}|{}|d{}|{}|r{}{ORIGINAL_CHUNKER_SUFFIX}",
        provider.as_str(),
        model.trim(),
        EMBEDDING_DIMENSIONS,
        hint_mode,
        RENDERER_VERSION
    )
}

/// Lowercase 64-character SHA-256 hex digest of canonical source text.
pub fn sha256_hex(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

/// Worst-case bilingual token upper bound for atomic pre-dispatch budget reservation (`AI-B04`).
/// Using 1 token per Unicode scalar guarantees Arabic and English inputs stay within the reserved
/// ceiling, while settlement releases all unused micro-dollars immediately.
pub fn estimate_worst_case_tokens(text: &str) -> u64 {
    u64::try_from(text.chars().count()).unwrap_or(u64::MAX).max(1)
}

/// Rendered chunk ready to embed for a note, carrying exact Unicode character offsets into `notes.content`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteChunkDraft {
    pub chunk_index: i32,
    pub char_start: i32,
    pub char_end: i32,
    pub text: String,
}

/// Rendered note payload: whole-note `content_hash` plus one or more chunks with source offsets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedNote {
    pub content_hash: String,
    pub chunks: Vec<NoteChunkDraft>,
}

/// Task: `title`, `description`, linked live `committee.name`.
pub fn render_task(title: &str, description: Option<&str>, committee_name: Option<&str>) -> String {
    let mut parts = Vec::new();
    push_labeled(&mut parts, "Task", Some(title));
    push_labeled(&mut parts, "Committee", committee_name);
    push_plain(&mut parts, description);
    truncate_chars(&parts.join("\n"), MAX_SINGLE_RECORD_CHARS)
}

/// Person: `full_name`, `display_name`, `role_title`, `organization`.
/// Email, phone, and private notes are intentionally excluded (#187 data egress boundary).
pub fn render_person(
    full_name: &str,
    display_name: Option<&str>,
    role_title: Option<&str>,
    organization: Option<&str>,
) -> String {
    let mut parts = Vec::new();
    push_labeled(&mut parts, "Person", Some(full_name));
    if let Some(display) = clean(display_name)
        && display != full_name.trim()
    {
        parts.push(format!("Known as: {display}"));
    }
    push_labeled(&mut parts, "Role", role_title);
    push_labeled(&mut parts, "Organization", organization);
    truncate_chars(&parts.join("\n"), MAX_SINGLE_RECORD_CHARS)
}

/// Committee: `name`, `description`, `ownership`.
pub fn render_committee(name: &str, description: Option<&str>, ownership: Option<&str>) -> String {
    let mut parts = Vec::new();
    push_labeled(&mut parts, "Committee", Some(name));
    push_labeled(&mut parts, "Ownership", ownership);
    push_plain(&mut parts, description);
    truncate_chars(&parts.join("\n"), MAX_SINGLE_RECORD_CHARS)
}

/// Committee decision: `reference_code`, `title`, `rationale`, linked live `committee.name`.
pub fn render_committee_decision(
    reference_code: &str,
    title: &str,
    rationale: Option<&str>,
    committee_name: Option<&str>,
) -> String {
    let mut parts = Vec::new();
    let heading = match clean(Some(reference_code)) {
        Some(code) => format!("Decision {code}: {}", title.trim()),
        None => format!("Decision: {}", title.trim()),
    };
    if !title.trim().is_empty() || !reference_code.trim().is_empty() {
        parts.push(heading);
    }
    push_labeled(&mut parts, "Committee", committee_name);
    push_plain(&mut parts, rationale);
    truncate_chars(&parts.join("\n"), MAX_SINGLE_RECORD_CHARS)
}

/// KPI: `name`, `category`, `notes`.
pub fn render_kpi(name: &str, category: Option<&str>, notes: Option<&str>) -> String {
    let mut parts = Vec::new();
    push_labeled(&mut parts, "KPI", Some(name));
    push_labeled(&mut parts, "Category", category);
    push_plain(&mut parts, notes);
    truncate_chars(&parts.join("\n"), MAX_SINGLE_RECORD_CHARS)
}

/// Note: `title`, `tags`, linked live `participants` names, and chunked markdown `content` with
/// character offsets (`char_start`, `char_end`) pointing into the stored markdown `content`.
pub fn render_note_chunks(
    title: &str,
    tags: &[String],
    content: Option<&str>,
    participant_names: &[String],
) -> RenderedNote {
    render_note_chunks_with_limits(
        title,
        tags,
        content,
        participant_names,
        NOTE_CHUNK_TARGET_CHARS,
        NOTE_CHUNK_OVERLAP_CHARS,
    )
}

fn render_note_chunks_with_limits(
    title: &str,
    tags: &[String],
    content: Option<&str>,
    participant_names: &[String],
    target_chars: usize,
    overlap_chars: usize,
) -> RenderedNote {
    let mut header_parts = Vec::new();
    push_labeled(&mut header_parts, "Note", Some(title));

    let clean_tags: Vec<&str> = tags.iter().filter_map(|t| clean(Some(t.as_str()))).collect();
    if !clean_tags.is_empty() {
        header_parts.push(format!("Tags: {}", clean_tags.join(", ")));
    }

    let mut clean_people: Vec<&str> = participant_names
        .iter()
        .filter_map(|p| clean(Some(p.as_str())))
        .collect();
    clean_people.sort_unstable();
    clean_people.dedup();
    if !clean_people.is_empty() {
        header_parts.push(format!("Participants: {}", clean_people.join(", ")));
    }

    let header = header_parts.join("\n");
    let raw_content = content.unwrap_or_default();

    let whole_canonical = if raw_content.trim().is_empty() {
        header.clone()
    } else {
        format!("{header}\n\n{raw_content}")
    };
    let content_hash = sha256_hex(&whole_canonical);

    if header.is_empty() && raw_content.trim().is_empty() {
        return RenderedNote {
            content_hash,
            chunks: Vec::new(),
        };
    }

    if raw_content.trim().is_empty() {
        return RenderedNote {
            content_hash,
            chunks: vec![NoteChunkDraft {
                chunk_index: 0,
                char_start: 0,
                char_end: 0,
                text: header,
            }],
        };
    }

    let mut spans = Vec::new();
    let mut offset = 0;
    for paragraph in raw_content.split_inclusive("\n\n") {
        let count = paragraph.chars().count();
        for (start, end, slice) in chunk_char_spans(paragraph, target_chars, overlap_chars, MAX_CHUNKS_PER_NOTE) {
            spans.push((offset + start, offset + end, slice));
        }
        offset += count;
        if spans.len() > MAX_CHUNKS_PER_NOTE {
            // Pack unusually fragmented documents into larger windows to preserve the tail.
            spans = chunk_char_spans(raw_content, target_chars, overlap_chars, MAX_CHUNKS_PER_NOTE);
            break;
        }
    }
    let mut chunks = Vec::with_capacity(spans.len());

    for (idx, (char_start, char_end, slice)) in spans.into_iter().enumerate() {
        let rendered_body = plain_text(slice);
        let body_trimmed = rendered_body.trim();
        let text = if body_trimmed.is_empty() {
            header.clone()
        } else if header.is_empty() {
            body_trimmed.to_owned()
        } else {
            format!("{header}\n\n{body_trimmed}")
        };
        if text.is_empty() {
            continue;
        }
        chunks.push(NoteChunkDraft {
            chunk_index: i32::try_from(idx).unwrap_or(i32::MAX),
            char_start: i32::try_from(char_start).unwrap_or(i32::MAX),
            char_end: i32::try_from(char_end).unwrap_or(i32::MAX),
            text,
        });
    }

    if chunks.is_empty() && !header.is_empty() {
        chunks.push(NoteChunkDraft {
            chunk_index: 0,
            char_start: 0,
            char_end: 0,
            text: header,
        });
    }

    RenderedNote { content_hash, chunks }
}

/// Split `text` into overlapping `(char_start, char_end, &str)` spans preferring paragraph, line,
/// then whitespace boundaries. Offsets are counted in Unicode scalars to match `markdown::render`.
fn chunk_char_spans(
    text: &str,
    target_chars: usize,
    overlap_chars: usize,
    max_chunks: usize,
) -> Vec<(usize, usize, &str)> {
    let char_offsets: Vec<usize> = text.char_indices().map(|(byte, _)| byte).collect();
    let total_chars = char_offsets.len();
    if total_chars == 0 {
        return Vec::new();
    }

    let target = target_chars.max(1);
    let overlap = overlap_chars.min(target / 2);
    let byte_at = |char_idx: usize| -> usize {
        if char_idx >= total_chars {
            text.len()
        } else {
            char_offsets[char_idx]
        }
    };

    let mut spans = Vec::new();
    let mut start = 0usize;

    while start < total_chars && spans.len() < max_chunks {
        let mut end = (start + target).min(total_chars);

        if end < total_chars {
            let window = &text[byte_at(start)..byte_at(end)];
            let min_keep_chars = target / 2;
            let min_keep_byte = byte_at(start + min_keep_chars) - byte_at(start);

            let split_byte = window
                .rfind("\n\n")
                .filter(|&pos| pos >= min_keep_byte)
                .or_else(|| window.rfind('\n').filter(|&pos| pos >= min_keep_byte))
                .or_else(|| window.rfind(char::is_whitespace).filter(|&pos| pos >= min_keep_byte));

            if let Some(rel_byte) = split_byte {
                let abs_byte = byte_at(start) + rel_byte;
                if let Ok(split_char) = char_offsets.binary_search(&abs_byte)
                    && split_char > start
                {
                    end = split_char;
                }
            }
        }

        let slice = &text[byte_at(start)..byte_at(end)];
        if !slice.trim().is_empty() {
            spans.push((start, end, slice));
        }

        if end >= total_chars {
            break;
        }

        let next_start = end.saturating_sub(overlap);
        start = if next_start <= start { end } else { next_start };
    }

    spans
}

fn clean(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|s| !s.is_empty())
}

fn push_labeled(parts: &mut Vec<String>, label: &str, value: Option<&str>) {
    if let Some(val) = clean(value) {
        parts.push(format!("{label}: {val}"));
    }
}

fn push_plain(parts: &mut Vec<String>, value: Option<&str>) {
    if let Some(val) = clean(value) {
        parts.push(val.to_owned());
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    match text.char_indices().nth(max_chars) {
        Some((byte_idx, _)) => text[..byte_idx].to_owned(),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn person_renderer_excludes_contact_details() {
        let rendered = render_person("Nadia Al-Harbi", Some("Nadia"), Some("CFO"), Some("Acme Corp"));
        assert!(rendered.contains("Nadia Al-Harbi"));
        assert!(rendered.contains("Known as: Nadia"));
        assert!(rendered.contains("Role: CFO"));
        assert!(rendered.contains("Organization: Acme Corp"));
    }

    #[test]
    fn search_b18_short_paragraphs_keep_independent_unicode_source_spans() {
        let body = "ميزانية السنة القادمة\n\nInfrastructure renewal";
        let rendered = render_note_chunks("Minutes", &[], Some(body), &[]);
        assert_eq!(rendered.chunks.len(), 2);
        let second = &rendered.chunks[1];
        assert!(second.text.contains("Infrastructure renewal"));
        assert!(!second.text.contains("ميزانية"));
        assert_eq!(
            body.chars().skip(second.char_start as usize).collect::<String>(),
            "Infrastructure renewal"
        );
        assert_eq!(second.char_end as usize, body.chars().count());
    }

    #[test]
    fn long_note_splits_into_overlapping_chunks_with_valid_char_offsets() {
        let p1 = "الاجتماع الأول لمناقشة الميزانية السنوية وتوزيع الموارد المالية للربع القادم.\n\n";
        let p2 = "Decision: approve hiring two backend engineers for the platform reliability team.\n\n";
        let p3 = "Action item at the end of the meeting: finalize Q4 vendor contracts before Friday.";
        let body = format!("{p1}{p2}{p3}");

        let rendered = render_note_chunks_with_limits(
            "Quarterly Review",
            &["budget".into(), "hiring".into()],
            Some(&body),
            &["Sara".into(), "Omar".into()],
            110,
            25,
        );

        assert!(rendered.chunks.len() >= 2);
        assert_eq!(rendered.content_hash.len(), 64);

        let body_chars: Vec<char> = body.chars().collect();
        for (i, chunk) in rendered.chunks.iter().enumerate() {
            assert_eq!(chunk.chunk_index, i as i32);
            assert!(chunk.char_start >= 0);
            assert!(chunk.char_end > chunk.char_start);
            assert!((chunk.char_end as usize) <= body_chars.len());
            assert!(chunk.text.contains("Note: Quarterly Review"));
            assert!(chunk.text.contains("Participants: Omar, Sara"));
        }

        let last = rendered.chunks.last().unwrap();
        assert!(last.text.contains("vendor contracts"));
    }

    #[test]
    fn embedding_profile_distinguishes_provider_model_and_hint_mode() {
        let openai = embedding_profile(AiProviderKind::Openai, "text-embedding-3-small");
        let gemini = embedding_profile(AiProviderKind::Gemini, "gemini-embedding-001");
        assert_ne!(openai, gemini);
        assert!(openai.contains("|d1024|symmetric|"));
        assert!(gemini.contains("|d1024|asymmetric|"));
    }
}
