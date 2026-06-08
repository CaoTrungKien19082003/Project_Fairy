# intent-cli

Gõ tiếng Việt tự nhiên → mở URL hoặc app trên Linux.

```bash
$ intent "tôi muốn đọc báo"
→ Đang phân tích... OK
Intent: news — Đọc báo / tin tức
Mở: https://vnexpress.net
```

## Cài đặt

```bash
cargo build --release
sudo cp target/release/intent /usr/local/bin/
```

## Dùng

```bash
intent "tôi muốn đọc báo"       # mở URL
intent list                      # xem tất cả actions
intent config                    # xem đường dẫn config
intent dry-run "nghe nhạc"       # chạy thử, không mở
```

## Cấu hình

Config tự động tạo tại `~/.config/intent-cli/actions.toml` lần đầu chạy.

```toml
[[actions]]
intent = "news"
description = "Đọc báo / tin tức"
keywords = ["đọc báo", "xem báo", "tin tức"]
type = "url"
target = "https://vnexpress.net"
```

## Cấu trúc

```
src/
  main.rs      # CLI entrypoint, clap parsing
  config.rs    # Load actions.toml
  intent.rs    # Keyword-based classifier
  action.rs    # Thực thi: mở URL/app
```

## Roadmap

- [ ] Giai đoạn 2: tích hợp LLM API để hiểu câu phức tạp hơn
- [ ] Giai đoạn 3: fine-tune PhoBERT, chạy offline hoàn toàn
- [ ] Shell completion (bash/zsh/fish)
- [ ] `intent add` command để thêm action từ CLI
