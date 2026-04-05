use anyhow::{Context, Result};
use reqwest::blocking::Client;

const MAX_RAW_TEXT_CHARS: usize = 6000;

/// Fetch a URL and return stripped text content (HTML tags removed)
pub fn fetch_page_text(client: &Client, url: &str) -> Result<String> {
    let resp = client
        .get(url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (compatible; ArtifactsRecommender/0.1)",
        )
        .send()
        .context("HTTP request failed")?;

    let status = resp.status();
    if !status.is_success() {
        anyhow::bail!("HTTP error ({})", status);
    }

    let html = resp.text()?;
    let text = strip_html(&html);
    Ok(truncate(&text, MAX_RAW_TEXT_CHARS))
}

pub fn download_image(client: &Client, url: &str) -> Result<(Vec<u8>, String)> {
    let resp = client
        .get(url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (compatible; ArtifactsRecommender/0.1)",
        )
        .send()
        .context("Image download failed")?;

    let status = resp.status();
    if !status.is_success() {
        anyhow::bail!("Image download error ({})", status);
    }

    let mime = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(';').next().unwrap_or(s).trim().to_string())
        .unwrap_or_else(|| mime_from_url(url));

    let bytes = resp.bytes()?.to_vec();
    Ok((bytes, mime))
}

fn mime_from_url(url: &str) -> String {
    let lower = url.to_lowercase();
    if lower.ends_with(".png") {
        "image/png".to_string()
    } else if lower.ends_with(".webp") {
        "image/webp".to_string()
    } else if lower.ends_with(".gif") {
        "image/gif".to_string()
    } else {
        "image/jpeg".to_string()
    }
}

fn truncate(text: &str, max: usize) -> String {
    if text.len() > max {
        text[..max].to_string()
    } else {
        text.to_string()
    }
}

/// Strip HTML tags, scripts, and styles from HTML content
fn strip_html(html: &str) -> String {
    let mut text = String::new();
    let mut in_tag = false;
    let mut in_script = false;
    let mut in_style = false;
    let lower = html.to_lowercase();
    let chars: Vec<char> = html.chars().collect();
    let lower_chars: Vec<char> = lower.chars().collect();

    let mut i = 0;
    while i < chars.len() {
        // Detect script/style opening tags
        if !in_tag {
            if i + 7 <= lower_chars.len() {
                let s: String = lower_chars[i..i + 7].iter().collect();
                if s == "<script" {
                    in_script = true;
                }
            }
            if i + 6 <= lower_chars.len() {
                let s: String = lower_chars[i..i + 6].iter().collect();
                if s == "<style" {
                    in_style = true;
                }
            }
        }

        if chars[i] == '<' {
            in_tag = true;
            // Detect closing tags
            if i + 9 <= lower_chars.len() {
                let s: String = lower_chars[i..i + 9].iter().collect();
                if s == "</script>" {
                    in_script = false;
                }
            }
            if i + 8 <= lower_chars.len() {
                let s: String = lower_chars[i..i + 8].iter().collect();
                if s == "</style>" {
                    in_style = false;
                }
            }
        } else if chars[i] == '>' {
            in_tag = false;
        } else if !in_tag && !in_script && !in_style {
            text.push(chars[i]);
        }
        i += 1;
    }

    // Clean up excessive whitespace
    let lines: Vec<&str> = text
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    lines.join("\n")
}
