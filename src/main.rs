mod action;
mod config;
mod date;
mod intent;
mod repl;
mod news;
mod weather_ui;

use clap::{Parser, Subcommand};
use colored::Colorize;

#[derive(Parser)]
#[command(name = "fairy", about = "Gõ tiếng Việt tự nhiên → mở URL hoặc app", version = "0.1.0")]
struct Cli {
    /// Câu hỏi (nếu bỏ trống → vào interactive mode)
    input: Option<String>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Liệt kê tất cả actions đã cấu hình
    List,
    /// In đường dẫn file config
    Config,
    /// Chạy thử mà không mở URL/app
    #[command(name = "dry-run")]
    DryRun { input: String },
}

fn main() {
    let cli = Cli::parse();

    let result = match cli.command {
        Some(Commands::List) => { list_actions(); Ok(()) }
        Some(Commands::Config) => { println!("{}", config::config_path().display()); Ok(()) }
        Some(Commands::DryRun { input }) => { run(&input, true); Ok(()) }
        None => match cli.input {
            // One-shot mode: fairy "câu hỏi"
            Some(input) => { run(&input, false); Ok(()) }
            // Interactive mode: fairy (không có args)
            None => repl::start(),
        },
    };

    if let Err(e) = result {
        eprintln!("{} {}", "Lỗi:".red(), e);
        std::process::exit(1);
    }
}

fn run(input: &str, dry_run: bool) {
    let actions = match config::load_actions() {
        Ok(a) => a,
        Err(e) => { eprintln!("{} {}", "Lỗi load config:".red(), e); std::process::exit(1); }
    };

    print!("{} ", "→ Đang phân tích...".dimmed());
    let matched = intent::classify(input, &actions);

    match matched {
        Some(result) => {
            println!("{}", "OK".green());
            println!("{} {}", "Intent:".bold(), result.action.intent.cyan());
            if let Some(ref loc) = result.location {
                println!("{} {}", "Location:".bold(), loc.yellow());
            }
            if dry_run {
                let target = result.action.target.as_deref().unwrap_or("(inline)");
                println!("{} {}", "[DRY RUN] Sẽ mở:".yellow(), target.underline());
            } else {
                if let Err(e) = action::execute(&result) {
                    eprintln!("{} {}", "Lỗi:".red(), e);
                    std::process::exit(1);
                }
            }
        }
        None => {
            println!("{}", "không nhận ra".red());
            eprintln!("{} \"{}\"", "Không tìm thấy action cho:".yellow(), input);
            eprintln!("Chạy {} để xem danh sách.", "fairy list".cyan());
            std::process::exit(1);
        }
    }
}

fn list_actions() {
    let actions = match config::load_actions() {
        Ok(a) => a,
        Err(e) => { eprintln!("{} {}", "Lỗi:".red(), e); std::process::exit(1); }
    };
    println!("{}", "─── Actions đã cấu hình ───".bold());
    for action in &actions {
        let target = action.target.as_deref().unwrap_or("(inline)");
        println!("  {} {}", "•".dimmed(), action.intent.cyan().bold());
        println!("    {} {}", "→".dimmed(), target.underline());
        println!("    Keywords: {}", action.keywords.join(", ").dimmed());
    }
    println!("\n{} actions.", actions.len());
}
