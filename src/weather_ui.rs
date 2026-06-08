use anyhow::Result;
use chrono::{Datelike, Local, NaiveDate, Timelike};
use crossterm::{
    event::{self, Event, KeyCode},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Terminal,
};
use serde::Deserialize;
use std::io;
use std::process::Command;

// ─── Open-Meteo structs ───────────────────────────────────────────────────────

#[derive(Deserialize)]
struct GeoResponse {
    results: Option<Vec<GeoResult>>,
}

#[derive(Deserialize)]
struct GeoResult {
    name: String,
    country: String,
    latitude: f64,
    longitude: f64,
}

#[derive(Deserialize)]
struct WeatherResponse {
    current: CurrentWeather,
    hourly: HourlyWeather,
    daily: DailyWeather,
}

#[derive(Deserialize)]
struct CurrentWeather {
    temperature_2m: f64,
    apparent_temperature: f64,
    relative_humidity_2m: f64,
    wind_speed_10m: f64,
    wind_direction_10m: f64,
    weather_code: u32,
    cloud_cover: f64,
    precipitation: f64,
}

#[derive(Deserialize)]
struct HourlyWeather {
    time: Vec<String>,
    temperature_2m: Vec<f64>,
    weather_code: Vec<u32>,
    precipitation_probability: Vec<f64>,
}

#[derive(Deserialize)]
struct DailyWeather {
    time: Vec<String>,
    temperature_2m_max: Vec<f64>,
    temperature_2m_min: Vec<f64>,
    weather_code: Vec<u32>,
    sunrise: Vec<String>,
    sunset: Vec<String>,
}

// ─── HTTP ─────────────────────────────────────────────────────────────────────

fn fetch(url: &str) -> Result<String> {
    let output = Command::new("curl")
        .args(["-s", "--max-time", "10", url])
        .output()?;
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

// ─── Geolocation ─────────────────────────────────────────────────────────────

fn detect_location_from_ip() -> Result<(String, f64, f64)> {
    let lat: f64 = fetch("https://ipapi.co/latitude/")?.trim().parse()?;
    let lon: f64 = fetch("https://ipapi.co/longitude/")?.trim().parse()?;
    let city = fetch("https://ipapi.co/city/")?.trim().to_string();
    Ok((city, lat, lon))
}

fn geocode(location: &str) -> Result<(String, f64, f64)> {
    let encoded = urlencoding::encode(location);
    let url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=en",
        encoded
    );
    let body = fetch(&url)?;
    let resp: GeoResponse = serde_json::from_str(&body)?;
    let result = resp
        .results
        .and_then(|r| r.into_iter().next())
        .ok_or_else(|| anyhow::anyhow!("Không tìm thấy địa điểm: {}", location))?;
    Ok((
        format!("{}, {}", result.name, result.country),
        result.latitude,
        result.longitude,
    ))
}

// ─── Fetch weather ────────────────────────────────────────────────────────────

fn fetch_weather(lat: f64, lon: f64) -> Result<WeatherResponse> {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?\
         latitude={}&longitude={}\
         &current=temperature_2m,apparent_temperature,relative_humidity_2m,\
         wind_speed_10m,wind_direction_10m,weather_code,cloud_cover,precipitation\
         &hourly=temperature_2m,weather_code,precipitation_probability\
         &daily=temperature_2m_max,temperature_2m_min,weather_code,sunrise,sunset\
         &timezone=auto&forecast_days=4",
        lat, lon
    );
    let body = fetch(&url)?;
    Ok(serde_json::from_str(&body)?)
}

// ─── Entry point ──────────────────────────────────────────────────────────────

pub fn show(location: Option<&str>) -> Result<()> {
    let (city_name, lat, lon) = match location {
        Some(loc) => geocode(loc)?,
        None => detect_location_from_ip()?,
    };
    let weather = fetch_weather(lat, lon)?;

    // Tất cả fetch phải xong trước khi vào raw mode
    eprintln!("Đang tải thời tiết...");

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    loop {
        terminal.draw(|f| render(f, &city_name, &weather))?;
        if let Event::Key(key) = event::read()? {
            if key.code == KeyCode::Char('q') || key.code == KeyCode::Esc {
                break;
            }
        }
    }

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    Ok(())
}

// ─── Root render ──────────────────────────────────────────────────────────────

fn render(f: &mut ratatui::Frame, city: &str, w: &WeatherResponse) {
    let area = f.size();

    let main_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(0), Constraint::Length(1)])
        .split(area);

    let hint = Paragraph::new("  q / Esc — quay lại fairy")
        .style(Style::default().fg(Color::DarkGray));
    f.render_widget(hint, main_layout[1]);

    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(13), // current: art + stats
            Constraint::Length(6),  // hourly
            Constraint::Min(0),     // daily
        ])
        .split(main_layout[0]);

    render_current(f, sections[0], city, w);
    render_hourly(f, sections[1], w);
    render_daily(f, sections[2], w);
}

// ─── Current weather ──────────────────────────────────────────────────────────

fn render_current(f: &mut ratatui::Frame, area: Rect, city: &str, w: &WeatherResponse) {
    let c = &w.current;

    // Chia ngang: art 3/5 bên trái | stats 2/5 bên phải
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Ratio(3, 5), Constraint::Ratio(2, 5)])
        .split(area);

    // ── ASCII art — canh giữa trong cột trái ──
    let art = weather_art(c.weather_code, c.cloud_cover);
    let art_width = 25u16;
    let col_width = cols[0].width;
    let padding = col_width.saturating_sub(art_width) / 2;
    let padded_art: Vec<Line> = art
        .into_iter()
        .map(|line| {
            let pad = " ".repeat(padding as usize);
            let mut spans = vec![Span::raw(pad)];
            spans.extend(line.spans);
            Line::from(spans)
        })
        .collect();
    f.render_widget(Paragraph::new(padded_art), cols[0]);

    // ── Stats ──
    let now = Local::now();
    let weekday = weekday_vn(now.weekday());
    let date_str = now.format("%d/%m/%Y").to_string();
    let wind_dir = wind_direction(c.wind_direction_10m);
    let sunrise = time_only(&w.daily.sunrise[0]);
    let sunset = time_only(&w.daily.sunset[0]);

    let temp_col = temp_color(c.temperature_2m);

    let lines = vec![
        Line::from(vec![
            Span::styled(
                format!("📍 {}  ", city),
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{}, {}", weekday, date_str),
                Style::default().fg(Color::DarkGray),
            ),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled(
                format!("{}°C", c.temperature_2m.round() as i32),
                Style::default()
                    .fg(temp_col)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("  cảm giác {}°C", c.apparent_temperature.round() as i32),
                Style::default().fg(Color::Gray),
            ),
        ]),
        Line::from(Span::styled(
            weather_desc(c.weather_code),
            Style::default().fg(Color::Cyan),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled("💧 ", Style::default()),
            Span::styled(
                format!("{}%  ", c.relative_humidity_2m as u32),
                Style::default().fg(Color::Blue),
            ),
            Span::styled("💨 ", Style::default()),
            Span::styled(
                format!("{} {} km/h  ", wind_dir, c.wind_speed_10m.round() as u32),
                Style::default().fg(Color::Green),
            ),
            Span::styled("☁  ", Style::default()),
            Span::styled(
                format!("{}%", c.cloud_cover as u32),
                Style::default().fg(Color::Gray),
            ),
        ]),
        Line::from(vec![
            Span::styled("🌅 ", Style::default()),
            Span::styled(
                format!("{}  ", sunrise),
                Style::default().fg(Color::Yellow),
            ),
            Span::styled("🌇 ", Style::default()),
            Span::styled(sunset, Style::default().fg(Color::LightRed)),
        ]),
        Line::from(vec![
            Span::styled("🌧 ", Style::default()),
            Span::styled(
                format!("{}mm", c.precipitation),
                Style::default().fg(Color::LightBlue),
            ),
        ]),
    ];

    f.render_widget(Paragraph::new(lines), cols[1]);
}

// ─── Hourly ───────────────────────────────────────────────────────────────────

fn render_hourly(f: &mut ratatui::Frame, area: Rect, w: &WeatherResponse) {
    let w = &w.hourly;
    let now = Local::now();
    let current_hour = now.hour() as usize;
    let today = now.format("%Y-%m-%d").to_string();
    let tomorrow = (now + chrono::Duration::days(1))
        .format("%Y-%m-%d")
        .to_string();

    let slots: Vec<(String, f64, u32, f64)> = w
        .time
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            let is_today = t.starts_with(&today);
            let is_tomorrow = t.starts_with(&tomorrow);
            if let Some(h) = parse_hour(t) {
                if is_today && h > current_hour {
                    return true;
                }
                if is_tomorrow && h <= (current_hour + 12) % 24 {
                    return true;
                }
            }
            false
        })
        .take(12)
        .map(|(i, t)| {
            (
                time_only(t),
                w.temperature_2m[i],
                w.weather_code[i],
                w.precipitation_probability[i],
            )
        })
        .collect();

    let block = Block::default().borders(Borders::TOP).title(Span::styled(
        " Theo giờ ",
        Style::default()
            .fg(Color::Yellow)
            .add_modifier(Modifier::BOLD),
    ));
    let inner = block.inner(area);
    f.render_widget(block, area);

    if slots.is_empty() {
        return;
    }

    let n = slots.len().min(12);
    let constraints: Vec<Constraint> = (0..n)
        .map(|_| Constraint::Ratio(1, n as u32))
        .collect();
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(constraints)
        .split(inner);

    for (i, (time, temp, code, precip)) in slots.iter().take(n).enumerate() {
        let rain_str = if *precip > 10.0 {
            format!("{}%", *precip as u32)
        } else {
            String::new()
        };
        let lines = vec![
            Line::from(Span::styled(
                time.clone(),
                Style::default().fg(Color::DarkGray),
            )),
            Line::from(Span::raw(weather_icon(*code))),
            Line::from(Span::styled(
                format!("{}°", temp.round() as i32),
                Style::default().fg(temp_color(*temp)),
            )),
            Line::from(Span::styled(
                rain_str,
                Style::default().fg(Color::LightBlue),
            )),
        ];
        f.render_widget(Paragraph::new(lines), cols[i]);
    }
}

// ─── Daily ────────────────────────────────────────────────────────────────────

fn render_daily(f: &mut ratatui::Frame, area: Rect, w: &WeatherResponse) {
    let block = Block::default().borders(Borders::TOP).title(Span::styled(
        " 3 ngày tới ",
        Style::default()
            .fg(Color::Yellow)
            .add_modifier(Modifier::BOLD),
    ));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let days: Vec<_> = w
        .daily
        .time
        .iter()
        .enumerate()
        .skip(1)
        .take(3)
        .collect();
    if days.is_empty() {
        return;
    }

    let row_constraints: Vec<Constraint> =
        days.iter().map(|_| Constraint::Ratio(1, 3)).collect();
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints(row_constraints)
        .split(inner);

    for (row_idx, (day_idx, date)) in days.iter().enumerate() {
        let max_t = w.daily.temperature_2m_max[*day_idx];
        let min_t = w.daily.temperature_2m_min[*day_idx];
        let code = w.daily.weather_code[*day_idx];
        let day_label = date_to_weekday(date);

        let col_constraints = vec![
            Constraint::Length(14),
            Constraint::Ratio(1, 4),
            Constraint::Ratio(1, 4),
            Constraint::Ratio(1, 4),
            Constraint::Ratio(1, 4),
        ];
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints(col_constraints)
            .split(rows[row_idx]);

        // Label + icon + nhiệt độ min/max
        let label_lines = vec![
            Line::from(Span::styled(
                day_label,
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::raw(weather_icon(code))),
            Line::from(vec![
                Span::styled(
                    format!("↑{}°", max_t.round() as i32),
                    Style::default().fg(Color::Yellow),
                ),
                Span::raw(" "),
                Span::styled(
                    format!("↓{}°", min_t.round() as i32),
                    Style::default().fg(Color::Blue),
                ),
            ]),
        ];
        f.render_widget(Paragraph::new(label_lines), cols[0]);

        // 4 time slots: Sáng 6h, Trưa 12h, Chiều 18h, Tối 0h
        let slot_labels = ["Sáng", "Trưa", "Chiều", "Tối"];
        let target_hours = [6usize, 12, 18, 0];

        for (slot_i, (&target_h, &label)) in
            target_hours.iter().zip(slot_labels.iter()).enumerate()
        {
            let hourly_idx = w.hourly.time.iter().position(|t| {
                t.starts_with(date.as_str()) && parse_hour(t) == Some(target_h)
            });

            let (icon, temp_str) = match hourly_idx {
                Some(i) => (
                    weather_icon(w.hourly.weather_code[i]),
                    format!("{}°", w.hourly.temperature_2m[i].round() as i32),
                ),
                None => ("  ", "--°".to_string()),
            };

            let slot_lines = vec![
                Line::from(Span::styled(
                    label,
                    Style::default().fg(Color::DarkGray),
                )),
                Line::from(Span::raw(icon)),
                Line::from(Span::styled(temp_str, Style::default().fg(Color::White))),
            ];
            f.render_widget(Paragraph::new(slot_lines), cols[slot_i + 1]);
        }
    }
}

// ─── ASCII art ────────────────────────────────────────────────────────────────

fn weather_art(code: u32, cloud_cover: f64) -> Vec<Line<'static>> {
    match code {
        // Trời quang
        0 => vec![
            Line::from("        .  .  .          "),
            Line::from("     .           .       "),
            Line::from("  .     \\ . /     .      "),
            Line::from("  .   -- (o) --   .      "),
            Line::from("  .     / . \\     .      "),
            Line::from("     .           .       "),
            Line::from("        .  .  .          "),
            Line::from("                         "),
            Line::from(""),
        ],
        // Ít mây
        1 => vec![
            Line::from("        \\ . /            "),
            Line::from("      -- (o) --          "),
            Line::from("        / . \\    _..._   "),
            Line::from("              .-'     `-. "),
            Line::from("             ( .-~~~-.  )"),
            Line::from("              `---------'"),
            Line::from("                         "),
            Line::from("                         "),
            Line::from(""),
        ],
        // Có mây
        2 => vec![
            Line::from("           _..._         "),
            Line::from("        .-'     `-.      "),
            Line::from("   \\   /  .-~~~-.  \\     "),
            Line::from(" --(o)(   (      )  )    "),
            Line::from("   /   \\   `----'  /     "),
            Line::from("        `-.______.'      "),
            Line::from("                         "),
            Line::from("                         "),
            Line::from(""),
        ],
        // Nhiều mây / âm u
        3 => vec![
            Line::from("          _..._          "),
            Line::from("       .-'     `-.       "),
            Line::from("      /  .-~~~-.  \\      "),
            Line::from("      \\ (         )/     "),
            Line::from("    .-'`-.______.-'`-.   "),
            Line::from("   /                  \\  "),
            Line::from("   \\    .-~~~~~~-.    /  "),
            Line::from("    `--'          '--'   "),
            Line::from(""),
        ],
        // Sương mù
        45 | 48 => vec![
            Line::from("                         "),
            Line::from("  _ _ _ _ _ _ _ _ _ _   "),
            Line::from("                         "),
            Line::from(" _ _ _ _ _ _ _ _ _ _ _  "),
            Line::from("                         "),
            Line::from("  _ _ _ _ _ _ _ _ _ _   "),
            Line::from("                         "),
            Line::from(" _ _ _ _ _ _ _ _ _ _ _  "),
            Line::from(""),
        ],
        // Mưa phùn
        51 | 53 | 55 => vec![
            Line::from("          _..._          "),
            Line::from("       .-'     `-.       "),
            Line::from("      /  .-~~~-.  \\      "),
            Line::from("      \\ (         )/     "),
            Line::from("       `-.______.-'      "),
            Line::from("                         "),
            Line::from("    .  .  .  .  .  .     "),
            Line::from("  .  .  .  .  .  .  .   "),
            Line::from("    .  .  .  .  .  .     "),
        ],
        // Mưa nhẹ / vừa
        61 | 63 | 80 | 81 => vec![
            Line::from("          _..._          "),
            Line::from("       .-'     `-.       "),
            Line::from("      /  .-~~~-.  \\      "),
            Line::from("      \\ (         )/     "),
            Line::from("       `-.______.-'      "),
            Line::from("                         "),
            Line::from("   \u{201a}  \u{201a}  \u{201a}  \u{201a}  \u{201a}  \u{201a}     "),
            Line::from(" \u{201a}  \u{201a}  \u{201a}  \u{201a}  \u{201a}  \u{201a}  \u{201a}   "),
            Line::from("   \u{201a}  \u{201a}  \u{201a}  \u{201a}  \u{201a}  \u{201a}     "),
        ],
        // Mưa to
        65 | 82 => vec![
            Line::from("          _..._          "),
            Line::from("       .-'     `-.       "),
            Line::from("      /  .-~~~-.  \\      "),
            Line::from("      \\ (  ~~~  ) /      "),
            Line::from("       `-.______.-'      "),
            Line::from("                         "),
            Line::from("  \u{201a}\u{201a}  \u{201a}\u{201a}  \u{201a}\u{201a}  \u{201a}\u{201a}  \u{201a}\u{201a}   "),
            Line::from("\u{201a}\u{201a}  \u{201a}\u{201a}  \u{201a}\u{201a}  \u{201a}\u{201a}  \u{201a}\u{201a}  \u{201a}\u{201a}  "),
            Line::from("  \u{201a}\u{201a}  \u{201a}\u{201a}  \u{201a}\u{201a}  \u{201a}\u{201a}  \u{201a}\u{201a}   "),
        ],
        // Tuyết nhẹ
        71 | 73 | 85 => vec![
            Line::from("          _..._          "),
            Line::from("       .-'     `-.       "),
            Line::from("      /  .-~~~-.  \\      "),
            Line::from("      \\ (         )/     "),
            Line::from("       `-.______.-'      "),
            Line::from("                         "),
            Line::from("   *  ·  *  ·  *  ·     "),
            Line::from(" ·  *  ·  *  ·  *  ·   "),
            Line::from("   *  ·  *  ·  *  ·     "),
        ],
        // Tuyết to
        75 | 77 | 86 => vec![
            Line::from("          _..._          "),
            Line::from("       .-'     `-.       "),
            Line::from("      /  .-~~~-.  \\      "),
            Line::from("      \\ (  ~~~  ) /      "),
            Line::from("       `-.______.-'      "),
            Line::from("                         "),
            Line::from("  **  *  **  *  **  *   "),
            Line::from(" *  **  *  **  *  **  * "),
            Line::from("  **  *  **  *  **  *   "),
        ],
        // Dông
        95 => vec![
            Line::from("          _..._          "),
            Line::from("       .-'     `-.       "),
            Line::from("      /  .-\u{2593}\u{2593}\u{2593}-.  \\      "),
            Line::from("      \\ ( \u{2593}\u{2593}\u{2593}\u{2593}\u{2593} ) /     "),
            Line::from("       `-.______.-'      "),
            Line::from("           \u{26a1}            "),
            Line::from("   \u{201a}  \u{201a} \u{26a1}  \u{201a}  \u{201a}  \u{201a}     "),
            Line::from(" \u{201a}  \u{201a}   \u{201a}  \u{26a1}  \u{201a}   \u{201a}   "),
            Line::from("   \u{201a}  \u{201a}  \u{201a}  \u{201a}  \u{201a}  \u{201a}     "),
        ],
        // Dông + mưa đá
        96 | 99 => vec![
            Line::from("          _..._          "),
            Line::from("       .-'     `-.       "),
            Line::from("      /  .-\u{2593}\u{2593}\u{2593}-.  \\      "),
            Line::from("      \\ ( \u{2593}\u{2593}\u{2593}\u{2593}\u{2593} ) /     "),
            Line::from("       `-.______.-'      "),
            Line::from("           \u{26a1}            "),
            Line::from("   o  \u{201a} \u{26a1}  o  \u{201a}  o     "),
            Line::from(" \u{201a}  o   \u{201a}  \u{26a1}  o   \u{201a}   "),
            Line::from("   o  \u{201a}  o  \u{201a}  o  \u{201a}     "),
        ],
        // Fallback dựa vào cloud_cover
        _ => {
            if cloud_cover > 75.0 {
                vec![
                    Line::from("          _..._          "),
                    Line::from("       .-'     `-.       "),
                    Line::from("      /  .-~~~-.  \\      "),
                    Line::from("      \\ (         )/     "),
                    Line::from("    .-'`-.______.-'`-.   "),
                    Line::from("   /                  \\  "),
                    Line::from("   \\    .-~~~~~~-.    /  "),
                    Line::from("    `--'          '--'   "),
                    Line::from(""),
                ]
            } else {
                vec![
                    Line::from("        .  .  .          "),
                    Line::from("     .           .       "),
                    Line::from("  .     \\ . /     .      "),
                    Line::from("  .   -- (o) --   .      "),
                    Line::from("  .     / . \\     .      "),
                    Line::from("     .           .       "),
                    Line::from("        .  .  .          "),
                    Line::from("                         "),
                    Line::from(""),
                ]
            }
        }
    }
}

// ─── Helpers ──────────────────────────────────────────────────────────────────

fn weather_icon(code: u32) -> &'static str {
    match code {
        0         => "☀️ ",
        1 | 2     => "⛅ ",
        3         => "☁️ ",
        45 | 48   => "🌫️",
        51..=55   => "🌦️",
        61..=67   => "🌧️",
        71..=77   => "❄️ ",
        80..=82   => "🌧️",
        85 | 86   => "🌨️",
        95..=99   => "⛈️ ",
        _         => "🌡️",
    }
}

fn weather_desc(code: u32) -> &'static str {
    match code {
        0       => "Trời quang",
        1       => "Ít mây",
        2       => "Có mây",
        3       => "Nhiều mây",
        45 | 48 => "Sương mù",
        51 | 53 => "Mưa phùn",
        55      => "Mưa phùn dày",
        61 | 63 => "Mưa nhẹ",
        65      => "Mưa to",
        71 | 73 => "Tuyết nhẹ",
        75      => "Tuyết to",
        77      => "Hạt tuyết",
        80 | 81 => "Mưa rào",
        82      => "Mưa rào mạnh",
        85 | 86 => "Mưa tuyết",
        95      => "Dông",
        96 | 99 => "Dông có mưa đá",
        _       => "Không rõ",
    }
}

fn wind_direction(deg: f64) -> &'static str {
    let dirs = ["B", "ĐB", "Đ", "ĐN", "N", "TN", "T", "TB"];
    let idx = ((deg + 22.5) / 45.0) as usize % 8;
    dirs[idx]
}

fn temp_color(temp: f64) -> Color {
    match temp as i32 {
        t if t <= 10 => Color::LightBlue,
        t if t <= 20 => Color::Cyan,
        t if t <= 28 => Color::Green,
        t if t <= 34 => Color::Yellow,
        _            => Color::Red,
    }
}

fn time_only(datetime: &str) -> String {
    datetime
        .split('T')
        .nth(1)
        .and_then(|t| t.get(..5))
        .unwrap_or(datetime)
        .to_string()
}

fn parse_hour(datetime: &str) -> Option<usize> {
    datetime
        .split('T')
        .nth(1)?
        .split(':')
        .next()?
        .parse()
        .ok()
}

fn date_to_weekday(date: &str) -> &'static str {
    if let Ok(d) = NaiveDate::parse_from_str(date, "%Y-%m-%d") {
        weekday_vn(d.weekday())
    } else {
        "---"
    }
}

fn weekday_vn(w: chrono::Weekday) -> &'static str {
    match w {
        chrono::Weekday::Mon => "Thứ Hai",
        chrono::Weekday::Tue => "Thứ Ba",
        chrono::Weekday::Wed => "Thứ Tư",
        chrono::Weekday::Thu => "Thứ Năm",
        chrono::Weekday::Fri => "Thứ Sáu",
        chrono::Weekday::Sat => "Thứ Bảy",
        chrono::Weekday::Sun => "Chủ Nhật",
    }
}
