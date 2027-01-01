//! Forever Trade Desk: one window that shows what the auction house in World of Warcraft: Forever is doing.

#![forbid(unsafe_code)]
// Without this, Windows opens a console behind the window. Development builds keep it for messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use eframe::{egui, glow};
use forever_trade_desk::clock::Clock;
use forever_trade_desk::desk::{Desk, Order};
use forever_trade_desk::window::{Ask, PAGE, SMALLEST, Window};
use forever_trade_desk::{game, storage, system};

#[cfg(all(feature = "test-port", not(debug_assertions)))]
compile_error!("`test-port` opens a port with no password, so it's for development builds only.");

const NAME: &str = "Forever Trade Desk";

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 900.0])
            .with_min_inner_size(SMALLEST)
            // No icon yet. Without this, it would be egui's.
            .with_icon(egui::IconData::default()),
        ..Default::default()
    };
    let folder = storage::folder().ok_or("The system doesn't say where apps keep their data.");
    let folder = folder.map_err(|error| eframe::Error::AppCreation(error.into()))?;
    // It loads the saved data while the window opens
    let window = Arc::new(OnceLock::<egui::Context>::new());
    let wake = {
        let window = Arc::clone(&window);
        move || {
            if let Some(window) = window.get() {
                window.request_repaint();
            }
        }
    };
    let desk = Desk::start(folder.clone(), game::find, wake);
    eframe::run_native(
        NAME,
        options,
        Box::new(move |cc| {
            let _ = window.set(cc.egui_ctx.clone());
            let downloads = system::downloads();
            Ok(Box::new(App {
                folder,
                desk,
                window: Window::new(&cc.egui_ctx, Clock::default(), downloads),
            }))
        }),
    )
}

struct App {
    /// Where its own file is
    folder: PathBuf,
    desk: Desk,
    window: Window,
}

impl App {
    fn follow(&self, ask: Ask, frame: &eframe::Frame) {
        match ask {
            Ask::Order(order) => self.desk.ask(order),
            Ask::ChooseFolder => {
                let title = "Choose your World of Warcraft folder";
                if let Some(folder) = pick_folder(title, frame) {
                    self.desk.ask(Order::UseFolder(folder));
                }
            }
            Ask::ChooseCopyFolder => {
                let title = "Choose a folder for the copy";
                if let Some(folder) = pick_folder(title, frame) {
                    self.desk.ask(Order::Export(folder));
                }
            }
            Ask::GetForeverTrading => system::show_forever_trading(),
            Ask::ShowFile(path) => system::show_file(&path),
            Ask::ShowOwnFile => system::show_file(&storage::file(&self.folder)),
        }
    }
}

/// It's nothing if the user picks none.
fn pick_folder(title: &str, frame: &eframe::Frame) -> Option<PathBuf> {
    let picker = rfd::FileDialog::new().set_parent(frame);
    picker.set_title(title).pick_folder()
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        PAGE.to_normalized_gamma_f32()
    }

    fn logic(&mut self, _: &egui::Context, _: &mut eframe::Frame) {
        if let Some(view) = self.desk.news() {
            self.window.set(view);
        }
        for answer in self.desk.answers() {
            self.window.answer(answer);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.window.show(ui);
        for ask in self.window.asks() {
            self.follow(ask, frame);
        }
    }

    fn on_exit(&mut self, _: Option<&glow::Context>) {
        self.desk.close();
    }
}
