#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Awilmaka — estudio de stickers animados y videos con audio para WhatsApp.
//!
//! Uso: `awilmaka [--screenshot captura.png] [--page video] [archivo…]`

mod ui;

use eframe::egui;
use std::path::PathBuf;

struct Cli {
    screenshot: Option<PathBuf>,
    open: Vec<PathBuf>,
    page: Option<String>,
    theme: Option<bool>,
}

/// `awilmaka [--screenshot captura.png] [--page video|imagen|gif|editor|historial|config]
/// [--tema claro|oscuro] [archivos…]`
fn parse_args() -> Cli {
    let mut cli = Cli { screenshot: None, open: vec![], page: None, theme: None };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--screenshot" {
            cli.screenshot = args.next().map(PathBuf::from);
        } else if let Some(v) = a.strip_prefix("--screenshot=") {
            cli.screenshot = Some(PathBuf::from(v));
        } else if a == "--page" {
            cli.page = args.next();
        } else if a == "--tema" || a == "--theme" {
            cli.theme = match args.next().as_deref() {
                Some("oscuro") | Some("dark") => Some(true),
                Some("claro") | Some("light") => Some(false),
                _ => None,
            };
        } else if !a.starts_with("--") {
            cli.open.push(PathBuf::from(a));
        }
    }
    cli
}

/// Icono de la ventana: versión con borde marfil, legible en barras claras y oscuras.
fn window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(ui::LOGO_DARK_PNG).ok()?;
    let icon = img.resize(256, 256, image::imageops::FilterType::Lanczos3).to_rgba8();
    Some(egui::IconData { width: icon.width(), height: icon.height(), rgba: icon.into_raw() })
}

fn main() -> eframe::Result<()> {
    let Cli { screenshot, open, page, theme } = parse_args();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Awilmaka · Sticker Studio")
        .with_inner_size([1320.0, 860.0])
        .with_min_inner_size([980.0, 640.0])
        .with_drag_and_drop(true);
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    if screenshot.is_some() {
        // Capturar sin robar el foco ni tapar lo que la persona esté haciendo.
        viewport = viewport.with_active(false);
        #[cfg(windows)]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    #[cfg(target_os = "macos")]
    if screenshot.is_some() {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    eframe::run_native(
        "Awilmaka",
        options,
        Box::new(move |_cc| Ok(Box::new(ui::App::new(screenshot, open, page, theme)))),
    )
}
