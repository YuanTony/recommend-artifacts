# Artifacts

A Rust library and CLI for recommending museum artifacts using AI-powered semantic tagging.

## Purpose

Given two sets of museum artifacts, this tool uses LLMs to build a shared semantic taxonomy and tag every item against it. When a user ranks their favorites from the **reference set**, the tool instantly recommends the best-matching items from the **discovery set**.

### Two sets, two roles

| | **Reference Set** | **Discovery Set** |
|---|---|---|
| **What** | Well-known artifacts that most people can easily rate | Relatively lesser-known artifacts to be recommended |
| **User's role** | Rank favorites to express preferences | Receive ranked recommendations |
| **Example** | Met Museum highlights | A smaller regional collection |

**Use case:** A curator ranks their favorites from the reference set, and the tool recommends which items from the discovery set would best match those preferences.

## Quick Start

### 1. Install

Prerequisites: Rust toolchain (rustup + cargo), OpenAI API key (or OpenAI-compatible endpoint).

```bash
cargo install --path .
```

Or build from source:

```bash
cargo build --release
# Binary at target/release/artifacts
```

### 2. Create Config File

```bash
cp config.sample.toml config.toml
```

Edit `config.toml` with your API key(s). You need to fill in `[llm]` and `[vision]` sections. Both are OpenAI-compatible endpoints (can point to the same or different providers). The config also includes all LLM prompts — edit them to customize behavior.

### 3. Prepare CSV Files

**reference.csv** (reference set — well-known artifacts users will rank):
```csv
id,name,url,picture_url
1,Golden Burial Mask,https://museum.org/items/burial-mask,https://museum.org/images/mask.jpg
2,Knight's Plate Armor,https://museum.org/items/armor,https://museum.org/images/armor.jpg
```

**discovery.csv** (discovery set — lesser-known artifacts to be recommended):
```csv
id,name,url,picture_url,curator_preference
1,Aztec Jade Mask,https://museum.org/items/jade-mask,https://museum.org/images/jade.jpg,1.2
2,Roman Oil Lamp,https://museum.org/items/oil-lamp,https://museum.org/images/lamp.jpg,0.5
```

**Required columns:** `id` (integer), `name` (string)

**Optional columns:**
- `url` — web page URL with item details
- `picture_url` — direct URL to artifact image
- `curator_preference` (discovery set only) — multiplier on the match score, defaults to 1.0. Values >1.0 boost an item, <1.0 demote it. Can also be edited directly in the SQLite database after import.

### 4. Run

```bash
# Ingest: import, fetch, analyze, describe, build taxonomy, tag (one command)
artifacts ingest reference.csv discovery.csv museum.db

# Match: rank your favorites, get recommendations (instant, no API calls)
artifacts match --db museum.db -r "1,5,3" -n 10
```

**Output:**
```
User preference tags:
  ancient egypt: 0.95
  sculpture: 0.88
  royalty: 0.75
  ...

rank,id,name,match_score,curator_preference,final_score,matching_tags
1,23,Aztec Jade Mask,0.1920,1.2000,0.2304,"funerary art(0.9);decorative art(0.7);cultural heritage(0.8)"
2,15,Persian Silk Carpet,0.1957,1.0000,0.1957,"decorative art(0.9);craftsmanship(0.9);traditional(0.8)"
```

*Preference tags print to stderr, CSV recommendations to stdout.*

## Library Usage

```rust
use artifacts::{ingest, match_items, config};
use std::path::Path;

let config = config::load_config(None)?;

// Ingest: import, fetch, describe, taxonomy, tag — all in one call
let result = ingest(
    Path::new("reference.csv"),
    Path::new("discovery.csv"),
    Path::new("museum.db"),
    &config,
    false,
)?;
println!("Tagged {} items with {} tags", result.items_tagged, result.taxonomy.len());

// Match
let result = match_items(
    Path::new("museum.db"),
    &[1, 5, 12],  // ranked reference set item IDs
    Some(10),
    0.5,
)?;

for rec in &result.recommendations {
    println!("#{} {} (final: {:.4})", rec.rank, rec.name, rec.final_score);
}

// List all reference items (id, name, url, picture_url, summary)
let items = artifacts::list_reference_items(Path::new("museum.db"))?;
for item in &items {
    println!("{}: {} — {}", item.id, item.name, item.summary.as_deref().unwrap_or(""));
}

// List all discovery items
let items = artifacts::list_discovery_items(Path::new("museum.db"))?;
for item in &items {
    println!("{}: {} — {}", item.id, item.name, item.summary.as_deref().unwrap_or(""));
}

// Get a single reference item with all fields
let item = artifacts::get_reference_item(Path::new("museum.db"), 5)?;
println!("{}: {}", item.name, item.detail.as_deref().unwrap_or(""));

// Get a single discovery item with all fields (includes curator_preference)
let item = artifacts::get_discovery_item(Path::new("museum.db"), 101)?;
println!("{} (pref: {}): {}", item.name, item.curator_preference, item.detail.as_deref().unwrap_or(""));
```

### Query API Types

| Struct | Fields | Usage |
|--------|--------|-------|
| `ItemSummary` | `id`, `name`, `url`, `picture_url`, `summary` | Returned by `list_reference_items` / `list_discovery_items` |
| `ReferenceItem` | `id`, `name`, `url`, `picture_url`, `page_text`, `visual_analysis`, `description`, `detail`, `summary` | Returned by `get_reference_item` |
| `DiscoveryItem` | Same as `ReferenceItem` + `curator_preference` | Returned by `get_discovery_item` |

## Config

See `config.sample.toml` for the full annotated config. Summary:

### `[llm]` — Text LLM (required)

```toml
[llm]
api_key = ""
api_base = "https://api.openai.com/v1"
model = "gpt-4o-mini"
```

OpenAI-compatible endpoint for all text operations (content extraction, description, taxonomy, tagging).

### `[vision]` — Image Analysis (required)

```toml
[vision]
api_key = ""
api_base = "https://api.openai.com/v1"
model = "gpt-4o-mini"
```

OpenAI-compatible endpoint for image analysis. Can point to the same or a different provider as `[llm]`.

### `[prompts]` — LLM Prompts (required)

All five prompts must be present. See `config.sample.toml` for the full prompts with placeholders.

| Prompt | Placeholders | Purpose |
|--------|-------------|---------|
| `image_analysis` | *(none)* | Vision API prompt for analyzing artifact images |
| `content_extraction` | `{name}`, `{raw_text}` | Extract content from raw web page text |
| `description` | `{name}`, `{sources}` | Synthesize a final description from available sources |
| `taxonomy` | `{items}` | Generate a shared taxonomy from all descriptions |
| `tagging` | `{taxonomy}`, `{name}`, `{description}` | Tag a single item against the taxonomy |

## CLI Reference

### `ingest`

Import CSVs, fetch web content, analyze images, generate descriptions, build taxonomy, and tag all items.

```bash
artifacts ingest <reference.csv> <discovery.csv> <db> [--config config.toml] [--force]
```

**Positional arguments:**
- `reference.csv` — Reference set CSV
- `discovery.csv` — Discovery set CSV
- `db` — SQLite database file to create

**Options:**
- `--config <PATH>` — Config file (default: `./config.toml` or `~/.config/artifacts/config.toml`)
- `--force` — Overwrite existing database

### `match`

Rank favorites from the reference set, get recommendations from the discovery set.

```bash
artifacts match --db <museum.db> -r <ranked_ids> [-n <N>] [-d <decay>]
```

**Options:**
- `--db <PATH>` — SQLite database file (required)
- `-r, --ranked <IDS>` — Comma-separated reference set item IDs, highest priority first
- `-n, --top-n <N>` — Limit output to top N results (default: all)
- `-d, --decay <FLOAT>` — Rank decay factor 0.0–1.0 (default: 0.5)

**Decay parameter:**

| Rank | decay=1.0 | decay=0.5 | decay=0.0 |
|------|-----------|-----------|-----------|
| #1   | 1.0       | 1.0       | 1.0       |
| #2   | 1.0       | 0.5       | 0.0       |
| #3   | 1.0       | 0.25      | 0.0       |

- `decay = 1.0` → all ranked items matter equally
- `decay = 0.5` → #1 matters 2× as much as #2, 4× as much as #3
- `decay = 0.0` → only #1 matters

## Database Schema

### `reference` (reference set)
```sql
CREATE TABLE reference (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    url TEXT, picture_url TEXT,
    page_text TEXT, visual_analysis TEXT, description TEXT,
    detail TEXT, summary TEXT
);
```

### `discovery` (discovery set)
```sql
CREATE TABLE discovery (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    url TEXT, picture_url TEXT,
    page_text TEXT, visual_analysis TEXT, description TEXT,
    detail TEXT, summary TEXT,
    curator_preference REAL NOT NULL DEFAULT 1.0
);
```

### `taxonomy` / `reference_tags` / `discovery_tags` / `metadata`

See source code for full schema.

## Testing

### Test Data

The `test_data/` directory contains sample datasets:

- **`test_data/reference.csv`** — 20 highlight artifacts from the Metropolitan Museum of Art's Egyptian Art department.
- **`test_data/reference_eastasia.csv`** — 20 famous East Asian art artifacts from major museums across Asia, Europe, and the US.
- **`test_data/discovery.csv`** — 10 famous artifacts from the ancient Near East and Mediterranean world. Includes a `curator_preference` column (all set to 1.0 by default — edit to test boosting/demotion).

### Run the Full Pipeline

**Step 1: Ingest**

```bash
artifacts ingest test_data/reference.csv test_data/discovery.csv test.db --config config.toml
```

This will import CSVs, fetch web pages, analyze images, generate descriptions, build a taxonomy, and tag all items. Takes ~5-8 minutes depending on API response times.

Some warnings are normal:
- `⚠ Failed to fetch page for item X` — some sites block automated requests
- `⚠ Vision API error for item X` — rate limits or API issues
- `⚠ Image download failed for item X` — some image URLs may be unreachable

**Step 2: Match**

```bash
# Prefer royal portraits: King Khafre (5) and Senwosret III (12)
artifacts match --db test.db -r "5,12"

# Prefer animal-themed items: Cat Vessel (2), Hippopotamus (8), Gazelle (19)
artifacts match --db test.db -r "2,8,19"

# Prefer sphinxes and royal sculpture: Hatshepsut (15), Amenhotep III (7)
artifacts match --db test.db -r "15,7"

# Limit to top 5, adjust decay
artifacts match --db test.db -r "5,12" -n 5
artifacts match --db test.db -r "5,12,15" -d 0.3
```

### Testing curator_preference

**Via CSV:** Edit `curator_preference` values in `test_data/discovery.csv`, then re-run ingest with `--force`.

**Via database (after ingest):**

```bash
# Boost Mask of Tutankhamun, demote Dead Sea Scrolls
sqlite3 test.db "UPDATE discovery SET curator_preference = 1.5 WHERE id = 103"
sqlite3 test.db "UPDATE discovery SET curator_preference = 0.3 WHERE id = 106"

# Verify
sqlite3 test.db "SELECT id, name, curator_preference FROM discovery"
```

Then re-run `match` — no need to re-run `ingest`.

### Inspect the Database

```bash
sqlite3 test.db "SELECT id, name, length(description) FROM reference"
sqlite3 test.db "SELECT description FROM reference WHERE id = 5"
sqlite3 test.db "SELECT * FROM taxonomy"
sqlite3 test.db "SELECT t.tag, at.weight FROM reference_tags at JOIN taxonomy t ON t.id = at.tag_id WHERE at.item_id = 5 ORDER BY at.weight DESC"
sqlite3 test.db "SELECT id, name, curator_preference FROM discovery"
```

### Re-running

- **Re-ingest:** Use `--force` to overwrite: `artifacts ingest ... test.db --force`
- **Re-match:** Just run `match` again — no API cost
- **Custom prompts:** Edit `[prompts]` in `config.toml` and re-run `ingest`

## Troubleshooting

| Problem | Solution |
|---------|----------|
| "No config file found" | `cp config.sample.toml config.toml` and fill in API keys |
| All page fetches return 403 | Some sites block bots; descriptions still generated from names and images |
| "Item X not found in set A" | Check that ranked IDs exist in your reference set CSV |
| Empty match results | Make sure `ingest` completed successfully |
| Database locked | Close other SQLite connections before running commands |
