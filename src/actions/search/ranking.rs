use super::*;

const RRF_K: f64 = 60.0;
// SEARCH-B15: adding a row needs stronger evidence than reinforcing a keyword match.
const SEMANTIC_ONLY_LIMIT: usize = 5;
const SEMANTIC_ONLY_MARGIN: f64 = 0.02;
pub(super) const SEMANTIC_RELATIVE_BAND: f64 = 0.10;

pub(super) fn select_semantic_hits(groups: &mut [ModuleCandidates], max_distance: f64, indexed_keywords: bool) {
    let best = groups
        .iter()
        .flat_map(|group| &group.semantic)
        .map(|item| item.distance)
        .fold(max_distance, f64::min);
    let cutoff = (best + SEMANTIC_RELATIVE_BAND).min(max_distance - SEMANTIC_ONLY_MARGIN);
    let mut suggestions = Vec::new();
    for group in groups.iter_mut() {
        group.semantic.retain_mut(|item| {
            item.hit.related = !group.lexical.iter().any(|hit| hit.identity() == item.hit.identity());
            if item.hit.related && item.distance <= cutoff {
                suggestions.push((item.distance, item.hit.clone()));
            }
            !item.hit.related && item.distance <= best + SEMANTIC_RELATIVE_BAND
        });
    }
    suggestions.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.id.cmp(&b.1.id)));
    if indexed_keywords {
        // With bilingual evidence already searched, use vectors to break ties or recover
        // a single clear miss. A cluster of nearly equal neighbours is not evidence.
        let clear_winner = suggestions.first().is_some_and(|(first, _)| {
            let next = suggestions.get(1).map_or(max_distance, |(distance, _)| *distance);
            next - first >= 2.0 * SEMANTIC_ONLY_MARGIN
        });
        if !clear_winner || groups.iter().any(|group| !group.lexical.is_empty()) {
            return;
        }
        suggestions.truncate(1);
    }
    let mut seen = HashSet::new();
    let mut counts = HashMap::new();
    for (distance, hit) in suggestions {
        if !seen.insert((hit.kind, hit.title.clone(), distance.to_bits())) {
            continue;
        }
        let Some(group) = groups.iter_mut().find(|group| group.kind == hit.module) else {
            continue;
        };
        let count = counts.entry(hit.module).or_insert(group.lexical.len());
        if *count >= PER_MODULE_LIMIT as usize {
            continue;
        }
        *count += 1;
        group.semantic.push(SemanticHit { hit, distance });
    }
}

/// Global reciprocal rank fusion breaks ties within a lexical evidence tier.
pub fn fuse_module_hits(lexical: Vec<Hit>, semantic: Vec<Hit>, cap: usize) -> Vec<Hit> {
    if semantic.is_empty() {
        return lexical.into_iter().take(cap).collect();
    }
    if lexical.is_empty() {
        return semantic.into_iter().take(cap).collect();
    }

    struct Entry {
        hit: Hit,
        score: f64,
        lexical_pos: usize,
        semantic_pos: usize,
    }

    let mut by_id: HashMap<Identity, Entry> = HashMap::with_capacity(lexical.len() + semantic.len());

    for (idx, hit) in lexical.into_iter().enumerate() {
        let rrf = 1.0 / (RRF_K + (idx as f64) + 1.0);
        by_id.insert(
            hit.identity(),
            Entry {
                hit,
                score: rrf,
                lexical_pos: idx,
                semantic_pos: usize::MAX,
            },
        );
    }

    for (idx, hit) in semantic.into_iter().enumerate() {
        let rrf = 1.0 / (RRF_K + (idx as f64) + 1.0);
        if let Some(existing) = by_id.get_mut(&hit.identity()) {
            existing.score += rrf;
            existing.semantic_pos = existing.semantic_pos.min(idx);
        } else {
            by_id.insert(
                hit.identity(),
                Entry {
                    hit,
                    score: rrf,
                    lexical_pos: usize::MAX,
                    semantic_pos: idx,
                },
            );
        }
    }

    let mut entries: Vec<Entry> = by_id.into_values().collect();
    entries.sort_by(|a, b| {
        b.hit
            .relevance
            .cmp(&a.hit.relevance)
            .then_with(|| a.hit.rank.cmp(&b.hit.rank))
            .then_with(|| b.score.total_cmp(&a.score))
            .then_with(|| a.lexical_pos.cmp(&b.lexical_pos))
            .then_with(|| a.semantic_pos.cmp(&b.semantic_pos))
    });

    entries.into_iter().take(cap).map(|entry| entry.hit).collect()
}

/// SEARCH-B03: apply display caps only after global ranking.
pub fn merge_hits(groups: Vec<Vec<Hit>>, limit: usize) -> Vec<Hit> {
    let mut hits: Vec<_> = groups.into_iter().flatten().collect();
    hits.sort_by_key(|hit| (std::cmp::Reverse(hit.relevance), hit.rank));
    apply_limits(&mut hits, limit);
    hits
}

pub(super) fn apply_limits(hits: &mut Vec<Hit>, limit: usize) {
    let mut counts = HashMap::new();
    let mut seen = HashSet::new();
    let mut related = 0;
    hits.retain(|hit| {
        let count = counts.entry(hit.module).or_insert(0);
        if *count >= PER_MODULE_LIMIT || !seen.insert(hit.identity()) || (hit.related && related >= SEMANTIC_ONLY_LIMIT)
        {
            return false;
        }
        *count += 1;
        related += usize::from(hit.related);
        true
    });
    hits.truncate(limit);
}
