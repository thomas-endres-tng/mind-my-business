use std::process::ExitCode;

use eframe::egui;
use mindmap_app::app::AppState;
use mindmap_app::cli::{self, CliAction};
use mindmap_app::logging;
use mindmap_fs::SettingsStore;

struct MindMyBusinessApp {
    state: AppState,
}

impl eframe::App for MindMyBusinessApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.state.show(ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.state.persist_settings_on_exit();
    }
}

fn main() -> ExitCode {
    let action = match cli::parse_args(std::env::args_os()) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let file = match action {
        CliAction::Help => {
            println!("{}", cli::usage());
            return ExitCode::SUCCESS;
        }
        CliAction::Version => {
            println!("{}", cli::version_string());
            return ExitCode::SUCCESS;
        }
        CliAction::Run { file } => file,
    };

    let config_dir = match mindmap_fs::config_dir() {
        Ok(dir) => dir,
        Err(e) => match mindmap_fs::fallback_config_dir() {
            Ok(dir) => {
                eprintln!(
                    "warning: {e}; settings and crash recovery are kept only for this session in {}",
                    dir.display()
                );
                dir
            }
            Err(fallback_error) => {
                eprintln!("error: {e}; {fallback_error}");
                return ExitCode::from(1);
            }
        },
    };
    let settings_store = SettingsStore::new(config_dir.join("settings.json"));
    // Peek at settings for initial window geometry (also normalizes corrupt files).
    let (settings, warning) = settings_store.load();
    if let Some(w) = warning {
        logging::warn(&w);
    }
    let window = settings.window.sanitized();
    logging::debug(format!(
        "starting {} (config: {})",
        cli::version_string(),
        config_dir.display()
    ));

    let state = match AppState::launch(settings_store, config_dir, file) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(1);
        }
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([window.width, window.height])
            .with_min_inner_size([mindmap_fs::MIN_WINDOW_WIDTH, mindmap_fs::MIN_WINDOW_HEIGHT])
            .with_maximized(window.maximized)
            .with_title("mind-my-business"),
        ..Default::default()
    };

    match eframe::run_native(
        "mind-my-business",
        options,
        Box::new(move |_cc| Ok(Box::new(MindMyBusinessApp { state }))),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: could not start the application window: {e}");
            ExitCode::from(1)
        }
    }
}
