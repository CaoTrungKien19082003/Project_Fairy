use anyhow::Result;
use chrono::{Datelike, Local, Weekday};
use crossterm::{
    event::{self, Event, KeyCode},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Terminal,
};
use std::io;

// ─── Entry point ──────────────────────────────────────────────────────────────

pub fn show() -> Result<()> {
    let now = Local::now();
    let (lunar_day, lunar_month, lunar_year, is_leap) = solar_to_lunar(
        now.day() as i32,
        now.month() as i32,
        now.year(),
    );

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    loop {
        terminal.draw(|f| {
            render(f, &now, lunar_day, lunar_month, lunar_year, is_leap)
        })?;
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

fn render(
    f: &mut ratatui::Frame,
    now: &chrono::DateTime<chrono::Local>,
    lunar_day: i32,
    lunar_month: i32,
    lunar_year: i32,
    is_leap: bool,
) {
    let area = f.size();

    // Layout chính: content | hint
    let main = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(0), Constraint::Length(1)])
        .split(area);

    // Hint thoát
    let hint = Paragraph::new("  q / Esc — quay lại fairy")
        .style(Style::default().fg(Color::DarkGray));
    f.render_widget(hint, main[1]);

    // Chia 3/5 calendar | 2/5 info
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Ratio(3, 5), Constraint::Ratio(2, 5)])
        .split(main[0]);

    render_calendar(f, cols[0], now);
    render_info(f, cols[1], now, lunar_day, lunar_month, lunar_year, is_leap);
}

// ─── Calendar grid ────────────────────────────────────────────────────────────

fn render_calendar(
    f: &mut ratatui::Frame,
    area: ratatui::layout::Rect,
    now: &chrono::DateTime<chrono::Local>,
) {
    let month_names = [
        "", "Tháng 1", "Tháng 2", "Tháng 3", "Tháng 4",
        "Tháng 5", "Tháng 6", "Tháng 7", "Tháng 8",
        "Tháng 9", "Tháng 10", "Tháng 11", "Tháng 12",
    ];

    let year = now.year();
    let month = now.month() as i32;
    let today = now.day() as i32;

    let title = format!(" {} {} ", month_names[month as usize], year);
    let block = Block::default()
        .borders(Borders::ALL)
        .title(Span::styled(
            title,
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        ));
    let inner = block.inner(area);
    f.render_widget(block, area);

    // Header: T2 T3 T4 T5 T6 T7 CN
    let mut lines: Vec<Line> = vec![
        Line::from(vec![
            Span::styled(" T2  ", Style::default().fg(Color::DarkGray)),
            Span::styled("T3  ", Style::default().fg(Color::DarkGray)),
            Span::styled("T4  ", Style::default().fg(Color::DarkGray)),
            Span::styled("T5  ", Style::default().fg(Color::DarkGray)),
            Span::styled("T6  ", Style::default().fg(Color::DarkGray)),
            Span::styled("T7  ", Style::default().fg(Color::Red)),
            Span::styled("CN  ", Style::default().fg(Color::Red)),
        ]),
    ];

    // Ngày đầu tháng là thứ mấy (0 = T2)
    use chrono::NaiveDate;
    let first = NaiveDate::from_ymd_opt(year, month as u32, 1).unwrap();
    let start_offset = first.weekday().num_days_from_monday() as i32;
    let days_in_month = days_in_month(year, month);

    let mut day = 1;
    let mut col = 0;
    let mut row_spans: Vec<Span> = vec![Span::raw(" ")];

    // Padding đầu tháng
    for _ in 0..start_offset {
        row_spans.push(Span::raw("    "));
        col += 1;
    }

    while day <= days_in_month {
        let day_of_week = (start_offset + day - 1) % 7;
        let is_weekend = day_of_week >= 5;

        let span = if day == today {
            // Hôm nay — highlight nền vàng
            Span::styled(
                format!("{:2}  ", day),
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            )
        } else if is_weekend {
            Span::styled(
                format!("{:2}  ", day),
                Style::default().fg(Color::Red),
            )
        } else {
            Span::styled(
                format!("{:2}  ", day),
                Style::default().fg(Color::White),
            )
        };

        row_spans.push(span);
        col += 1;
        day += 1;

        // Xuống dòng mỗi 7 ngày
        if col % 7 == 0 {
            lines.push(Line::from(row_spans.clone()));
            row_spans = vec![Span::raw(" ")];
        }
    }

    // Dòng cuối nếu còn dư
    if !row_spans.is_empty() && row_spans.len() > 1 {
        lines.push(Line::from(row_spans));
    }

    f.render_widget(Paragraph::new(lines), inner);
}

// ─── Info panel ───────────────────────────────────────────────────────────────

fn render_info(
    f: &mut ratatui::Frame,
    area: ratatui::layout::Rect,
    now: &chrono::DateTime<chrono::Local>,
    lunar_day: i32,
    lunar_month: i32,
    lunar_year: i32,
    is_leap: bool,
) {
    let weekday = match now.weekday() {
        Weekday::Mon => "Thứ Hai",
        Weekday::Tue => "Thứ Ba",
        Weekday::Wed => "Thứ Tư",
        Weekday::Thu => "Thứ Năm",
        Weekday::Fri => "Thứ Sáu",
        Weekday::Sat => "Thứ Bảy",
        Weekday::Sun => "Chủ Nhật",
    };

    let leap_str = if is_leap { " (nhuận)" } else { "" };
    let lunar_month_name = lunar_month_name(lunar_month);
    let can_chi_year = can_chi(lunar_year);
    let can_chi_day = can_chi_day(now.year(), now.month() as i32, now.day() as i32);

    let block = Block::default()
        .borders(Borders::ALL)
        .title(Span::styled(
            " Hôm nay ",
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        ));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let lines = vec![
        Line::from(Span::styled(
            weekday,
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            now.format("%d/%m/%Y").to_string(),
            Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            now.format("%H:%M:%S").to_string(),
            Style::default().fg(Color::Green),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "─── Âm lịch ───",
            Style::default().fg(Color::DarkGray),
        )),
        Line::from(vec![
            Span::styled("Ngày ", Style::default().fg(Color::DarkGray)),
            Span::styled(
                format!("{}", lunar_day),
                Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("Tháng ", Style::default().fg(Color::DarkGray)),
            Span::styled(
                format!("{}{}", lunar_month_name, leap_str),
                Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("Năm ", Style::default().fg(Color::DarkGray)),
            Span::styled(
                can_chi_year,
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("Ngày ", Style::default().fg(Color::DarkGray)),
            Span::styled(
                can_chi_day,
                Style::default().fg(Color::Cyan),
            ),
        ]),
    ];

    f.render_widget(Paragraph::new(lines), inner);
}

// ─── Helpers ──────────────────────────────────────────────────────────────────

fn days_in_month(year: i32, month: i32) -> i32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => if is_leap_year(year) { 29 } else { 28 },
        _ => 30,
    }
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn lunar_month_name(month: i32) -> &'static str {
    match month {
        1 => "Giêng", 2 => "Hai",  3 => "Ba",   4 => "Tư",
        5 => "Năm",   6 => "Sáu",  7 => "Bảy",  8 => "Tám",
        9 => "Chín", 10 => "Mười", 11 => "Một", 12 => "Chạp",
        _ => "???",
    }
}

fn can_chi(year: i32) -> String {
    let can = ["Canh","Tân","Nhâm","Quý","Giáp","Ất","Bính","Đinh","Mậu","Kỷ"];
    let chi = ["Thân","Dậu","Tuất","Hợi","Tý","Sửu","Dần","Mão",
               "Thìn","Tỵ","Ngọ","Mùi"];
    let c  = can[((year % 10) + 10) as usize % 10];
    let ch = chi[((year % 12) + 12) as usize % 12];
    format!("{} {}", c, ch)
}

fn can_chi_day(year: i32, month: i32, day: i32) -> String {
    let jd = jdn(day, month, year);
    let can = ["Giáp","Ất","Bính","Đinh","Mậu","Kỷ","Canh","Tân","Nhâm","Quý"];
    let chi = ["Tý","Sửu","Dần","Mão","Thìn","Tỵ","Ngọ","Mùi","Thân","Dậu","Tuất","Hợi"];
    let c  = can[(jd % 10) as usize];
    let ch = chi[(jd % 12) as usize];
    format!("{} {}", c, ch)
}

// ─── Âm lịch (Hồ Ngọc Đức algorithm) ────────────────────────────────────────

fn solar_to_lunar(dd: i32, mm: i32, yy: i32) -> (i32, i32, i32, bool) {
    let day_number = jdn(dd, mm, yy);
    let k = ((day_number as f64 - 2415021.076998695) / 29.530588853) as i32;
    let mut month_start = get_new_moon_day(k + 1);
    if month_start > day_number {
        month_start = get_new_moon_day(k);
    }

    let mut a11 = get_lunar_month11(yy);
    let b11 = if a11 >= month_start {
        a11 = get_lunar_month11(yy - 1);
        get_lunar_month11(yy)
    } else {
        get_lunar_month11(yy + 1)
    };

    let lunar_day = day_number - month_start + 1;
    let diff = ((month_start - a11) as f64 / 29.0) as i32;

    let is_leap;
    let lunar_month;
    let leap_month_diff = get_leap_month_offset(a11);

    if b11 - a11 > 365 && diff >= leap_month_diff {
        is_leap = diff == leap_month_diff;
        lunar_month = if diff > leap_month_diff { diff } else { diff - 1 };
    } else {
        is_leap = false;
        lunar_month = diff + 1;
    }

    let lunar_month_adj = if lunar_month > 12 { lunar_month - 12 } else { lunar_month };
    let lunar_year = if lunar_month >= 11 && diff < 4 { yy - 1 } else { yy };

    (lunar_day, lunar_month_adj, lunar_year, is_leap)
}

fn jdn(dd: i32, mm: i32, yy: i32) -> i32 {
    let a = (14 - mm) / 12;
    let y = yy + 4800 - a;
    let m = mm + 12 * a - 3;
    let mut jd = dd + (153 * m + 2) / 5 + 365 * y + y / 4 - y / 100 + y / 400 - 32045;
    if jd < 2299161 { jd = dd + (153*m+2)/5 + 365*y + y/4 - 32083; }
    jd
}

fn get_new_moon_day(k: i32) -> i32 {
    let t  = k as f64 / 1236.85;
    let t2 = t * t;
    let t3 = t2 * t;
    let dr = std::f64::consts::PI / 180.0;
    let jd1 = 2415020.75933 + 29.53058868 * k as f64
        + 0.0001178 * t2 - 0.000000155 * t3
        + 0.00033 * (166.56 + 132.87*t - 0.009173*t2).to_radians().sin();
    let m1 = 359.2242 + 29.10535608*k as f64 - 0.0000333*t2 - 0.00000347*t3;
    let m2 = 306.0253 + 385.81691806*k as f64 + 0.0107306*t2 + 0.00001236*t3;
    let f1 = 21.2964 + 390.67050646*k as f64 - 0.0016528*t2 - 0.00000239*t3;
    let c1 = (0.1734 - 0.000393*t)*(m1*dr).sin() + 0.0021*(2.0*m1*dr).sin()
        - 0.4068*(m2*dr).sin() + 0.0161*(2.0*m2*dr).sin() - 0.0004*(3.0*m2*dr).sin()
        + 0.0104*(2.0*f1*dr).sin() - 0.0051*((m1+m2)*dr).sin()
        - 0.0074*((m1-m2)*dr).sin() + 0.0004*((2.0*f1+m1)*dr).sin()
        - 0.0004*((2.0*f1-m1)*dr).sin() - 0.0006*((2.0*f1+m2)*dr).sin()
        + 0.0010*((2.0*f1-m2)*dr).sin() + 0.0005*((m1+2.0*m2)*dr).sin();
    let delta_t = if t < -11.0 {
        0.001 + 0.000839*t + 0.0002261*t2 - 0.00000845*t3 - 0.000000081*t*t3
    } else {
        -0.000278 + 0.000265*t + 0.000262*t2
    };
    (jd1 + c1 - delta_t + 0.5 + 7.0/24.0) as i32
}

fn get_lunar_month11(yy: i32) -> i32 {
    let off = jdn(31, 12, yy) - 2415021;
    let k   = (off as f64 / 29.530588853) as i32;
    let mut nm = get_new_moon_day(k);
    let sun_lng = get_sun_longitude(nm);
    if sun_lng >= 9 { nm = get_new_moon_day(k - 1); }
    nm
}

fn get_leap_month_offset(a11: i32) -> i32 {
    let k = ((a11 as f64 - 2415021.076998695) / 29.530588853 + 0.5) as i32;
    let mut i = 1;
    let mut arc = get_sun_longitude(get_new_moon_day(k + i));
    loop {
        let last = arc;
        i += 1;
        arc = get_sun_longitude(get_new_moon_day(k + i));
        if arc == last || i >= 14 { break; }
    }
    i - 1
}

fn get_sun_longitude(jdn: i32) -> i32 {
    let t  = (jdn as f64 - 2451545.25) / 36525.0;
    let t2 = t * t;
    let dr = std::f64::consts::PI / 180.0;
    let m  = 357.52910 + 35999.05030*t - 0.0001559*t2 - 0.00000048*t*t2;
    let l0 = 280.46645 + 36000.76983*t + 0.0003032*t2;
    let dl = (1.914600 - 0.004817*t - 0.000014*t2)*(m*dr).sin()
        + (0.019993 - 0.000101*t)*(2.0*m*dr).sin()
        + 0.000290*(3.0*m*dr).sin();
    let l = l0 + dl;
    let omega = 125.04 - 1934.136*t;
    let lam = l - 0.00569 - 0.00478*(omega*dr).sin();
    ((lam * dr / std::f64::consts::PI * 6.0) as i32) % 12
}
