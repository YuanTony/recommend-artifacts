//! # Artifacts
//!
//! A library for recommending museum artifacts using AI-powered semantic tagging.
//!
//! ## Overview
//!
//! Given two sets of museum artifacts, this library uses LLMs to build a shared
//! semantic taxonomy and tag every item against it. When a user ranks their
//! favorites from the **reference set** (well-known artifacts most people
//! can rate), the library instantly recommends the best-matching items from the
//! **discovery set** (relatively lesser-known artifacts to be recommended).
//!
//! ## Usage
//!
//! ```rust,no_run
//! use artifacts::{ingest, match_items, config, MatchResult, CsvInput};
//! use std::path::Path;
//!
//! // Load config (from config.toml — copy config.sample.toml to get started)
//! let config = config::load_config(None).unwrap();
//!
//! // Ingest: import CSVs, fetch content, generate descriptions, build taxonomy, tag items
//! let result = ingest(
//!     Path::new("reference.csv"),
//!     Path::new("discovery.csv"),
//!     Path::new("museum.db"),
//!     &config,
//!     true, // force overwrite
//! ).unwrap();
//!
//! // Match ranked reference items → discovery recommendations
//! let result = match_items(
//!     Path::new("museum.db"),
//!     &[1, 5, 12],  // ranked item IDs from the reference set
//!     Some(5),       // top N results
//!     0.5,           // decay factor
//! ).unwrap();
//!
//! // User's preference profile
//! for pt in &result.preference_tags {
//!     println!("{}: {:.2}", pt.tag, pt.score);
//! }
//!
//! // Recommended discovery set items
//! for r in &result.recommendations {
//!     println!("#{} {} (final: {:.4})", r.rank, r.name, r.final_score);
//! }
//! ```

pub mod config;
pub mod db;
pub mod fetcher;
pub mod llm;
pub mod matching;

use anyhow::{Context, Result};
use reqwest::blocking::Client;
use std::collections::HashMap;
use std::path::Path;

pub use config::Config;
pub use db::{
    CsvRow, DescribedItem, DiscoveryItem, ItemRow, ItemSummary, ReferenceItem, WeightedTag,
};
pub use matching::{PreferenceTag, ScoredItem};

/// Result of a match operation.
#[derive(Debug, Clone)]
pub struct MatchResult {
    /// Ranked list of discovery set items with similarity scores.
    pub recommendations: Vec<Recommendation>,
    /// User's preference profile as ranked tags (derived from their ranked reference set items).
    pub preference_tags: Vec<PreferenceTag>,
}

/// A single recommended item from the discovery set.
#[derive(Debug, Clone)]
pub struct Recommendation {
    pub rank: usize,
    pub id: i64,
    pub name: String,
    /// Raw match score from tag similarity.
    pub match_score: f64,
    /// Curator preference multiplier.
    pub curator_preference: f64,
    /// Final score = match_score * curator_preference. Used for ranking.
    pub final_score: f64,
    pub matching_tags: String,
}

/// Result of the ingest operation.
#[derive(Debug, Clone)]
pub struct IngestResult {
    pub taxonomy: Vec<String>,
    pub items_tagged: usize,
}

/// Load items from a CSV file.
///
/// CSV must have columns: `id` (integer), `name`, and optionally `url`, `picture_url`,
/// `curator_preference` (float, defaults to 1.0 — only used for discovery set items).
pub fn load_csv(path: &Path) -> Result<Vec<CsvRow>> {
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("Failed to read CSV file: {}", path.display()))?;
    parse_csv(&content).with_context(|| format!("Failed to parse CSV: {}", path.display()))
}

/// Parse items from a CSV string.
///
/// CSV must have columns: `id` (integer), `name`, and optionally `url`, `picture_url`,
/// `curator_preference` (float, defaults to 1.0 — only used for discovery set items).
pub fn parse_csv(csv_data: &str) -> Result<Vec<CsvRow>> {
    let mut rdr = csv::Reader::from_reader(csv_data.as_bytes());

    let headers = rdr.headers()?.clone();
    let id_idx = headers
        .iter()
        .position(|h| h.eq_ignore_ascii_case("id"))
        .with_context(|| "CSV missing 'id' column")?;
    let name_idx = headers
        .iter()
        .position(|h| h.eq_ignore_ascii_case("name"))
        .with_context(|| "CSV missing 'name' column")?;
    let url_idx = headers.iter().position(|h| h.eq_ignore_ascii_case("url"));
    let pic_idx = headers
        .iter()
        .position(|h| h.eq_ignore_ascii_case("picture_url"));
    let pref_idx = headers
        .iter()
        .position(|h| h.eq_ignore_ascii_case("curator_preference"));

    let mut items = Vec::new();
    for (row_num, result) in rdr.records().enumerate() {
        let record = result?;
        let id_str = record.get(id_idx).unwrap_or("").trim();
        let id: i64 = id_str.parse().with_context(|| {
            format!(
                "Row {}: 'id' must be integer, got '{}'",
                row_num + 2,
                id_str
            )
        })?;
        let name = record.get(name_idx).unwrap_or("").trim().to_string();
        let url = url_idx
            .and_then(|i| record.get(i))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let picture_url = pic_idx
            .and_then(|i| record.get(i))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let curator_preference = pref_idx
            .and_then(|i| record.get(i))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(|s| s.parse::<f64>())
            .transpose()
            .with_context(|| {
                format!("Row {}: 'curator_preference' must be a number", row_num + 2)
            })?;

        items.push(CsvRow {
            id,
            name,
            url,
            picture_url,
            curator_preference,
        });
    }
    Ok(items)
}

/// CSV data source: either a file path or an in-memory string.
pub enum CsvInput<'a> {
    /// Path to a CSV file on disk.
    File(&'a Path),
    /// Raw CSV content as a string.
    String(&'a str),
}

impl<'a> CsvInput<'a> {
    /// Parse the CSV input into a list of rows.
    pub fn load(&self) -> Result<Vec<CsvRow>> {
        match self {
            CsvInput::File(path) => load_csv(path),
            CsvInput::String(data) => parse_csv(data),
        }
    }
}

impl<'a> From<&'a Path> for CsvInput<'a> {
    fn from(path: &'a Path) -> Self {
        CsvInput::File(path)
    }
}

impl<'a> From<&'a str> for CsvInput<'a> {
    fn from(s: &'a str) -> Self {
        CsvInput::String(s)
    }
}

/// Ingest: import CSVs, fetch content, analyze images, generate descriptions,
/// build taxonomy, and tag all items.
///
/// - `references` — the **reference set**: well-known artifacts users will rank to express preferences.
/// - `discovery` — the **discovery set**: lesser-known artifacts the tool will recommend.
///
/// Accepts file paths or in-memory CSV strings via [`CsvInput`].
pub fn ingest<'a>(
    references: impl Into<CsvInput<'a>>,
    discovery: impl Into<CsvInput<'a>>,
    db_path: &Path,
    config: &Config,
    force: bool,
) -> Result<IngestResult> {
    let warn = |msg: &str| eprintln!("  ⚠ {}", msg);
    ingest_with_callbacks(
        references.into(),
        discovery.into(),
        db_path,
        config,
        force,
        None,
        &warn,
    )
}

/// Ingest with custom progress and warning callbacks.
#[allow(clippy::type_complexity)]
pub fn ingest_with_callbacks(
    references: CsvInput<'_>,
    discovery: CsvInput<'_>,
    db_path: &Path,
    config: &Config,
    force: bool,
    on_progress: Option<&dyn Fn(u64, u64, &str)>,
    on_warning: &dyn Fn(&str),
) -> Result<IngestResult> {
    let client = Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()?;

    // Handle existing DB
    if db_path.exists() {
        if !force {
            anyhow::bail!(
                "Database {} already exists. Use --force to overwrite.",
                db_path.display()
            );
        }
        std::fs::remove_file(db_path)?;
    }

    // Create DB
    let conn = rusqlite::Connection::open(db_path)?;
    db::create_schema(&conn)?;

    // Parse and import CSVs
    let items_ref = references.load()?;
    let items_disc = discovery.load()?;
    db::insert_items(&conn, &items_ref, "reference")?;
    db::insert_items(&conn, &items_disc, "discovery")?;

    // Fetch and extract web page content
    let all_items: Vec<(&str, &Vec<CsvRow>)> =
        vec![("reference", &items_ref), ("discovery", &items_disc)];
    let total_urls: u64 = all_items
        .iter()
        .flat_map(|(_, items)| items.iter())
        .filter(|i| i.url.is_some())
        .count() as u64;

    let mut url_progress: u64 = 0;
    for (table, items) in &all_items {
        for item in items.iter() {
            if let Some(ref url) = item.url {
                if let Some(cb) = &on_progress {
                    cb(url_progress, total_urls, "Extracting web content");
                }
                match fetcher::fetch_page_text(&client, url) {
                    Ok(raw_text) => {
                        match llm::extract_page_content(
                            &client,
                            &config.llm,
                            &config.prompts,
                            &item.name,
                            &raw_text,
                        ) {
                            Ok(extracted) => {
                                db::update_page_text(&conn, table, item.id, &extracted)?;
                            }
                            Err(e) => on_warning(&format!(
                                "Content extraction failed for item {}: {}",
                                item.id, e
                            )),
                        }
                    }
                    Err(e) => {
                        on_warning(&format!("Failed to fetch page for item {}: {}", item.id, e))
                    }
                }
                url_progress += 1;
            }
        }
    }

    // Analyze images
    let total_images: u64 = all_items
        .iter()
        .flat_map(|(_, items)| items.iter())
        .filter(|i| i.picture_url.is_some())
        .count() as u64;

    let mut img_progress: u64 = 0;
    for (table, items) in &all_items {
        for item in items.iter() {
            if let Some(ref pic_url) = item.picture_url {
                if let Some(cb) = &on_progress {
                    cb(img_progress, total_images, "Analyzing images");
                }
                match fetcher::download_image(&client, pic_url) {
                    Ok((bytes, mime)) => {
                        match llm::analyze_image(
                            &client,
                            &config.vision,
                            &bytes,
                            &mime,
                            &config.prompts.image_analysis,
                        ) {
                            Ok(analysis) => {
                                db::update_visual_analysis(&conn, table, item.id, &analysis)?;
                            }
                            Err(e) => {
                                on_warning(&format!("Vision API error for item {}: {}", item.id, e))
                            }
                        }
                    }
                    Err(e) => on_warning(&format!(
                        "Image download failed for item {}: {}",
                        item.id, e
                    )),
                }
                img_progress += 1;
            }
        }
    }

    // Generate descriptions
    let total_items: u64 = all_items.iter().map(|(_, items)| items.len() as u64).sum();
    let mut desc_progress: u64 = 0;
    for (table, items) in &all_items {
        for item in items.iter() {
            if let Some(cb) = &on_progress {
                cb(desc_progress, total_items, "Generating descriptions");
            }
            let db_items = db::get_all_items(&conn, table)?;
            let db_item = db_items.iter().find(|i| i.id == item.id).unwrap();

            match llm::generate_description(
                &client,
                &config.llm,
                &config.prompts,
                &item.name,
                db_item.page_text.as_deref(),
                db_item.visual_analysis.as_deref(),
            ) {
                Ok(desc) => {
                    db::update_description(&conn, table, item.id, &desc)?;
                }
                Err(e) => on_warning(&format!("Description failed for item {}: {}", item.id, e)),
            }
            desc_progress += 1;
        }
    }

    db::insert_metadata(&conn, "vision_model", &config.vision.model)?;
    db::insert_metadata(&conn, "llm_model", &config.llm.model)?;
    db::insert_metadata(&conn, "created_at", &chrono::Utc::now().to_rfc3339())?;

    // Generate taxonomy and tag all items
    let described = db::get_all_described_items(&conn)?;
    if described.is_empty() {
        anyhow::bail!("No items have descriptions — all fetches/descriptions failed.");
    }

    let taxonomy_tags = llm::generate_taxonomy(&client, &config.llm, &config.prompts, &described)?;
    let taxonomy_map = db::insert_taxonomy(&conn, &taxonomy_tags)?;
    let taxonomy_vec: Vec<String> = taxonomy_map.keys().cloned().collect();

    let total = described.len() as u64;
    for (i, item) in described.iter().enumerate() {
        if let Some(cb) = &on_progress {
            cb(i as u64, total, "Tagging items");
        }
        let table = if item.set_name == "A" {
            "reference"
        } else {
            "discovery"
        };
        match llm::tag_item(
            &client,
            &config.llm,
            &config.prompts,
            &item.name,
            &item.description,
            &taxonomy_vec,
        ) {
            Ok(tags) => {
                db::insert_item_tags(&conn, table, item.id, &tags, &taxonomy_map)?;
            }
            Err(e) => on_warning(&format!(
                "Tagging failed for {}-{}: {}",
                item.set_name, item.id, e
            )),
        }
    }

    db::insert_metadata(&conn, "tag_model", &config.llm.model)?;
    db::insert_metadata(&conn, "tagged_at", &chrono::Utc::now().to_rfc3339())?;
    db::insert_metadata(&conn, "taxonomy_size", &taxonomy_tags.len().to_string())?;

    // Generate detail and summary for each item
    for (i, item) in described.iter().enumerate() {
        if let Some(cb) = &on_progress {
            cb(i as u64, total, "Generating details and summaries");
        }
        let table = if item.set_name == "A" {
            "reference"
        } else {
            "discovery"
        };

        let db_items = db::get_all_items(&conn, table)?;
        let db_item = db_items.iter().find(|di| di.id == item.id).unwrap();
        let tags = db::get_item_tags_formatted(&conn, table, item.id)?;

        match llm::generate_detail(
            &client,
            &config.llm,
            &config.prompts,
            &item.name,
            db_item.visual_analysis.as_deref(),
            db_item.page_text.as_deref(),
            &tags,
        ) {
            Ok(detail) => {
                db::update_detail(&conn, table, item.id, &detail)?;
                match llm::generate_summary(
                    &client,
                    &config.llm,
                    &config.prompts,
                    &item.name,
                    &detail,
                ) {
                    Ok(summary) => {
                        db::update_summary(&conn, table, item.id, &summary)?;
                    }
                    Err(e) => on_warning(&format!(
                        "Summary failed for {}-{}: {}",
                        item.set_name, item.id, e
                    )),
                }
            }
            Err(e) => on_warning(&format!(
                "Detail failed for {}-{}: {}",
                item.set_name, item.id, e
            )),
        }
    }

    Ok(IngestResult {
        taxonomy: taxonomy_tags,
        items_tagged: described.len(),
    })
}

/// Match ranked items from the reference set to items in the discovery set.
///
/// Pure local computation using pre-generated tags — no API calls are made.
///
/// - `ranked_ids` — ordered list of reference set item IDs (highest priority first).
///
/// Returns a [`MatchResult`] containing:
/// - `recommendations`: ranked discovery set items with similarity scores
/// - `preference_tags`: the user's preference profile as ranked tags
pub fn match_items(
    db_path: &Path,
    ranked_ids: &[i64],
    top_n: Option<usize>,
    decay: f64,
) -> Result<MatchResult> {
    let conn = rusqlite::Connection::open(db_path)
        .with_context(|| format!("Failed to open database: {}", db_path.display()))?;

    if ranked_ids.is_empty() {
        anyhow::bail!("Ranked list is empty");
    }

    let _names = db::validate_reference_ids(&conn, ranked_ids)?;

    let ranked_tags: Vec<HashMap<i64, f64>> = ranked_ids
        .iter()
        .map(|&id| db::get_item_tag_vec(&conn, "reference", id))
        .collect::<Result<Vec<_>>>()?;

    let all_b = db::get_all_discovery_items_with_tags(&conn)?;
    let tag_names = db::get_all_tag_names(&conn)?;

    let preference_tags = matching::compute_preference_tags(&ranked_tags, decay, &tag_names);
    let scored = matching::compute_scores(&ranked_tags, &all_b, decay, &tag_names);

    let n = top_n.unwrap_or(scored.len());
    let recommendations: Vec<Recommendation> = scored
        .into_iter()
        .take(n)
        .enumerate()
        .map(|(i, s)| Recommendation {
            rank: i + 1,
            id: s.id,
            name: s.name,
            match_score: s.match_score,
            curator_preference: s.curator_preference,
            final_score: s.final_score,
            matching_tags: s.matching_tags,
        })
        .collect();

    Ok(MatchResult {
        recommendations,
        preference_tags,
    })
}

/// List all reference items (id, name, url, picture_url, summary).
pub fn list_reference_items(db_path: &Path) -> Result<Vec<ItemSummary>> {
    let conn = rusqlite::Connection::open(db_path)
        .with_context(|| format!("Failed to open database: {}", db_path.display()))?;
    db::list_reference_items(&conn)
}

/// List all discovery items (id, name, url, picture_url, summary).
pub fn list_discovery_items(db_path: &Path) -> Result<Vec<ItemSummary>> {
    let conn = rusqlite::Connection::open(db_path)
        .with_context(|| format!("Failed to open database: {}", db_path.display()))?;
    db::list_discovery_items(&conn)
}

/// Get a single reference item by ID with all fields.
pub fn get_reference_item(db_path: &Path, id: i64) -> Result<ReferenceItem> {
    let conn = rusqlite::Connection::open(db_path)
        .with_context(|| format!("Failed to open database: {}", db_path.display()))?;
    db::get_reference_item(&conn, id)
}

/// Get a single discovery item by ID with all fields.
pub fn get_discovery_item(db_path: &Path, id: i64) -> Result<DiscoveryItem> {
    let conn = rusqlite::Connection::open(db_path)
        .with_context(|| format!("Failed to open database: {}", db_path.display()))?;
    db::get_discovery_item(&conn, id)
}
