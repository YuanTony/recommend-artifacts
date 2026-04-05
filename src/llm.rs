use anyhow::{Context, Result};
use base64::Engine;
use reqwest::blocking::Client;
use serde::Deserialize;

use crate::config::{LlmConfig, PromptsConfig, VisionConfig};
use crate::db::{DescribedItem, WeightedTag};

#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
struct Choice {
    message: OaiMessage,
}

#[derive(Deserialize)]
struct OaiMessage {
    content: String,
}

/// Call the text LLM (OpenAI-compatible endpoint).
pub fn llm_call(client: &Client, config: &LlmConfig, prompt: &str) -> Result<String> {
    let body = serde_json::json!({
        "model": config.model,
        "messages": [{"role": "user", "content": prompt}],
        "temperature": 0.3,
    });

    let resp = client
        .post(format!("{}/chat/completions", config.api_base))
        .bearer_auth(&config.api_key)
        .json(&body)
        .send()
        .context("LLM API request failed")?;

    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().unwrap_or_default();
        anyhow::bail!(
            "LLM API error ({}): {}",
            status,
            &text[..text.len().min(500)]
        );
    }

    let chat_resp: ChatResponse = resp.json().context("Failed to parse LLM response")?;
    Ok(chat_resp
        .choices
        .first()
        .context("No choices in LLM response")?
        .message
        .content
        .clone())
}

/// Analyze an image using an OpenAI-compatible vision API.
pub fn analyze_image(
    client: &Client,
    config: &VisionConfig,
    image_bytes: &[u8],
    mime_type: &str,
    prompt: &str,
) -> Result<String> {
    let b64 = base64::engine::general_purpose::STANDARD.encode(image_bytes);
    let data_url = format!("data:{};base64,{}", mime_type, b64);

    let body = serde_json::json!({
        "model": config.model,
        "messages": [{
            "role": "user",
            "content": [
                { "type": "text", "text": prompt },
                {
                    "type": "image_url",
                    "image_url": { "url": data_url }
                }
            ]
        }],
        "temperature": 0.3,
        "max_completion_tokens": 1024,
    });

    let resp = client
        .post(format!("{}/chat/completions", config.api_base))
        .bearer_auth(&config.api_key)
        .json(&body)
        .send()
        .context("Vision API request failed")?;

    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().unwrap_or_default();
        anyhow::bail!(
            "Vision API error ({}): {}",
            status,
            &text[..text.len().min(500)]
        );
    }

    let chat_resp: ChatResponse = resp.json().context("Failed to parse Vision response")?;
    Ok(chat_resp
        .choices
        .first()
        .context("No choices in Vision response")?
        .message
        .content
        .clone())
}

pub fn extract_page_content(
    client: &Client,
    config: &LlmConfig,
    prompts: &PromptsConfig,
    name: &str,
    raw_text: &str,
) -> Result<String> {
    let prompt = prompts
        .content_extraction
        .replace("{name}", name)
        .replace("{raw_text}", raw_text);
    llm_call(client, config, &prompt)
}

pub fn generate_description(
    client: &Client,
    config: &LlmConfig,
    prompts: &PromptsConfig,
    name: &str,
    page_text: Option<&str>,
    visual_analysis: Option<&str>,
) -> Result<String> {
    let mut sources = String::new();
    if let Some(text) = page_text {
        sources.push_str(&format!("Web page content:\n{}\n", text));
    }
    if let Some(analysis) = visual_analysis {
        sources.push_str(&format!(
            "Visual analysis of the artifact image:\n{}\n",
            analysis
        ));
    }
    if sources.is_empty() {
        sources.push_str("(No additional sources available — use artifact name only)");
    }

    let prompt = prompts
        .description
        .replace("{name}", name)
        .replace("{sources}", &sources);
    llm_call(client, config, &prompt)
}

pub fn generate_taxonomy(
    client: &Client,
    config: &LlmConfig,
    prompts: &PromptsConfig,
    items: &[DescribedItem],
) -> Result<Vec<String>> {
    let formatted: Vec<String> = items
        .iter()
        .map(|i| {
            let desc_short = if i.description.len() > 500 {
                let mut end = 500;
                while !i.description.is_char_boundary(end) {
                    end -= 1;
                }
                &i.description[..end]
            } else {
                &i.description
            };
            format!("[{}-{}] {}: {}", i.set_name, i.id, i.name, desc_short)
        })
        .collect();

    let prompt = prompts.taxonomy.replace("{items}", &formatted.join("\n"));

    let content = llm_call(client, config, &prompt)?;
    let json_str = extract_json_array(&content);
    let tags: Vec<String> = serde_json::from_str(json_str)
        .with_context(|| format!("Failed to parse taxonomy: {}", json_str))?;

    let tags: Vec<String> = tags
        .into_iter()
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();

    Ok(tags)
}

pub fn tag_item(
    client: &Client,
    config: &LlmConfig,
    prompts: &PromptsConfig,
    name: &str,
    description: &str,
    taxonomy: &[String],
) -> Result<Vec<WeightedTag>> {
    let taxonomy_str = taxonomy
        .iter()
        .map(|t| format!("\"{}\"", t))
        .collect::<Vec<_>>()
        .join(", ");

    let prompt = prompts
        .tagging
        .replace("{taxonomy}", &taxonomy_str)
        .replace("{name}", name)
        .replace("{description}", description);

    let content = llm_call(client, config, &prompt)?;
    let json_str = extract_json_array(&content);
    let tags: Vec<WeightedTag> = serde_json::from_str(json_str)
        .with_context(|| format!("Failed to parse tags: {}", json_str))?;

    let taxonomy_set: std::collections::HashSet<String> =
        taxonomy.iter().map(|t| t.to_lowercase()).collect();
    let filtered: Vec<WeightedTag> = tags
        .into_iter()
        .filter(|t| taxonomy_set.contains(&t.tag.to_lowercase()))
        .collect();

    Ok(filtered)
}

pub fn generate_detail(
    client: &Client,
    config: &LlmConfig,
    prompts: &PromptsConfig,
    name: &str,
    visual_analysis: Option<&str>,
    page_text: Option<&str>,
    tags: &[(String, f64)],
) -> Result<String> {
    let visual = visual_analysis.unwrap_or("(No visual analysis available)");
    let background = page_text.unwrap_or("(No web page content available)");
    let tags_formatted: Vec<String> = tags
        .iter()
        .map(|(tag, weight)| format!("- {} (weight: {:.1})", tag, weight))
        .collect();
    let tags_str = tags_formatted.join("\n");

    let prompt = prompts
        .detail
        .replace("{name}", name)
        .replace("{visual_analysis}", visual)
        .replace("{page_text}", background)
        .replace("{tags}", &tags_str);
    llm_call(client, config, &prompt)
}

pub fn generate_summary(
    client: &Client,
    config: &LlmConfig,
    prompts: &PromptsConfig,
    name: &str,
    detail: &str,
) -> Result<String> {
    let prompt = prompts
        .summary
        .replace("{name}", name)
        .replace("{detail}", detail);
    llm_call(client, config, &prompt)
}

pub fn extract_json_array(text: &str) -> &str {
    if let Some(start) = text.find('[') {
        if let Some(end) = text.rfind(']') {
            return &text[start..=end];
        }
    }
    text
}
