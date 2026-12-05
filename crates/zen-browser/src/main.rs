#![forbid(unsafe_code)]

//! Zen Browser Lite (`zen-lite`) — 100% Pure Rust, low-memory vertical-tab browser.

mod app;
mod bench;
mod theme;
mod ui;

use std::path::PathBuf;

use eframe::egui;
use zen_memory::MemoryTier;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    RunGui {
        initial_url: Option<String>,
        tier: MemoryTier,
    },
    HeadlessBench {
        tier: MemoryTier,
    },
    RenderPng {
        url: String,
        output: PathBuf,
        tier: MemoryTier,
    },
    Help,
    Version,
}

pub fn parse_cli_args<I, S>(args: I) -> Result<CliAction, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut iter = args.into_iter().skip(1);
    let mut initial_url: Option<String> = None;
    let mut tier = MemoryTier::Lite;
    let mut headless_bench = false;
    let mut render_png: Option<PathBuf> = None;

    while let Some(arg) = iter.next() {
        match arg.as_ref() {
            "-h" | "--help" => return Ok(CliAction::Help),
            "-V" | "--version" => return Ok(CliAction::Version),
            "--headless-bench" => headless_bench = true,
            "--url" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "--url bir değer gerektirir".to_string())?;
                initial_url = Some(val.as_ref().to_string());
            }
            "--tier" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "--tier lite veya max değerini gerektirir".to_string())?;
                tier = match val.as_ref().to_ascii_lowercase().as_str() {
                    "lite" => MemoryTier::Lite,
                    "max" => MemoryTier::Max,
                    other => {
                        return Err(format!("Bilinmeyen --tier '{other}' (lite|max kullanın)"));
                    }
                };
            }
            "--render-png" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "--render-png bir dosya yolu gerektirir".to_string())?;
                render_png = Some(PathBuf::from(val.as_ref()));
            }
            other if !other.starts_with('-') && initial_url.is_none() => {
                initial_url = Some(other.to_string());
            }
            other => {
                return Err(format!("Bilinmeyen argüman: {other}"));
            }
        }
    }

    if headless_bench {
        return Ok(CliAction::HeadlessBench { tier });
    }
    if let Some(output) = render_png {
        return Ok(CliAction::RenderPng {
            url: initial_url.unwrap_or_else(|| "zen://newtab".to_string()),
            output,
            tier,
        });
    }

    Ok(CliAction::RunGui { initial_url, tier })
}

fn print_help() {
    println!(
        "Zen Browser Lite (zen-lite) v{}\n\
         100% Pure Rust low-memory browser\n\n\
         USAGE:\n\
         \tzen-lite [OPTIONS] [URL]\n\n\
         OPTIONS:\n\
         \t--url <URL>          Başlangıç adresi (varsayılan: zen://newtab)\n\
         \t--tier <lite|max>    Bellek profili (varsayılan: lite)\n\
         \t--headless-bench     Çoklu sekme bellek ve adblock kıyaslaması çalıştır\n\
         \t--render-png <PATH>  URL'yi 1280x800 PNG olarak başsız çiz ve çık\n\
         \t-h, --help           Yardımı göster\n\
         \t-V, --version        Sürümü göster",
        env!("CARGO_PKG_VERSION")
    );
}

fn main() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .try_init();

    let action = match parse_cli_args(std::env::args()) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("Hata: {err}\n");
            print_help();
            std::process::exit(2);
        }
    };

    match action {
        CliAction::Help => {
            print_help();
        }
        CliAction::Version => {
            println!("zen-lite {} (100% Pure Rust)", env!("CARGO_PKG_VERSION"));
        }
        CliAction::HeadlessBench { tier } => {
            if let Err(err) = bench::run_headless_bench(tier) {
                eprintln!("Benchmark hatası: {err}");
                std::process::exit(1);
            }
        }
        CliAction::RenderPng { url, output, tier } => {
            if let Err(err) = bench::render_url_to_png(&url, &output, tier) {
                eprintln!("Render hatası: {err}");
                std::process::exit(1);
            }
            println!("PNG kaydedildi: {}", output.display());
        }
        CliAction::RunGui { initial_url, tier } => {
            let native_options = eframe::NativeOptions {
                renderer: eframe::Renderer::Glow,
                viewport: egui::ViewportBuilder::default()
                    .with_title("Zen Browser Lite")
                    .with_inner_size([1360.0, 860.0])
                    .with_min_inner_size([720.0, 480.0]),
                ..Default::default()
            };

            if let Err(err) = eframe::run_native(
                "Zen Browser Lite",
                native_options,
                Box::new(move |cc| {
                    theme::apply_zen_theme(&cc.egui_ctx);
                    Ok(Box::new(app::ZenApp::new(
                        cc.egui_ctx.clone(),
                        initial_url,
                        tier,
                    )))
                }),
            ) {
                eprintln!("GUI başlatılamadı: {err}");
                std::process::exit(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cli_flags() {
        assert_eq!(
            parse_cli_args(["zen-lite", "--headless-bench", "--tier", "max"]).unwrap(),
            CliAction::HeadlessBench {
                tier: MemoryTier::Max
            }
        );
        assert_eq!(
            parse_cli_args([
                "zen-lite",
                "--render-png",
                "/tmp/out.png",
                "--url",
                "zen://memory"
            ])
            .unwrap(),
            CliAction::RenderPng {
                url: "zen://memory".to_string(),
                output: PathBuf::from("/tmp/out.png"),
                tier: MemoryTier::Lite
            }
        );
        assert_eq!(
            parse_cli_args(["zen-lite", "https://rust-lang.org"]).unwrap(),
            CliAction::RunGui {
                initial_url: Some("https://rust-lang.org".to_string()),
                tier: MemoryTier::Lite
            }
        );
    }
}
