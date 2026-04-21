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
    pub score: f64,
}

/// Recency-weighted usage bonus for a combo.
///
/// `recency_score` is the SQL-computed sum of `exp(-age_days / 7)` across
/// every time entry. Multiplying by `min(1, use_count / 3)` dampens combos
/// with only a handful of entries, so a single brand-new booking cannot
/// leapfrog an established combo.
fn usage_bonus(combo: &RankedCombo) -> f64 {
    let confidence = (combo.use_count as f64 / 3.0).min(1.0);
    combo.recency_score * confidence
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
            // Fuzzy score dominates so that textual match quality still wins;
            // usage bonus breaks ties between similarly-matching combos.
            let combined = fuzzy_score as f64 * 10.0 + usage_bonus(combo);
            Some(RankedResult {
                index: i,
                score: combined,
            })
        })
        .collect();

    results.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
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

    fn combo(code: &str, use_count: i64, recency_score: f64) -> RankedCombo {
        RankedCombo {
            project_id: 1,
            task_id: 1,
            project_code: code.to_string(),
            project_name: code.to_string(),
            client_name: "c".into(),
            task_name: "t".into(),
            is_billable: true,
            use_count,
            last_used: None,
            recency_score,
        }
    }

    #[test]
    fn recent_shift_beats_large_older_history() {
        // A: 30 entries, each 20 days old → sum exp(-20/7) * 30 ≈ 1.77
        // B: 5 entries today → 5.0
        let a_recency = 30.0 * (-20.0f64 / 7.0).exp();
        let b_recency = 5.0;
        let combos = vec![combo("aaa", 30, a_recency), combo("bbb", 5, b_recency)];
        let ranked = rank_combos(&combos, "", 10);
        assert_eq!(ranked[0].index, 1, "recent B should outrank older A");
    }

    #[test]
    fn single_booking_cannot_leapfrog_established_combo() {
        // A: 20 entries, 10 days old → 20 * exp(-10/7) ≈ 4.88
        // B: 1 entry today, recency = 1.0; dampened by count/3 → 0.33
        let a_recency = 20.0 * (-10.0f64 / 7.0).exp();
        let b_recency = 1.0;
        let combos = vec![combo("aaa", 20, a_recency), combo("bbb", 1, b_recency)];
        let ranked = rank_combos(&combos, "", 10);
        assert_eq!(
            ranked[0].index, 0,
            "lone recent booking must not beat 20-entry combo"
        );
    }

    #[test]
    fn confidence_dampening_scales_with_count() {
        let c1 = combo("aaa", 1, 3.0);
        let c2 = combo("bbb", 2, 3.0);
        let c3 = combo("ccc", 3, 3.0);
        let c4 = combo("ddd", 10, 3.0);
        assert!((usage_bonus(&c1) - 1.0).abs() < 1e-9);
        assert!((usage_bonus(&c2) - 2.0).abs() < 1e-9);
        assert!((usage_bonus(&c3) - 3.0).abs() < 1e-9);
        assert!(
            (usage_bonus(&c4) - 3.0).abs() < 1e-9,
            "bonus saturates past count=3"
        );
    }
}
