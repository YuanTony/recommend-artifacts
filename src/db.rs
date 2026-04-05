use anyhow::{Context, Result};
use rusqlite::{params, Connection};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct CsvRow {
    pub id: i64,
    pub name: String,
    pub url: Option<String>,
    pub picture_url: Option<String>,
    /// Curator preference multiplier for discovery set items. Defaults to 1.0.
    pub curator_preference: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct ItemRow {
    pub id: i64,
    pub name: String,
    pub url: Option<String>,
    pub picture_url: Option<String>,
    pub page_text: Option<String>,
    pub visual_analysis: Option<String>,
    pub description: Option<String>,
}

/// Summary view of an item (for listing).
#[derive(Debug, Clone)]
pub struct ItemSummary {
    pub id: i64,
    pub name: String,
    pub url: Option<String>,
    pub picture_url: Option<String>,
    pub summary: Option<String>,
}

/// Full view of a reference item.
#[derive(Debug, Clone)]
pub struct ReferenceItem {
    pub id: i64,
    pub name: String,
    pub url: Option<String>,
    pub picture_url: Option<String>,
    pub page_text: Option<String>,
    pub visual_analysis: Option<String>,
    pub description: Option<String>,
    pub detail: Option<String>,
    pub summary: Option<String>,
}

/// Full view of a discovery item.
#[derive(Debug, Clone)]
pub struct DiscoveryItem {
    pub id: i64,
    pub name: String,
    pub url: Option<String>,
    pub picture_url: Option<String>,
    pub page_text: Option<String>,
    pub visual_analysis: Option<String>,
    pub description: Option<String>,
    pub detail: Option<String>,
    pub summary: Option<String>,
    pub curator_preference: f64,
}

#[derive(Debug, Clone)]
pub struct DescribedItem {
    pub set_name: String,
    pub id: i64,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WeightedTag {
    pub tag: String,
    pub weight: f64,
}

pub fn create_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA foreign_keys = ON;

        CREATE TABLE reference (
            id INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            url TEXT,
            picture_url TEXT,
            page_text TEXT,
            visual_analysis TEXT,
            description TEXT,
            detail TEXT,
            summary TEXT
        );

        CREATE TABLE discovery (
            id INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            url TEXT,
            picture_url TEXT,
            page_text TEXT,
            visual_analysis TEXT,
            description TEXT,
            detail TEXT,
            summary TEXT,
            curator_preference REAL NOT NULL DEFAULT 1.0
        );

        CREATE TABLE taxonomy (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            tag TEXT UNIQUE NOT NULL
        );

        CREATE TABLE reference_tags (
            item_id INTEGER NOT NULL REFERENCES reference(id),
            tag_id INTEGER NOT NULL REFERENCES taxonomy(id),
            weight REAL NOT NULL CHECK(weight >= 0.0 AND weight <= 1.0),
            PRIMARY KEY (item_id, tag_id)
        );

        CREATE TABLE discovery_tags (
            item_id INTEGER NOT NULL REFERENCES discovery(id),
            tag_id INTEGER NOT NULL REFERENCES taxonomy(id),
            weight REAL NOT NULL CHECK(weight >= 0.0 AND weight <= 1.0),
            PRIMARY KEY (item_id, tag_id)
        );

        CREATE TABLE metadata (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        ",
    )
    .context("Failed to create schema")?;
    Ok(())
}

pub fn insert_items(conn: &Connection, items: &[CsvRow], table: &str) -> Result<()> {
    if table == "discovery" {
        let sql = "INSERT INTO discovery (id, name, url, picture_url, curator_preference) VALUES (?1, ?2, ?3, ?4, ?5)";
        let mut stmt = conn.prepare(sql)?;
        for item in items {
            let pref = item.curator_preference.unwrap_or(1.0);
            stmt.execute(params![
                item.id,
                item.name,
                item.url,
                item.picture_url,
                pref
            ])?;
        }
    } else {
        let sql = format!(
            "INSERT INTO {} (id, name, url, picture_url) VALUES (?1, ?2, ?3, ?4)",
            table
        );
        let mut stmt = conn.prepare(&sql)?;
        for item in items {
            stmt.execute(params![item.id, item.name, item.url, item.picture_url])?;
        }
    }
    Ok(())
}

pub fn update_page_text(conn: &Connection, table: &str, id: i64, text: &str) -> Result<()> {
    let sql = format!("UPDATE {} SET page_text = ?1 WHERE id = ?2", table);
    conn.execute(&sql, params![text, id])?;
    Ok(())
}

pub fn update_visual_analysis(conn: &Connection, table: &str, id: i64, text: &str) -> Result<()> {
    let sql = format!("UPDATE {} SET visual_analysis = ?1 WHERE id = ?2", table);
    conn.execute(&sql, params![text, id])?;
    Ok(())
}

pub fn update_description(conn: &Connection, table: &str, id: i64, text: &str) -> Result<()> {
    let sql = format!("UPDATE {} SET description = ?1 WHERE id = ?2", table);
    conn.execute(&sql, params![text, id])?;
    Ok(())
}

pub fn get_all_items(conn: &Connection, table: &str) -> Result<Vec<ItemRow>> {
    let sql = format!(
        "SELECT id, name, url, picture_url, page_text, visual_analysis, description FROM {}",
        table
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map([], |row| {
            Ok(ItemRow {
                id: row.get(0)?,
                name: row.get(1)?,
                url: row.get(2)?,
                picture_url: row.get(3)?,
                page_text: row.get(4)?,
                visual_analysis: row.get(5)?,
                description: row.get(6)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn get_all_described_items(conn: &Connection) -> Result<Vec<DescribedItem>> {
    let mut items = Vec::new();
    for (table, set_name) in [("reference", "A"), ("discovery", "B")] {
        let sql = format!(
            "SELECT id, name, description FROM {} WHERE description IS NOT NULL",
            table
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], |row| {
            Ok(DescribedItem {
                set_name: set_name.to_string(),
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
            })
        })?;
        for row in rows {
            items.push(row?);
        }
    }
    Ok(items)
}

pub fn clear_taxonomy(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "DELETE FROM reference_tags; DELETE FROM discovery_tags; DELETE FROM taxonomy;",
    )?;
    Ok(())
}

pub fn insert_taxonomy(conn: &Connection, tags: &[String]) -> Result<HashMap<String, i64>> {
    let mut map = HashMap::new();
    let mut stmt = conn.prepare("INSERT INTO taxonomy (tag) VALUES (?1)")?;
    for tag in tags {
        let normalized = tag.trim().to_lowercase();
        if normalized.is_empty() || map.contains_key(&normalized) {
            continue;
        }
        stmt.execute(params![normalized])?;
        let id = conn.last_insert_rowid();
        map.insert(normalized, id);
    }
    Ok(map)
}

pub fn insert_item_tags(
    conn: &Connection,
    table: &str,
    item_id: i64,
    tags: &[WeightedTag],
    taxonomy: &HashMap<String, i64>,
) -> Result<()> {
    let tags_table = format!("{}_tags", table);
    let sql = format!(
        "INSERT OR REPLACE INTO {} (item_id, tag_id, weight) VALUES (?1, ?2, ?3)",
        tags_table
    );
    let mut stmt = conn.prepare(&sql)?;
    for wt in tags {
        let normalized = wt.tag.trim().to_lowercase();
        if let Some(&tag_id) = taxonomy.get(&normalized) {
            let weight = wt.weight.clamp(0.0, 1.0);
            stmt.execute(params![item_id, tag_id, weight])?;
        }
    }
    Ok(())
}

pub fn get_item_tag_vec(conn: &Connection, table: &str, item_id: i64) -> Result<HashMap<i64, f64>> {
    let tags_table = format!("{}_tags", table);
    let sql = format!(
        "SELECT tag_id, weight FROM {} WHERE item_id = ?1",
        tags_table
    );
    let mut stmt = conn.prepare(&sql)?;
    let map = stmt
        .query_map(params![item_id], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?))
        })?
        .collect::<std::result::Result<HashMap<_, _>, _>>()?;
    Ok(map)
}

/// Get all discovery set items with their tag vectors and curator preference.
pub fn get_all_discovery_items_with_tags(
    conn: &Connection,
) -> Result<Vec<(i64, String, HashMap<i64, f64>, f64)>> {
    #![allow(clippy::type_complexity)]
    let mut stmt = conn.prepare("SELECT id, name, curator_preference FROM discovery")?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, f64>(2)?,
            ))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    let mut result = Vec::new();
    for (id, name, curator_pref) in rows {
        let tags = get_item_tag_vec(conn, "discovery", id)?;
        result.push((id, name, tags, curator_pref));
    }
    Ok(result)
}

/// Validate that the given IDs exist in the reference set.
pub fn validate_reference_ids(conn: &Connection, ids: &[i64]) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for &id in ids {
        let name: String = conn
            .query_row(
                "SELECT name FROM reference WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .with_context(|| format!("Item {} not found in references", id))?;
        names.push(name);
    }
    Ok(names)
}

pub fn get_tag_names(conn: &Connection, tag_ids: &[i64]) -> Result<HashMap<i64, String>> {
    let mut map = HashMap::new();
    let mut stmt = conn.prepare("SELECT id, tag FROM taxonomy WHERE id = ?1")?;
    for &id in tag_ids {
        if let Ok(tag) = stmt.query_row(params![id], |row| row.get::<_, String>(1)) {
            map.insert(id, tag);
        }
    }
    Ok(map)
}

pub fn get_all_tag_names(conn: &Connection) -> Result<HashMap<i64, String>> {
    let mut stmt = conn.prepare("SELECT id, tag FROM taxonomy")?;
    let map = stmt
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<std::result::Result<HashMap<_, _>, _>>()?;
    Ok(map)
}

/// List all reference items (id, name, url, picture_url, summary).
pub fn list_reference_items(conn: &Connection) -> Result<Vec<ItemSummary>> {
    let mut stmt =
        conn.prepare("SELECT id, name, url, picture_url, summary FROM reference ORDER BY id")?;
    let rows = stmt
        .query_map([], |row| {
            Ok(ItemSummary {
                id: row.get(0)?,
                name: row.get(1)?,
                url: row.get(2)?,
                picture_url: row.get(3)?,
                summary: row.get(4)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// List all discovery items (id, name, url, picture_url, summary).
pub fn list_discovery_items(conn: &Connection) -> Result<Vec<ItemSummary>> {
    let mut stmt =
        conn.prepare("SELECT id, name, url, picture_url, summary FROM discovery ORDER BY id")?;
    let rows = stmt
        .query_map([], |row| {
            Ok(ItemSummary {
                id: row.get(0)?,
                name: row.get(1)?,
                url: row.get(2)?,
                picture_url: row.get(3)?,
                summary: row.get(4)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Get a single reference item by ID with all fields.
pub fn get_reference_item(conn: &Connection, id: i64) -> Result<ReferenceItem> {
    conn.query_row(
        "SELECT id, name, url, picture_url, page_text, visual_analysis, description, detail, summary FROM reference WHERE id = ?1",
        params![id],
        |row| {
            Ok(ReferenceItem {
                id: row.get(0)?,
                name: row.get(1)?,
                url: row.get(2)?,
                picture_url: row.get(3)?,
                page_text: row.get(4)?,
                visual_analysis: row.get(5)?,
                description: row.get(6)?,
                detail: row.get(7)?,
                summary: row.get(8)?,
            })
        },
    )
    .with_context(|| format!("Reference item {} not found", id))
}

/// Get a single discovery item by ID with all fields.
pub fn get_discovery_item(conn: &Connection, id: i64) -> Result<DiscoveryItem> {
    conn.query_row(
        "SELECT id, name, url, picture_url, page_text, visual_analysis, description, detail, summary, curator_preference FROM discovery WHERE id = ?1",
        params![id],
        |row| {
            Ok(DiscoveryItem {
                id: row.get(0)?,
                name: row.get(1)?,
                url: row.get(2)?,
                picture_url: row.get(3)?,
                page_text: row.get(4)?,
                visual_analysis: row.get(5)?,
                description: row.get(6)?,
                detail: row.get(7)?,
                summary: row.get(8)?,
                curator_preference: row.get(9)?,
            })
        },
    )
    .with_context(|| format!("Discovery item {} not found", id))
}

pub fn update_detail(conn: &Connection, table: &str, id: i64, text: &str) -> Result<()> {
    let sql = format!("UPDATE {} SET detail = ?1 WHERE id = ?2", table);
    conn.execute(&sql, params![text, id])?;
    Ok(())
}

pub fn update_summary(conn: &Connection, table: &str, id: i64, text: &str) -> Result<()> {
    let sql = format!("UPDATE {} SET summary = ?1 WHERE id = ?2", table);
    conn.execute(&sql, params![text, id])?;
    Ok(())
}

/// Get an item's assigned tags as formatted strings (tag: weight).
pub fn get_item_tags_formatted(
    conn: &Connection,
    table: &str,
    item_id: i64,
) -> Result<Vec<(String, f64)>> {
    let tags_table = format!("{}_tags", table);
    let sql = format!(
        "SELECT t.tag, tt.weight FROM {} tt JOIN taxonomy t ON t.id = tt.tag_id WHERE tt.item_id = ?1 ORDER BY tt.weight DESC",
        tags_table
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(params![item_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn insert_metadata(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO metadata (key, value) VALUES (?1, ?2)",
        params![key, value],
    )?;
    Ok(())
}
