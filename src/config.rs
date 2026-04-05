use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Deserialize, Clone)]
pub struct Config {
    /// OpenAI-compatible text LLM endpoint.
    pub llm: LlmConfig,
    /// OpenAI-compatible vision API endpoint.
    pub vision: VisionConfig,
    pub prompts: PromptsConfig,
}

/// OpenAI-compatible text LLM configuration.
#[derive(Deserialize, Clone)]
pub struct LlmConfig {
    pub api_key: String,
    #[serde(default = "default_api_base")]
    pub api_base: String,
    #[serde(default = "default_model")]
    pub model: String,
}

/// OpenAI-compatible vision API configuration.
#[derive(Deserialize, Clone)]
pub struct VisionConfig {
    pub api_key: String,
    #[serde(default = "default_api_base")]
    pub api_base: String,
    #[serde(default = "default_vision_model")]
    pub model: String,
}

fn default_api_base() -> String {
    "https://api.openai.com/v1".to_string()
}

fn default_model() -> String {
    "gpt-4o-mini".to_string()
}

fn default_vision_model() -> String {
    "gpt-4o-mini".to_string()
}

#[derive(Deserialize, Clone)]
pub struct PromptsConfig {
    pub image_analysis: String,
    pub content_extraction: String,
    pub description: String,
    pub taxonomy: String,
    pub tagging: String,
    pub detail: String,
    pub summary: String,
}

pub fn resolve_config_path(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(p) = explicit {
        if p.exists() {
            return Ok(p.to_path_buf());
        }
        anyhow::bail!("Config file not found: {}", p.display());
    }

    let cwd = PathBuf::from("./config.toml");
    if cwd.exists() {
        return Ok(cwd);
    }

    if let Some(home) = dirs_path() {
        let home_config = home.join("config.toml");
        if home_config.exists() {
            return Ok(home_config);
        }
    }

    anyhow::bail!(
        "No config file found. Copy config.sample.toml to config.toml and fill in your API keys."
    )
}

fn dirs_path() -> Option<PathBuf> {
    std::env::var("HOME")
        .ok()
        .map(|h| PathBuf::from(h).join(".config").join("artifacts"))
}

pub fn load_config(explicit_path: Option<&Path>) -> Result<Config> {
    let path = resolve_config_path(explicit_path)?;
    let content = std::fs::read_to_string(&path)
        .with_context(|| format!("Failed to read config: {}", path.display()))?;
    let config: Config = toml::from_str(&content)
        .with_context(|| format!("Failed to parse config: {}", path.display()))?;
    validate(&config)?;
    Ok(config)
}

pub fn validate(config: &Config) -> Result<()> {
    if config.llm.api_key.trim().is_empty() {
        anyhow::bail!("llm.api_key is empty in config file");
    }
    if config.vision.api_key.trim().is_empty() {
        anyhow::bail!("vision.api_key is empty in config file");
    }
    Ok(())
}
