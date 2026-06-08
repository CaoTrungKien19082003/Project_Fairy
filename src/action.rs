use crate::config::ActionType;
use crate::intent::MatchResult;
use anyhow::Result;
use std::process::Command;

pub fn execute(result: &MatchResult) -> Result<()> {
    match result.action.action_type {
        ActionType::Url => open_url(result.action.target.as_deref().unwrap_or("")),
        ActionType::App => open_app(result.action.target.as_deref().unwrap_or("")),
        ActionType::Inline => run_inline(result),
    }
}

fn run_inline(result: &MatchResult) -> Result<()> {
    match result.action.intent.as_str() {
        "weather" => crate::weather_ui::show(result.location.as_deref()),
        "date"    => crate::date::show(),
        "news"    => crate::news::show(result.news_source.as_deref()),
        other     => anyhow::bail!("Inline intent '{}' chưa được implement", other),
    }
}

fn open_url(url: &str) -> Result<()> {
    let opener = std::env::var("BROWSER").unwrap_or_else(|_| "xdg-open".to_string());
    Command::new(&opener).arg(url).spawn()
        .map_err(|e| anyhow::anyhow!("Không thể mở '{}': {}", url, e))?;
    Ok(())
}

fn open_app(app: &str) -> Result<()> {
    Command::new(app).spawn()
        .map_err(|e| anyhow::anyhow!("Không thể chạy '{}': {}", app, e))?;
    Ok(())
}
