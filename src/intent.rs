use crate::config::Action;

pub struct MatchResult<'a> {
    pub action: &'a Action,
    /// Extracted location nếu có, vd: "Tokyo" từ "thời tiết ở Tokyo"
    pub location: Option<String>,
    /// Extracted news source nếu có, vd: "thanhnien" từ "đọc báo Thanh Niên"
    pub news_source: Option<String>,
}

pub fn classify<'a>(input: &str, actions: &'a [Action]) -> Option<MatchResult<'a>> {
    let input_lower = input.to_lowercase();
    let input_normalized = normalize(&input_lower);

    let mut best: Option<(&Action, usize)> = None;

    for action in actions {
        let score = score_action(&input_normalized, action);
        if score > 0 {
            match best {
                None => best = Some((action, score)),
                Some((_, best_score)) if score > best_score => best = Some((action, score)),
                _ => {}
            }
        }
    }

    best.map(|(action, _)| {
        let location = extract_location(input);
        let news_source = extract_news_source(input);
        MatchResult { action, location, news_source }
    })
}

/// Extract location sau các giới từ chỉ địa điểm
/// "thời tiết ở Tokyo hôm nay" → Some("Tokyo")
/// "thời tiết tại Hà Nội"      → Some("Hà Nội")
/// "thời tiết ở đây"           → None (dùng IP detection)
fn extract_location(input: &str) -> Option<String> {
    // Các từ chỉ vị trí hiện tại — trả về None để dùng IP
    let here_words = ["đây", "đây?", "chỗ này", "nơi này", "chỗ tôi", "here"];

    let markers = ["ở ", "tại ", "of ", "in "];
    let input_lower = input.to_lowercase();

    for marker in &markers {
        if let Some(pos) = input_lower.find(marker) {
            let after = &input[pos + marker.len()..];
            let stop_words = ["hôm nay", "ngày mai", "tuần này", "thế nào", "không", "?"];
            let mut end = after.len();
            for stop in &stop_words {
                if let Some(p) = after.to_lowercase().find(stop) {
                    if p < end { end = p; }
                }
            }
            let location = after[..end].trim().to_string();
            let location_lower = location.to_lowercase();

            // Nếu là từ chỉ "ở đây" → dùng IP, không geocode
            if here_words.iter().any(|w| location_lower == *w) {
                return None;
            }

            if !location.is_empty() {
                return Some(location);
            }
        }
    }
    None
}

fn score_action(input: &str, action: &Action) -> usize {
    let mut max_score = 0usize;
    for keyword in &action.keywords {
        let kw = normalize(&keyword.to_lowercase());
        if input.contains(&kw) {
            let score = kw.len();
            if score > max_score { max_score = score; }
        }
    }
    max_score
}

fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphabetic() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Extract tên báo từ câu input
/// "đọc báo Thanh Niên" → Some("thanhnien")
/// "tin tức Tuổi Trẻ"   → Some("tuoitre")
/// "xem tin tức"         → None (dùng VnExpress mặc định)
fn extract_news_source(input: &str) -> Option<String> {
    let input_lower = input.to_lowercase();

    // Map từ khóa → source key
    let sources: &[(&[&str], &str)] = &[
        (&["thanh niên", "thanhnien", "thanh nien"], "thanhnien"),
        (&["tuổi trẻ", "tuoitre", "tuoi tre"], "tuoitre"),
        (&["dân trí", "dantri", "dan tri"], "dantri"),
        (&["zing", "zing news", "zingnews"], "zing"),
        (&["vnexpress", "vn express"], "vnexpress"),
    ];

    for (keywords, source) in sources {
        if keywords.iter().any(|kw| input_lower.contains(kw)) {
            return Some(source.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Action, ActionType};

    fn make_action(intent: &str, keywords: Vec<&str>) -> Action {
        Action {
            intent: intent.to_string(),
            description: intent.to_string(),
            keywords: keywords.iter().map(|s| s.to_string()).collect(),
            action_type: ActionType::Url,
            target: Some("https://example.com".to_string()),
        }
    }

    #[test]
    fn test_extract_location_o() {
        let loc = extract_location("thời tiết ở Tokyo hôm nay");
        assert_eq!(loc, Some("Tokyo".to_string()));
    }

    #[test]
    fn test_extract_location_tai() {
        let loc = extract_location("thời tiết tại Hà Nội");
        assert_eq!(loc, Some("Hà Nội".to_string()));
    }

    #[test]
    fn test_extract_no_location() {
        let loc = extract_location("thời tiết hôm nay");
        assert_eq!(loc, None);
    }

    #[test]
    fn test_basic_match() {
        let actions = vec![
            make_action("news", vec!["đọc báo", "tin tức"]),
            make_action("music", vec!["nghe nhạc"]),
        ];
        let result = classify("tôi muốn đọc báo hôm nay", &actions);
        assert!(result.is_some());
        assert_eq!(result.unwrap().action.intent, "news");
    }
}
