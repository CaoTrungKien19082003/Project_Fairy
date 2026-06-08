use crate::{action, config, intent};
use anyhow::Result;
use colored::Colorize;
use std::io::{self, Write};

pub fn start() -> Result<()> {
    println!("{}", "fairy — gõ câu hỏi, 'q' để thoát".dimmed());
    println!();

    loop {
        // In prompt, flush ngay để hiện ra trước khi đợi input
        print!("{} ", "fairy>".cyan().bold());
        io::stdout().flush()?;

        // Đọc input
        let mut input = String::new();
        io::stdin().read_line(&mut input)?;
        let input = input.trim();

        // Thoát
        if input == "q" || input == "quit" || input == "exit" || input.is_empty() {
            if input == "q" {
                println!("{}", "Tạm biệt!".dimmed());
            }
            break;
        }

        // Xử lý input
        handle(input);
        println!();
    }

    Ok(())
}

fn handle(input: &str) {
    let actions = match config::load_actions() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{} {}", "Lỗi load config:".red(), e);
            return;
        }
    };

    match intent::classify(input, &actions) {
        Some(result) => {
            if let Err(e) = action::execute(&result) {
                eprintln!("{} {}", "Lỗi:".red(), e);
            }
        }
        None => {
            eprintln!(
                "{} \"{}\"",
                "Không hiểu:".yellow(),
                input
            );
            eprintln!("Gõ {} để xem danh sách actions.", "fairy list".cyan());
        }
    }
}
