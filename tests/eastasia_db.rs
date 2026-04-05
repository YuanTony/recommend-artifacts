//! Integration tests against the pre-built test.db (Egyptian reference + world discovery).
//! Run with: cargo test --test eastasia_db

use artifacts::{
    get_discovery_item, get_reference_item, list_discovery_items, list_reference_items, match_items,
};
use std::path::Path;

const DB: &str = "test.db";

fn db_path() -> &'static Path {
    let p = Path::new(DB);
    if !p.exists() {
        panic!(
            "test.db not found. Run ingest first:\n  \
             artifacts ingest test_data/reference.csv test_data/discovery.csv test.db --config config.toml"
        );
    }
    p
}

// ── List APIs ──────────────────────────────────────────────

#[test]
fn list_reference_items_returns_all() {
    let items = list_reference_items(db_path()).unwrap();
    assert_eq!(items.len(), 20, "Expected 20 reference items");
}

#[test]
fn list_discovery_items_returns_all() {
    let items = list_discovery_items(db_path()).unwrap();
    assert_eq!(items.len(), 10, "Expected 10 discovery items");
}

#[test]
fn list_items_have_required_fields() {
    let refs = list_reference_items(db_path()).unwrap();
    for item in &refs {
        assert!(
            !item.name.is_empty(),
            "Reference item {} has empty name",
            item.id
        );
        assert!(
            item.summary.is_some(),
            "Reference item {} missing summary",
            item.id
        );
        assert!(item.url.is_some(), "Reference item {} missing url", item.id);
    }

    let discs = list_discovery_items(db_path()).unwrap();
    for item in &discs {
        assert!(
            !item.name.is_empty(),
            "Discovery item {} has empty name",
            item.id
        );
        assert!(
            item.summary.is_some(),
            "Discovery item {} missing summary",
            item.id
        );
        assert!(item.url.is_some(), "Discovery item {} missing url", item.id);
    }
}

#[test]
fn list_items_ordered_by_id() {
    let items = list_reference_items(db_path()).unwrap();
    for w in items.windows(2) {
        assert!(
            w[0].id < w[1].id,
            "Reference items not ordered: {} >= {}",
            w[0].id,
            w[1].id
        );
    }
    let items = list_discovery_items(db_path()).unwrap();
    for w in items.windows(2) {
        assert!(
            w[0].id < w[1].id,
            "Discovery items not ordered: {} >= {}",
            w[0].id,
            w[1].id
        );
    }
}

// ── Get single item APIs ───────────────────────────────────

#[test]
fn get_reference_item_by_id() {
    let item = get_reference_item(db_path(), 5).unwrap();
    assert_eq!(item.id, 5);
    assert!(
        item.name.contains("Khafre"),
        "Unexpected name: {}",
        item.name
    );
    assert!(item.detail.is_some(), "Missing detail");
    assert!(item.summary.is_some(), "Missing summary");
    assert!(item.description.is_some(), "Missing description");
}

#[test]
fn get_discovery_item_by_id() {
    let item = get_discovery_item(db_path(), 103).unwrap();
    assert_eq!(item.id, 103);
    assert!(
        item.name.contains("Tutankhamun"),
        "Unexpected name: {}",
        item.name
    );
    assert!(item.detail.is_some(), "Missing detail");
    assert!(item.summary.is_some(), "Missing summary");
    assert_eq!(item.curator_preference, 1.0);
}

#[test]
fn get_reference_item_not_found() {
    let result = get_reference_item(db_path(), 99999);
    assert!(result.is_err(), "Expected error for nonexistent ID");
}

#[test]
fn get_discovery_item_not_found() {
    let result = get_discovery_item(db_path(), 99999);
    assert!(result.is_err(), "Expected error for nonexistent ID");
}

#[test]
fn get_reference_item_detail_has_substance() {
    let item = get_reference_item(db_path(), 5).unwrap();
    let detail = item.detail.as_deref().unwrap();
    assert!(
        detail.len() > 500,
        "Detail too short: {} chars",
        detail.len()
    );
}

#[test]
fn get_discovery_item_summary_is_concise() {
    let item = get_discovery_item(db_path(), 103).unwrap();
    let summary = item.summary.as_deref().unwrap();
    assert!(
        summary.len() > 100,
        "Summary too short: {} chars",
        summary.len()
    );
    assert!(
        summary.len() < 2000,
        "Summary too long: {} chars",
        summary.len()
    );
}

// ── Match API ──────────────────────────────────────────────

#[test]
fn match_returns_results() {
    let result = match_items(db_path(), &[5, 12], Some(5), 0.5).unwrap();
    assert_eq!(
        result.recommendations.len(),
        5,
        "Expected 5 recommendations"
    );
    assert!(
        !result.preference_tags.is_empty(),
        "Expected preference tags"
    );
}

#[test]
fn match_results_ordered_by_final_score() {
    let result = match_items(db_path(), &[5, 12], None, 0.5).unwrap();
    for w in result.recommendations.windows(2) {
        assert!(
            w[0].final_score >= w[1].final_score,
            "Results not sorted: {} < {} (items {} vs {})",
            w[0].final_score,
            w[1].final_score,
            w[0].id,
            w[1].id
        );
    }
}

#[test]
fn match_ranks_are_sequential() {
    let result = match_items(db_path(), &[5, 12], Some(10), 0.5).unwrap();
    for (i, rec) in result.recommendations.iter().enumerate() {
        assert_eq!(rec.rank, i + 1, "Expected rank {}, got {}", i + 1, rec.rank);
    }
}

#[test]
fn match_royal_portrait_prefers_royal() {
    // Prefer royal portraits: King Khafre (5) and Senwosret III (12)
    let result = match_items(db_path(), &[5, 12], Some(3), 0.5).unwrap();
    let top = &result.recommendations[0];
    assert!(
        top.matching_tags.contains("royal")
            || top.matching_tags.contains("ancient egypt")
            || top.matching_tags.contains("sculpture"),
        "Top result for royal portrait lover should match relevant tags, got: {}",
        top.matching_tags
    );
}

#[test]
fn match_empty_ranked_list_errors() {
    let result = match_items(db_path(), &[], Some(5), 0.5);
    assert!(result.is_err(), "Expected error for empty ranked list");
}

#[test]
fn match_invalid_id_errors() {
    let result = match_items(db_path(), &[99999], Some(5), 0.5);
    assert!(
        result.is_err(),
        "Expected error for nonexistent reference ID"
    );
}

#[test]
fn match_top_n_limits_output() {
    let result_3 = match_items(db_path(), &[5, 12], Some(3), 0.5).unwrap();
    let result_all = match_items(db_path(), &[5, 12], None, 0.5).unwrap();
    assert_eq!(result_3.recommendations.len(), 3);
    assert_eq!(result_all.recommendations.len(), 10);
}

#[test]
fn match_decay_affects_results() {
    let result_decay0 = match_items(db_path(), &[5, 15], Some(5), 0.0).unwrap();
    let result_decay1 = match_items(db_path(), &[5, 15], Some(5), 1.0).unwrap();
    let names_0: Vec<&str> = result_decay0
        .recommendations
        .iter()
        .map(|r| r.name.as_str())
        .collect();
    let names_1: Vec<&str> = result_decay1
        .recommendations
        .iter()
        .map(|r| r.name.as_str())
        .collect();
    assert_ne!(
        names_0, names_1,
        "Different decay values should produce different rankings"
    );
}

// ── Preference tags ────────────────────────────────────────

#[test]
fn preference_tags_for_royal_include_relevant() {
    let result = match_items(db_path(), &[5, 12], Some(1), 0.5).unwrap();
    let tag_names: Vec<&str> = result
        .preference_tags
        .iter()
        .map(|t| t.tag.as_str())
        .collect();
    assert!(
        tag_names.contains(&"ancient egypt")
            || tag_names.contains(&"royal portrait")
            || tag_names.contains(&"king"),
        "Preference tags should include Egypt/royal/king, got: {:?}",
        tag_names
    );
}

#[test]
fn preference_tags_scores_are_valid() {
    let result = match_items(db_path(), &[5, 12], Some(1), 0.5).unwrap();
    for pt in &result.preference_tags {
        assert!(pt.score >= 0.0, "Negative preference score: {}", pt.score);
        assert!(pt.score <= 1.0, "Preference score > 1: {}", pt.score);
    }
}

#[test]
fn preference_tags_sorted_by_score_desc() {
    let result = match_items(db_path(), &[5, 12], Some(1), 0.5).unwrap();
    for w in result.preference_tags.windows(2) {
        assert!(
            w[0].score >= w[1].score,
            "Preference tags not sorted: {} ({}) < {} ({})",
            w[0].tag,
            w[0].score,
            w[1].tag,
            w[1].score
        );
    }
}
