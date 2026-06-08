use anyhow::{Context, Result};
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
    widgets::{Block, Borders, Paragraph, Wrap},
    Terminal,
};
use serde::{Deserialize, Serialize};
use std::io;
use std::process::Command;

// ─── Structs ──────────────────────────────────────────────────────────────────

struct Article {
    title: String,
    summary: String,
    link: String,
    category: &'static str,
    category_icon: &'static str,
}

#[derive(Serialize)]
struct GeminiRequest {
    contents: Vec<GeminiContent>,
}

#[derive(Serialize)]
struct GeminiContent {
    parts: Vec<GeminiPart>,
}

#[derive(Serialize)]
struct GeminiPart {
    text: String,
}

#[derive(Deserialize)]
struct GeminiResponse {
    candidates: Vec<GeminiCandidate>,
}

#[derive(Deserialize)]
struct GeminiCandidate {
    content: GeminiContentResponse,
}

#[derive(Deserialize)]
struct GeminiContentResponse {
    parts: Vec<GeminiPartResponse>,
}

#[derive(Deserialize)]
struct GeminiPartResponse {
    text: String,
}

// ─── News sources ─────────────────────────────────────────────────────────────

struct NewsSource {
    name: &'static str,
    rss_url: &'static str,
}

fn get_source(key: Option<&str>) -> NewsSource {
    match key {
        Some("thanhnien") => NewsSource {
            name: "Thanh Niên",
            rss_url: "https://thanhnien.vn/rss/home.rss",
        },
        Some("tuoitre") => NewsSource {
            name: "Tuổi Trẻ",
            rss_url: "https://tuoitre.vn/rss/tin-moi-nhat.rss",
        },
        Some("dantri") => NewsSource {
            name: "Dân Trí",
            rss_url: "https://dantri.com.vn/rss/home.rss",
        },
        Some("zing") => NewsSource {
            name: "Zing News",
            rss_url: "https://zingnews.vn/news.rss",
        },
        _ => NewsSource {
            name: "VnExpress",
            rss_url: "https://vnexpress.net/rss/tin-moi-nhat.rss",
        },
    }
}

// ─── HTTP ─────────────────────────────────────────────────────────────────────

fn fetch(url: &str) -> Result<String> {
    let output = Command::new("curl")
        .args(["-s", "--max-time", "15", url])
        .output()
        .context("Không tìm thấy lệnh curl")?;
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

fn post_json(url: &str, body: &str) -> Result<String> {
    let output = Command::new("curl")
        .args([
            "-s", "--max-time", "30",
            "-X", "POST",
            "-H", "Content-Type: application/json",
            "-d", body,
            url,
        ])
        .output()
        .context("Không thể gọi Gemini API")?;
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

// ─── RSS Parser ───────────────────────────────────────────────────────────────

fn parse_rss(xml: &str, limit: usize) -> Vec<(String, String, String)> {
    let mut articles = Vec::new();
    let mut remaining = xml;

    while let Some(start) = remaining.find("<item>") {
        remaining = &remaining[start + 6..];
        let end = remaining.find("</item>").unwrap_or(remaining.len());
        let item = &remaining[..end];

        let title = extract_tag(item, "title").unwrap_or_default();
        let desc  = extract_tag(item, "description").unwrap_or_default();
        let link  = extract_tag(item, "link").unwrap_or_default();

        let title = strip_cdata(&title);
        let desc  = strip_html(&strip_cdata(&desc));
        let link  = link.trim().to_string();

        if !title.is_empty() {
            articles.push((title, desc, link));
            if articles.len() >= limit { break; }
        }

        remaining = &remaining[end..];
    }

    articles
}

fn extract_tag(xml: &str, tag: &str) -> Option<String> {
    let open  = format!("<{}>", tag);
    let close = format!("</{}>", tag);
    let start = xml.find(&open)? + open.len();
    let end   = xml[start..].find(&close)? + start;
    Some(xml[start..end].to_string())
}

fn strip_cdata(s: &str) -> String {
    let s = s.trim();
    if s.starts_with("<![CDATA[") && s.ends_with("]]>") {
        s[9..s.len() - 3].trim().to_string()
    } else {
        s.to_string()
    }
}

fn strip_html(s: &str) -> String {
    let mut result = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _   => if !in_tag { result.push(c); }
        }
    }
    result
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

// ─── Gemini API ───────────────────────────────────────────────────────────────

fn retry_post_json(url: &str, body: &str) -> Result<String> {
    let max_retries = 4;
    for attempt in 1..=max_retries {
        let result = post_json(url, body)?;
        // Handle 503 (quá tải) và 429 (rate limit)
        let is_overload = result.contains("UNAVAILABLE") || result.contains("503");
        let is_rate_limit = result.contains("RESOURCE_EXHAUSTED") || result.contains("429");
        if is_overload || is_rate_limit {
            if attempt < max_retries {
                let wait = if is_rate_limit { attempt * 10 } else { attempt * 3 };
                let reason = if is_rate_limit { "Rate limit" } else { "Quá tải" };
                eprintln!("{}, thử lại sau {}s... ({}/{})", reason, wait, attempt, max_retries - 1);
                std::thread::sleep(std::time::Duration::from_secs(wait as u64));
                continue;
            }
            anyhow::bail!("Gemini không phản hồi sau {} lần thử. Vui lòng thử lại sau.", max_retries - 1);
        }
        return Ok(result);
    }
    anyhow::bail!("Gemini không phản hồi.");
}

fn summarize_with_gemini(raw: &[(String, String, String)]) -> Result<Vec<String>> {
    let api_key = std::env::var("GEMINI_API_KEY")
        .context("Chưa set GEMINI_API_KEY")?;

    let mut prompt = String::from(
        "Tóm tắt mỗi bài báo sau thành ĐÚNG 2 câu tiếng Việt, ngắn gọn.\n\
         Trả về ĐÚNG định dạng (không thêm gì khác):\n"
    );
    for i in 1..=raw.len() {
        prompt.push_str(&format!("{}. [tóm tắt bài {}]\n", i, i));
    }
    prompt.push_str("\nCác bài báo:\n\n");
    for (i, (title, desc, _)) in raw.iter().enumerate() {
        prompt.push_str(&format!("Bài {}:\nTiêu đề: {}\nNội dung: {}\n\n", i+1, title, desc));
    }

    let request = GeminiRequest {
        contents: vec![GeminiContent {
            parts: vec![GeminiPart { text: prompt }],
        }],
    };

    let body = serde_json::to_string(&request)?;
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent?key={}",
        api_key
    );

    // Retry tối đa 3 lần nếu gặp 503
    let response_str = retry_post_json(&url, &body)?;
    let response: GeminiResponse = serde_json::from_str(&response_str)
        .context("Không parse được response từ Gemini")?;

    let text = response.candidates
        .first()
        .and_then(|c| c.content.parts.first())
        .map(|p| p.text.clone())
        .unwrap_or_default();

    Ok(parse_numbered_list(&text, raw.len()))
}

fn parse_numbered_list(text: &str, count: usize) -> Vec<String> {
    let mut results = vec![String::new(); count];
    let mut current_idx: Option<usize> = None;
    let mut current_text = String::new();

    for line in text.lines() {
        let trimmed = line.trim();
        let mut found = false;
        for i in 1..=count {
            if trimmed.starts_with(&format!("{}.", i)) {
                if let Some(idx) = current_idx {
                    if idx < count { results[idx] = current_text.trim().to_string(); }
                }
                current_idx = Some(i - 1);
                current_text = trimmed[format!("{}.", i).len()..].trim().to_string();
                found = true;
                break;
            }
        }
        if !found && current_idx.is_some() && !trimmed.is_empty() {
            if !current_text.is_empty() { current_text.push(' '); }
            current_text.push_str(trimmed);
        }
    }
    if let Some(idx) = current_idx {
        if idx < count { results[idx] = current_text.trim().to_string(); }
    }
    results
}

// ─── Entry point ──────────────────────────────────────────────────────────────

pub fn show(news_source: Option<&str>) -> Result<()> {
    let source = get_source(news_source);

    eprintln!("Đang tải tin từ {}...", source.name);
    let main_xml = fetch(source.rss_url)?;
    let raw_articles = parse_rss(&main_xml, 4);

    if raw_articles.is_empty() {
        anyhow::bail!("Không tìm thấy bài báo nào từ {}", source.name);
    }

    eprintln!("Đang tóm tắt {} bài bằng Gemini...", raw_articles.len());
    let summaries = summarize_with_gemini(&raw_articles)?;

    let articles: Vec<Article> = raw_articles
        .into_iter()
        .enumerate()
        .map(|(i, (title, _, link))| Article {
            title,
            summary: summaries.get(i).cloned().unwrap_or_default(),
            link,
            category: "Tin chung",
            category_icon: "📰",
        })
        .collect();

    // Vào Ratatui
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut scroll: u16 = 0;

    loop {
        // Tính tổng chiều cao content để giới hạn scroll
        let term_width = terminal.size()?.width;
        let total_height = calc_total_height(&articles, term_width);
        let visible_height = terminal.size()?.height.saturating_sub(3); // trừ header + hint

        terminal.draw(|f| render(f, &articles, scroll))?;

        if let Event::Key(key) = event::read()? {
            match key.code {
                KeyCode::Char('q') | KeyCode::Esc => break,

                // Scroll mượt từng dòng
                KeyCode::Char('j') | KeyCode::Down => {
                    let max_scroll = total_height.saturating_sub(visible_height);
                    if scroll < max_scroll { scroll += 1; }
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    if scroll > 0 { scroll -= 1; }
                }

                // Scroll nhanh nửa trang
                KeyCode::Char('d') => {
                    let max_scroll = total_height.saturating_sub(visible_height);
                    scroll = (scroll + visible_height / 2).min(max_scroll);
                }
                KeyCode::Char('u') => {
                    scroll = scroll.saturating_sub(visible_height / 2);
                }

                // Đầu / cuối
                KeyCode::Char('g') => scroll = 0,
                KeyCode::Char('G') => {
                    scroll = total_height.saturating_sub(visible_height);
                }

                _ => {}
            }
        }
    }

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    Ok(())
}

// ─── Tính tổng chiều cao ──────────────────────────────────────────────────────

/// Tính tổng số dòng của tất cả cards để biết giới hạn scroll
fn calc_total_height(articles: &[Article], term_width: u16) -> u16 {
    articles.iter().map(|a| card_height(a, term_width)).sum()
}

/// Tính chiều cao 1 card dựa vào độ dài summary và width terminal
fn card_height(article: &Article, term_width: u16) -> u16 {
    let inner_width = term_width.saturating_sub(2) as usize; // trừ border
    if inner_width == 0 { return 5; }

    // Số dòng cần cho summary (word-wrap)
    let summary_lines = wrap_count(&article.summary, inner_width);

    // border top(1) + title(1) + border giữa title và content(0, Ratatui tự lo)
    // + summary lines + link(1) + border bottom(1)
    2 + summary_lines as u16 + 1 + 1
}

/// Đếm số dòng sau khi wrap text theo width
fn wrap_count(text: &str, width: usize) -> usize {
    if text.is_empty() || width == 0 { return 1; }
    let char_count: usize = text.chars().count();
    (char_count + width - 1) / width
}

// ─── Render ───────────────────────────────────────────────────────────────────

fn render(f: &mut ratatui::Frame, articles: &[Article], scroll: u16) {
    let area = f.size();

    let main = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2), // header
            Constraint::Min(0),    // content
            Constraint::Length(1), // hint
        ])
        .split(area);

    // Header
    let now = chrono::Local::now();
    let header = Paragraph::new(Line::from(vec![
        Span::styled("📰 Tin tức  ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
        Span::styled(
            now.format("%d/%m/%Y %H:%M").to_string(),
            Style::default().fg(Color::DarkGray),
        ),
        Span::styled(
            "  j/k cuộn · g đầu · G cuối · q thoát",
            Style::default().fg(Color::DarkGray),
        ),
    ]));
    f.render_widget(header, main[0]);

    // Hint
    let hint = Paragraph::new("  q / Esc — quay lại fairy")
        .style(Style::default().fg(Color::DarkGray));
    f.render_widget(hint, main[2]);

    // Render cards với scroll offset
    render_cards(f, articles, main[1], scroll);
}

fn render_cards(f: &mut ratatui::Frame, articles: &[Article], area: Rect, scroll: u16) {
    let term_width = area.width;
    let mut y = area.y;
    let max_y = area.y + area.height;
    let mut lines_skipped: u16 = 0;

    for article in articles {
        let height = card_height(article, term_width);

        // Tính vị trí card sau khi scroll
        let card_top = lines_skipped;
        let card_bottom = lines_skipped + height;

        if card_bottom <= scroll {
            // Card hoàn toàn trên vùng visible — bỏ qua
            lines_skipped += height;
            continue;
        }

        if y >= max_y {
            // Đã vượt quá vùng render — dừng
            break;
        }

        // Phần card bị scroll qua
        let skip_lines = if card_top < scroll { scroll - card_top } else { 0 };
        let visible_height = (height - skip_lines).min(max_y - y);

        let card_rect = Rect {
            x: area.x,
            y,
            width: term_width,
            height: visible_height,
        };

        render_single_card(f, article, card_rect, skip_lines);

        y += visible_height;
        lines_skipped += height;
    }
}

fn render_single_card(f: &mut ratatui::Frame, article: &Article, area: Rect, scroll: u16) {
    // Title của block gồm icon chuyên mục + tên bài
    let title = format!(
        " {} {} {} ",
        article.category_icon,
        article.category,
        article.title
    );

    let block = Block::default()
        .borders(Borders::ALL)
        .title(Span::styled(
            title,
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        ));

    // Chia bên trong: summary | link
    let inner = block.inner(area);
    f.render_widget(block, area);

    if inner.height == 0 { return; }

    let inner_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(0), Constraint::Length(1)])
        .split(inner);

    // Summary với scroll
    let summary = Paragraph::new(article.summary.as_str())
        .style(Style::default().fg(Color::White))
        .wrap(Wrap { trim: true })
        .scroll((scroll, 0));
    f.render_widget(summary, inner_layout[0]);

    // Link
    let link = Paragraph::new(Line::from(vec![
        Span::styled("🔗 ", Style::default().fg(Color::DarkGray)),
        Span::styled(
            article.link.as_str(),
            Style::default().fg(Color::Blue).add_modifier(Modifier::UNDERLINED),
        ),
    ]));
    f.render_widget(link, inner_layout[1]);
}
