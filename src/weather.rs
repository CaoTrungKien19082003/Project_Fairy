use anyhow::{Context, Result};
use colored::Colorize;
use serde::Deserialize;
use std::process::Command;

// ─── Structs map với JSON từ wttr.in ─────────────────────────────────────────

#[derive(Deserialize)]
struct WttrResponse {
    current_condition: Vec<CurrentCondition>,
    weather: Vec<DayWeather>,
    nearest_area: Vec<NearestArea>,
}

#[derive(Deserialize)]
struct CurrentCondition {
    #[serde(rename = "FeelsLikeC")]
    feels_like_c: String,
    humidity: String,
    #[serde(rename = "temp_C")]
    temp_c: String,
    #[serde(rename = "uvIndex")]
    uv_index: String,
    #[serde(rename = "windspeedKmph")]
    windspeed_kmph: String,
    #[serde(rename = "winddir16Point")]
    wind_dir: String,
    #[serde(rename = "weatherDesc")]
    weather_desc: Vec<LangValue>,
}

#[derive(Deserialize)]
struct DayWeather {
    date: String,
    #[serde(rename = "maxtempC")]
    max_temp_c: String,
    #[serde(rename = "mintempC")]
    min_temp_c: String,
    hourly: Vec<HourlyWeather>,
}

#[derive(Deserialize)]
struct HourlyWeather {
    #[serde(rename = "weatherDesc")]
    weather_desc: Vec<LangValue>,
    #[serde(rename = "precipMM")]
    precip_mm: String,
    time: String,
}

#[derive(Deserialize)]
struct NearestArea {
    #[serde(rename = "areaName")]
    area_name: Vec<LangValue>,
    country: Vec<LangValue>,
}

#[derive(Deserialize)]
struct LangValue {
    value: String,
}

// ─── HTTP via curl subprocess ─────────────────────────────────────────────────

fn fetch(url: &str) -> Result<String> {
    let output = Command::new("curl")
        .args(["-s", "--max-time", "10", url])
        .output()
        .context("Không tìm thấy lệnh 'curl'. Hãy cài: sudo pacman -S curl")?;

    if !output.status.success() {
        anyhow::bail!("curl thất bại khi fetch: {}", url);
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

// ─── Entry point ─────────────────────────────────────────────────────────────

pub fn show(location: Option<&str>) -> Result<()> {
    let city = match location {
        Some(loc) => loc.to_string(),
        None => detect_city_from_ip()?,
    };

    let encoded = urlencoding::encode(&city).to_string();
    let url = format!("https://wttr.in/{}?format=j1", encoded);
    let body = fetch(&url)?;
    let resp: WttrResponse = serde_json::from_str(&body)
        .context("Không parse được dữ liệu thời tiết")?;

    print_weather(&resp)?;
    Ok(())
}

fn detect_city_from_ip() -> Result<String> {
    let city = fetch("https://ipapi.co/city/")?;
    Ok(city.trim().to_string())
}

// ─── Render ra terminal ───────────────────────────────────────────────────────

fn print_weather(resp: &WttrResponse) -> Result<()> {
    let current = &resp.current_condition[0];
    let area = &resp.nearest_area[0];
    let location_name = format!("{}, {}", area.area_name[0].value, area.country[0].value);
    let desc = &current.weather_desc[0].value;
    let icon = weather_icon(desc);

    println!();
    println!("  {} {}", "📍".dimmed(), location_name.bold());
    println!("  {} {}°C  {}", icon, current.temp_c.yellow().bold(), desc.dimmed());
    println!();
    println!(
        "  {}  {}°C    {}  {}%    {}  {} km/h {}    {}  {}",
        "Cảm giác:".dimmed(), current.feels_like_c.cyan(),
        "Độ ẩm:".dimmed(), current.humidity.cyan(),
        "Gió:".dimmed(), current.windspeed_kmph.cyan(), current.wind_dir.dimmed(),
        "UV:".dimmed(), uv_label(&current.uv_index).cyan(),
    );
    println!();
    println!("  {}", "─────────────────────────────────────────".dimmed());
    println!("  {}", "Dự báo 3 ngày:".bold());
    println!();

    for day in resp.weather.iter().take(3) {
        let date_label = format_date_label(&day.date);
        println!(
            "  {}  {} ↑{}°C ↓{}°C",
            date_label.bold().cyan(),
            day_summary_icon(&day.hourly),
            day.max_temp_c.yellow(),
            day.min_temp_c.blue(),
        );
        for slot in pick_time_slots(&day.hourly) {
            let time_label = format_time_slot(&slot.time);
            let rain = if slot.precip_mm.parse::<f32>().unwrap_or(0.0) > 0.0 {
                format!(" 🌧 {}mm", slot.precip_mm).dimmed().to_string()
            } else {
                String::new()
            };
            println!(
                "    {} {}  {}{}",
                time_label.dimmed(),
                weather_icon(&slot.weather_desc[0].value),
                slot.weather_desc[0].value.dimmed(),
                rain,
            );
        }
        println!();
    }
    Ok(())
}

// ─── Helpers ─────────────────────────────────────────────────────────────────

fn weather_icon(desc: &str) -> &'static str {
    let d = desc.to_lowercase();
    if d.contains("thunder")                              { "⛈" }
    else if d.contains("heavy rain") || d.contains("torrential") { "🌧" }
    else if d.contains("rain") || d.contains("drizzle")  { "🌦" }
    else if d.contains("snow") || d.contains("blizzard") { "❄️" }
    else if d.contains("fog") || d.contains("mist") || d.contains("haze") { "🌫" }
    else if d.contains("overcast")                        { "☁️" }
    else if d.contains("cloud") || d.contains("partly")  { "⛅" }
    else if d.contains("sunny") || d.contains("clear")   { "☀️" }
    else                                                  { "🌡" }
}

fn uv_label(uv: &str) -> String {
    match uv.parse::<u32>().unwrap_or(0) {
        0..=2  => format!("{} (thấp)", uv),
        3..=5  => format!("{} (trung bình)", uv),
        6..=7  => format!("{} (cao)", uv),
        8..=10 => format!("{} (rất cao)", uv),
        _      => format!("{} (cực cao)", uv),
    }
}

fn format_date_label(date: &str) -> String {
    use chrono::NaiveDate;
    if let Ok(d) = NaiveDate::parse_from_str(date, "%Y-%m-%d") {
        let weekday = match d.format("%a").to_string().as_str() {
            "Mon" => "Thứ Hai",
            "Tue" => "Thứ Ba",
            "Wed" => "Thứ Tư",
            "Thu" => "Thứ Năm",
            "Fri" => "Thứ Sáu",
            "Sat" => "Thứ Bảy",
            "Sun" => "Chủ Nhật",
            _     => "---",
        };
        format!("{} {}", weekday, d.format("%d/%m"))
    } else {
        date.to_string()
    }
}

fn pick_time_slots(hourly: &[HourlyWeather]) -> Vec<&HourlyWeather> {
    ["800", "1400", "2000"].iter()
        .filter_map(|t| hourly.iter().find(|h| h.time == *t))
        .collect()
}

fn format_time_slot(time: &str) -> &'static str {
    match time {
        "800"  => "Sáng  ",
        "1400" => "Chiều ",
        "2000" => "Tối   ",
        _      => "      ",
    }
}

fn day_summary_icon(hourly: &[HourlyWeather]) -> &'static str {
    hourly.iter()
        .find(|h| h.time == "1200" || h.time == "1400")
        .map(|h| weather_icon(&h.weather_desc[0].value))
        .unwrap_or("🌡")
}
