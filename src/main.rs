//! Forever Trade Desk: one window that shows what the auction house in World of Warcraft: Forever is doing.

#![forbid(unsafe_code)]
// Without this, Windows opens a console behind the window. Development builds keep it for messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use forever_trade_desk::watch::{Game, Status, Watcher};
use forever_trade_desk::{game, storage};

#[cfg(all(feature = "test-port", not(debug_assertions)))]
compile_error!("`test-port` opens a port with no password, so it's for development builds only.");

const NAME: &str = "Forever Trade Desk";

/// `page` in the design system: the window behind the panels.
const PAGE: egui::Color32 = egui::Color32::from_rgb(0x15, 0x18, 0x1c);

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 900.0])
            .with_min_inner_size([960.0, 640.0])
            // No icon yet. Without this, it would be egui's.
            .with_icon(egui::IconData::default()),
        ..Default::default()
    };
    // It reads new prices until the window is closed. The window doesn't show any of it yet.
    let _watcher = storage::folder().map(|folder| Watcher::start(folder, game::find, tell));
    eframe::run_native(
        NAME,
        options,
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    )
}

/// Says in the terminal what's going on, in development builds. It leaves out where things are, because a path can name
/// someone.
fn tell(status: &Status) {
    if cfg!(debug_assertions) {
        let is_found = matches!(status.game, Game::Found { .. });
        let (reading, updates) = (status.reading, &status.updates);
        let problems = status.problems.len();
        eprintln!(
            "Game found: {is_found}, reading: {reading:?}, problems: {problems}, {updates:?}"
        );
    }
}

struct App;

impl App {
    fn new(ctx: &egui::Context) -> Self {
        // The design is always dark, so the window's frame is too.
        ctx.set_theme(egui::Theme::Dark);
        Self
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        PAGE.to_normalized_gamma_f32()
    }

    fn ui(&mut self, _: &mut egui::Ui, _: &mut eframe::Frame) {}
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use eframe::App as _;

    use super::*;

    #[test]
    fn an_idle_window_is_not_drawn_again() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx);
        let mut next_repaint = Duration::ZERO;
        for _ in 0..5 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                app.ui(ui, &mut eframe::Frame::_new_kittest());
            });
            output.textures_delta.clear();
            next_repaint = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        }
        assert_eq!(next_repaint, Duration::MAX);
    }
}
