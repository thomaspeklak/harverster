use crate::models::RankedCombo;

/// Score a candidate string against a query using fuzzy matching.
/// Returns 0 if no match, higher scores are better.
/// Supports multi-token queries (e.g. "exo feat" matches "EXO-TBA Building - Feature Work").
pub fn score(query: &str, candidate: &str) -> u32 {
    if query.is_empty() {
        return 1; // empty query matches everything with minimal score
    }
    if candidate.is_empty() {
        return 0;
    }

    let mut total_score: u32 = 0;
    let mut token_count: u32 = 0;

    for token in query.split_whitespace() {
        let token_score = score_token(token, candidate);
        if token_score == 0 {
            return 0; // all tokens must match
        }
        total_score += token_score;
        token_count += 1;
    }

    if token_count == 0 { 1 } else { total_score }
}

fn score_token(token: &str, candidate: &str) -> u32 {
    if token.len() > candidate.len() {
        return 0;
    }
    let token_bytes = token.as_bytes();
    let candidate_bytes = candidate.as_bytes();
    let mut best: u32 = 0;

    for start in 0..candidate_bytes.len() {
        let s = score_from(token_bytes, candidate_bytes, start);
        if s > best {
            best = s;
        }
    }
    best
}

fn score_from(token: &[u8], candidate: &[u8], start: usize) -> u32 {
    let mut token_pos: usize = 0;
    let mut cand_pos: usize = start;
    let mut score: u32 = 0;
    let mut consecutive: u32 = 0;
    let is_word_boundary = start == 0
        || candidate[start - 1] == b' '
        || candidate[start - 1] == b'-'
        || candidate[start - 1] == b'_';

    while token_pos < token.len() && cand_pos < candidate.len() {
        if token[token_pos].eq_ignore_ascii_case(&candidate[cand_pos]) {
            score += 1;
            consecutive += 1;
            if consecutive > 1 {
                score += consecutive;
            }
            if token_pos == 0 && is_word_boundary {
                score += 5;
                if start == 0 {
                    score += 5;
                }
            }
            token_pos += 1;
        } else {
            consecutive = 0;
        }
        cand_pos += 1;
    }

    if token_pos < token.len() { 0 } else { score }
}

#[derive(Debug, Clone)]
pub struct RankedResult {
    pub index: usize,
    pub score: u32,
}

/// Filter and rank combos against a query.
/// Returns indices into the combos slice, sorted best-first, capped at max_results.
pub fn rank_combos(combos: &[RankedCombo], query: &str, max_results: usize) -> Vec<RankedResult> {
    let mut results: Vec<RankedResult> = combos
        .iter()
        .enumerate()
        .filter_map(|(i, combo)| {
            let search_text = format!(
                "{} {} {} {}",
                combo.project_code, combo.project_name, combo.client_name, combo.task_name
            );
            let fuzzy_score = score(query, &search_text);
            if fuzzy_score == 0 {
                return None;
            }
            let usage_bonus = combo.use_count.min(50) as u32;
            let combined = fuzzy_score * 10 + usage_bonus;
            Some(RankedResult {
                index: i,
                score: combined,
            })
        })
        .collect();

    results.sort_by(|a, b| b.score.cmp(&a.score));
    results.truncate(max_results);
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_query_matches_everything() {
        assert_eq!(score("", "anything"), 1);
    }

    #[test]
    fn no_match_returns_zero() {
        assert_eq!(score("xyz", "abc"), 0);
    }

    #[test]
    fn exact_prefix_scores_high() {
        let s1 = score("exo", "EXO-TBA Building");
        let s2 = score("exo", "Something Exosphere");
        assert!(s1 > 0);
        assert!(s2 > 0);
        assert!(s1 > s2, "prefix match at word boundary should score higher");
    }

    #[test]
    fn multi_token_query() {
        let s = score("exo feat", "EXO-TBA Building - Feature Work");
        assert!(s > 0);
        let s2 = score("exo zzzz", "EXO-TBA Building - Feature Work");
        assert_eq!(s2, 0);
    }

    #[test]
    fn case_insensitive() {
        let s1 = score("EXO", "exo-tba");
        let s2 = score("exo", "EXO-TBA");
        assert!(s1 > 0);
        assert_eq!(s1, s2);
    }
}
