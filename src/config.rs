use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Action {
    pub intent: String,
    pub description: String,
    pub keywords: Vec<String>,
    #[serde(rename = "type")]
    pub action_type: ActionType,
    pub target: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ActionType {
    Url,
    App,
    Inline,
}

#[derive(Debug, Deserialize)]
struct ActionsFile {
    actions: Vec<Action>,
}

// include_str! đọc file lúc compile time và nhúng vào binary.
// Path là relative so với file config.rs (src/../default_actions.toml).
const DEFAULT_CONFIG: &str = include_str!("../default_actions.toml");

pub fn config_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("intent-cli")
        .join("actions.toml")
}

pub fn load_actions() -> Result<Vec<Action>> {
    let path = config_path();

    if !path.exists() {
        create_default_config(&path)?;
    }

    let content = fs::read_to_string(&path)
        .with_context(|| format!("Không đọc được file: {}", path.display()))?;

    let parsed: ActionsFile =
        toml::from_str(&content).with_context(|| "File actions.toml bị lỗi cú pháp")?;

    Ok(parsed.actions)
}

fn create_default_config(path: &PathBuf) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, DEFAULT_CONFIG)?;
    eprintln!("Đã tạo config mặc định tại: {}", path.display());
    Ok(())
}
