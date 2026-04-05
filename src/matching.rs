use std::collections::HashMap;

pub struct ScoredItem {
    pub id: i64,
    pub name: String,
    /// Raw match score from tag similarity.
    pub match_score: f64,
    /// Curator preference multiplier (from discovery set).
    pub curator_preference: f64,
    /// Final score = match_score * curator_preference. Used for ranking.
    pub final_score: f64,
    pub matching_tags: String,
}

/// A tag from the user's preference profile, ranked by importance.
#[derive(Debug, Clone)]
pub struct PreferenceTag {
    pub tag: String,
    pub score: f64,
}

/// Compute the user's preference profile as a ranked list of tags.
///
/// Each tag's score is a weighted sum across the ranked reference set items,
/// using the same exponential decay as match scoring:
///   tag_score = Σ (decay^rank × weight_in_item) / Σ decay^rank
///
/// Returns tags sorted by score descending.
pub fn compute_preference_tags(
    ranked_a: &[HashMap<i64, f64>],
    decay: f64,
    tag_names: &HashMap<i64, String>,
) -> Vec<PreferenceTag> {
    let mut tag_scores: HashMap<i64, f64> = HashMap::new();
    let mut weight_sum = 0.0;

    for (rank, a_tags) in ranked_a.iter().enumerate() {
        let rank_weight = decay.powi(rank as i32);
        weight_sum += rank_weight;
        for (&tag_id, &w) in a_tags {
            *tag_scores.entry(tag_id).or_insert(0.0) += rank_weight * w;
        }
    }

    if weight_sum > 0.0 {
        for v in tag_scores.values_mut() {
            *v /= weight_sum;
        }
    }

    let mut result: Vec<PreferenceTag> = tag_scores
        .into_iter()
        .map(|(tag_id, score)| PreferenceTag {
            tag: tag_names
                .get(&tag_id)
                .cloned()
                .unwrap_or_else(|| "?".to_string()),
            score,
        })
        .collect();

    result.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    result
}

pub fn weighted_jaccard(a: &HashMap<i64, f64>, b: &HashMap<i64, f64>) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 0.0;
    }

    let mut numerator = 0.0;
    let mut denominator = 0.0;

    // All tags from A
    for (&tag_id, &wa) in a {
        let wb = b.get(&tag_id).copied().unwrap_or(0.0);
        numerator += wa.min(wb);
        denominator += wa.max(wb);
    }

    // Tags only in B (not in A)
    for (&tag_id, &wb) in b {
        if !a.contains_key(&tag_id) {
            // wa = 0, so min = 0 (already 0), max = wb
            denominator += wb;
        }
    }

    if denominator == 0.0 {
        0.0
    } else {
        numerator / denominator
    }
}

pub fn compute_scores(
    ranked_a: &[HashMap<i64, f64>],
    all_b: &[(i64, String, HashMap<i64, f64>, f64)],
    decay: f64,
    tag_names: &HashMap<i64, String>,
) -> Vec<ScoredItem> {
    let mut results = Vec::new();

    for (id, name, b_tags, curator_pref) in all_b {
        let mut match_score = 0.0;
        let mut weight_sum = 0.0;

        for (rank, a_tags) in ranked_a.iter().enumerate() {
            let rank_weight = decay.powi(rank as i32);
            let sim = weighted_jaccard(a_tags, b_tags);
            match_score += rank_weight * sim;
            weight_sum += rank_weight;
        }

        if weight_sum > 0.0 {
            match_score /= weight_sum;
        }

        let final_score = match_score * curator_pref;

        // Find matching tags
        let all_a_tags: HashMap<i64, f64> = ranked_a
            .iter()
            .flat_map(|a| a.iter().map(|(&k, &v)| (k, v)))
            .fold(HashMap::new(), |mut m, (k, v)| {
                let e = m.entry(k).or_insert(0.0);
                *e = e.max(v);
                m
            });

        let matching: Vec<String> = b_tags
            .iter()
            .filter(|(tag_id, _)| all_a_tags.contains_key(tag_id))
            .map(|(tag_id, weight)| {
                let name = tag_names.get(tag_id).map(|s| s.as_str()).unwrap_or("?");
                format!("{}({:.1})", name, weight)
            })
            .collect();

        results.push(ScoredItem {
            id: *id,
            name: name.clone(),
            match_score,
            curator_preference: *curator_pref,
            final_score,
            matching_tags: matching.join(";"),
        });
    }

    results.sort_by(|a, b| {
        b.final_score
            .partial_cmp(&a.final_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    results
}

pub fn print_csv(results: &[ScoredItem], top_n: Option<usize>) {
    println!("rank,id,name,score,curator_preference,final_score,matching_tags");
    let n = top_n.unwrap_or(results.len());
    for (i, item) in results.iter().take(n).enumerate() {
        let name_escaped = item.name.replace('"', "\"\"");
        println!(
            "{},{},\"{}\",{:.4},{:.4},{:.4},\"{}\"",
            i + 1,
            item.id,
            name_escaped,
            item.match_score,
            item.curator_preference,
            item.final_score,
            item.matching_tags
        );
    }
}
