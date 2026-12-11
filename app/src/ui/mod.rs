//! Interfaz gráfica (egui). Sólo presenta y coordina: todo el trabajo pesado ocurre en
//! hilos de fondo a través del motor de `awilmaka`.

mod pages;
mod project;
pub mod theme;
mod widgets;

use awilmaka::config::Settings;
use awilmaka::engine::export::{export, Profile};
use awilmaka::engine::job::JobControl;
use awilmaka::engine::{EngineError, Tools};
use awilmaka::history::{now_unix, History, HistoryEntry};
use eframe::egui::{self, Color32, RichText};
pub use project::{Module, Project};
pub use widgets::LOGO_DARK_PNG;
use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Trabajo en segundo plano con resultado recogible desde la interfaz.
pub struct Task<T> {
    pub ctl: JobControl,
    slot: Arc<Mutex<Option<T>>>,
}

impl<T: Send + 'static> Task<T> {
    pub fn spawn(ctx: &egui::Context, f: impl FnOnce(&JobControl) -> T + Send + 'static) -> Self {
        let c = ctx.clone();
        let ctl = JobControl::new().with_notify(move || c.request_repaint());
        let slot = Arc::new(Mutex::new(None));
        let (s2, c2, ctx2) = (slot.clone(), ctl.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = f(&c2);
            if let Ok(mut s) = s2.lock() {
                *s = Some(r);
            }
            ctx2.request_repaint();
        });
        Task { ctl, slot }
    }
    pub fn take(&self) -> Option<T> {
        self.slot.lock().ok()?.take()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Module(Module),
    Editor,
    History,
    Settings,
}

pub struct ExportJob {
    pub module: Module,
    pub profiles: Vec<Profile>,
    pub index: Arc<AtomicUsize>,
    pub task: Task<Vec<(Profile, Result<awilmaka::engine::export::ExportResult, EngineError>)>>,
}

pub enum Modal {
    /// Video con audio + sticker: avisar y ofrecer el MP4.
    AudioNotice { module: Module, profiles: Vec<Profile> },
    /// Archivos existentes: pedir autorización para reemplazar.
    Overwrite { module: Module, profiles: Vec<Profile>, conflicts: Vec<PathBuf> },
}

pub struct Player {
    child: Child,
    pub module: Module,
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct ScreenshotState {
    pub path: PathBuf,
    pub frames: u32,
    pub requested: bool,
    pub done: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct PackForm {
    pub name: String,
    pub publisher: String,
    pub selected: HashSet<u64>,
    pub message: Option<(String, bool)>,
}

pub struct App {
    pub settings: Settings,
    pub history: History,
    pub tools: Option<Arc<Tools>>,
    pub tools_error: Option<String>,
    pub page: Page,
    pub active: Module,
    pub projects: Vec<Project>,
    pub export_job: Option<ExportJob>,
    pub modal: Option<Modal>,
    pub player: Option<Player>,
    pub toast: Option<(String, Color32, f64)>,
    pub screenshot: Option<ScreenshotState>,
    pub pack: PackForm,
    pub ffmpeg_dir_text: String,
    pub applied_dark: Option<bool>,
    /// Archivos indicados al iniciar (p. ej. «Abrir con Awilmaka»).
    pub pending_open: Vec<PathBuf>,
}

impl App {
    pub fn new(screenshot: Option<PathBuf>, open: Vec<PathBuf>, page: Option<String>, theme: Option<bool>) -> Self {
        let mut settings = Settings::load();
        if let Some(dark) = theme {
            settings.dark_mode = dark;
        }
        let (tools, tools_error) = match Tools::locate(settings.ffmpeg_dir.as_deref()) {
            Ok(t) => (Some(Arc::new(t)), None),
            Err(e) => (None, Some(e.message)),
        };
        let projects = Module::ALL.iter().map(|m| Project::new(*m, &settings)).collect();
        let ffmpeg_dir_text = settings.ffmpeg_dir.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
        App {
            history: History::load(),
            settings,
            tools,
            tools_error,
            page: Page::Home,
            active: Module::Video,
            projects,
            export_job: None,
            modal: None,
            player: None,
            toast: None,
            screenshot: screenshot.map(|path| ScreenshotState { path, frames: 0, requested: false, done: Arc::new(AtomicBool::new(false)) }),
            pack: PackForm { name: "Mis stickers".into(), publisher: String::new(), ..Default::default() },
            ffmpeg_dir_text,
            applied_dark: None,
            pending_open: open,
        }
        .with_page(page)
    }

    fn with_page(mut self, page: Option<String>) -> Self {
        self.page = match page.as_deref() {
            Some("video") => Page::Module(Module::Video),
            Some("imagen") | Some("image") => Page::Module(Module::ImageAudio),
            Some("gif") => Page::Module(Module::Gif),
            Some("editor") => Page::Editor,
            Some("historial") | Some("history") => Page::History,
            Some("config") | Some("settings") => Page::Settings,
            _ => Page::Home,
        };
        if let Page::Module(m) = self.page {
            self.active = m;
        }
        self
    }

    pub fn pal(&self) -> theme::Palette {
        theme::palette(self.settings.dark_mode)
    }

    pub fn project(&self, m: Module) -> &Project {
        &self.projects[m.index()]
    }

    pub fn project_mut(&mut self, m: Module) -> &mut Project {
        &mut self.projects[m.index()]
    }

    pub fn toast(&mut self, ctx: &egui::Context, text: impl Into<String>, color: Color32) {
        let now = ctx.input(|i| i.time);
        self.toast = Some((text.into(), color, now + 4.0));
    }

    pub fn redetect_tools(&mut self) {
        match Tools::locate(self.settings.ffmpeg_dir.as_deref()) {
            Ok(t) => {
                self.tools = Some(Arc::new(t));
                self.tools_error = None;
            }
            Err(e) => {
                self.tools = None;
                self.tools_error = Some(e.message);
            }
        }
    }

    /// Paso 1 de exportación: aviso de audio si corresponde.
    pub fn request_export(&mut self, ctx: &egui::Context, module: Module) {
        let proj = self.project(module);
        let profiles: Vec<Profile> = Profile::ALL
            .into_iter()
            .filter(|p| proj.selected.contains(p) && proj.profile_available(*p))
            .collect();
        if profiles.is_empty() {
            self.toast(ctx, "Elige al menos un formato de exportación.", theme::WARN);
            return;
        }
        if self.tools.is_none() {
            self.toast(ctx, "Falta FFmpeg: configúralo en Configuración.", theme::ERR);
            return;
        }
        let has_audio = proj.source_has_audio();
        if has_audio
            && profiles.contains(&Profile::StickerWebp)
            && !profiles.contains(&Profile::VideoMp4)
            && self.settings.offer_mp4_with_sticker
        {
            self.modal = Some(Modal::AudioNotice { module, profiles });
            return;
        }
        self.check_overwrite(ctx, module, profiles);
    }

    /// Paso 2: no sobrescribir sin autorización.
    pub fn check_overwrite(&mut self, ctx: &egui::Context, module: Module, profiles: Vec<Profile>) {
        let proj = self.project(module);
        let conflicts: Vec<PathBuf> = profiles.iter().map(|p| proj.output_path(*p)).filter(|p| p.exists()).collect();
        if !conflicts.is_empty() {
            self.modal = Some(Modal::Overwrite { module, profiles, conflicts });
            return;
        }
        self.start_export(ctx, module, profiles, false);
    }

    /// Paso 3: lanzar la exportación en segundo plano.
    pub fn start_export(&mut self, ctx: &egui::Context, module: Module, profiles: Vec<Profile>, overwrite: bool) {
        if self.export_job.is_some() {
            self.toast(ctx, "Ya hay una exportación en curso.", theme::WARN);
            return;
        }
        let Some(tools) = self.tools.clone() else { return };
        let mut reqs = vec![];
        for p in &profiles {
            match self.project(module).request(*p, overwrite) {
                Some(r) => reqs.push(r),
                None => {
                    self.toast(ctx, "Falta el archivo de origen.", theme::ERR);
                    return;
                }
            }
        }
        let index = Arc::new(AtomicUsize::new(0));
        let idx2 = index.clone();
        let task = Task::spawn(ctx, move |ctl| {
            let mut out = vec![];
            for (i, r) in reqs.iter().enumerate() {
                idx2.store(i, Ordering::SeqCst);
                let res = export(&tools, r, ctl);
                let cancelled = matches!(&res, Err(e) if e.cancelled);
                out.push((r.profile, res));
                if cancelled {
                    break;
                }
            }
            out
        });
        self.project_mut(module).status = None;
        self.export_job = Some(ExportJob { module, profiles, index, task });
    }

    fn poll_export(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.export_job else { return };
        let Some(results) = job.task.take() else { return };
        let module = job.module;
        self.export_job = None;
        let mut ok_paths = vec![];
        let mut errors = vec![];
        let mut cancelled = false;
        let source = self.project(module).source_path().unwrap_or_default();
        let mut new_results = vec![];
        for (profile, r) in results {
            match r {
                Ok(res) => {
                    self.history.add(HistoryEntry {
                        id: 0,
                        when_unix: now_unix(),
                        module: module.title().into(),
                        profile,
                        source: source.clone(),
                        output: res.output.clone(),
                        size_bytes: res.size_bytes,
                        ok: res.report.ok(),
                        warnings: res.report.warnings(),
                        notes: res.notes.clone(),
                        facts: res.report.facts.clone(),
                    });
                    ok_paths.push(res.output.clone());
                    new_results.push(res);
                }
                Err(e) if e.cancelled => cancelled = true,
                Err(e) => errors.push(format!("{}: {}", profile.label(), e)),
            }
        }
        let _ = self.history.save();
        let tools = self.tools.clone();
        let proj = self.project_mut(module);
        proj.set_results(ctx, tools, new_results);
        if cancelled {
            proj.status = Some(("Exportación cancelada. No se dejaron archivos a medias.".into(), true));
        } else if !errors.is_empty() {
            proj.status = Some((errors.join("\n"), true));
        } else {
            proj.status = Some((format!("Listo: {} archivo(s) exportado(s) y verificado(s).", ok_paths.len()), false));
            if self.settings.open_folder_after {
                if let Some(p) = ok_paths.first() {
                    let _ = awilmaka::files::open_location(p);
                }
            }
        }
    }

    pub fn play_sound(&mut self, ctx: &egui::Context, module: Module) {
        self.player = None;
        let Some(tools) = &self.tools else { return };
        let Some(ffplay) = tools.ffplay.clone() else {
            self.toast(ctx, "No se encontró ffplay (reproductor de FFmpeg) para escuchar el audio.", theme::WARN);
            return;
        };
        let proj = self.project(module);
        let Some(plan) = proj.audio_plan_for_listening() else {
            self.toast(ctx, "Este proyecto no tiene audio activo.", theme::WARN);
            return;
        };
        let mut af = awilmaka::engine::edit::atempo_chain(plan.speed);
        af.push(format!("volume={:.3}", proj.edit.volume));
        let mut cmd = awilmaka::engine::hidden_command(&ffplay);
        cmd.args(["-nodisp", "-autoexit", "-loglevel", "quiet"])
            .args(["-ss", &format!("{:.3}", plan.start), "-t", &format!("{:.3}", plan.dur)])
            .args(["-af", &af.join(",")])
            .arg(&plan.path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        match cmd.spawn() {
            Ok(child) => {
                self.player = Some(Player { child, module });
                let proj = self.project_mut(module);
                if let Some(v) = proj.preview.as_mut() {
                    v.t = 0.0;
                    v.playing = true;
                }
            }
            Err(e) => self.toast(ctx, format!("No se pudo reproducir el audio: {e}"), theme::ERR),
        }
    }

    fn handle_drops(&mut self, ctx: &egui::Context) {
        let mut dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        dropped.append(&mut self.pending_open);
        if dropped.is_empty() {
            return;
        }
        let Some(tools) = self.tools.clone() else {
            self.toast(ctx, "Falta FFmpeg: configúralo antes de importar archivos.", theme::ERR);
            return;
        };
        use awilmaka::files::{role_of, FileRole};
        for path in dropped {
            let role = role_of(&path);
            let current = match self.page {
                Page::Module(m) => Some(m),
                Page::Editor => Some(self.active),
                _ => None,
            };
            let target = match (current, role) {
                (_, None) => {
                    self.toast(ctx, "Formato no admitido.", theme::ERR);
                    continue;
                }
                (Some(m), Some(r)) if m.accepts(r) => m,
                (_, Some(FileRole::Gif)) => Module::Gif,
                (_, Some(FileRole::Video)) => Module::Video,
                (_, Some(FileRole::Image)) => Module::ImageAudio,
                (_, Some(FileRole::Audio)) => {
                    if matches!(self.page, Page::Module(Module::Gif)) { Module::Gif } else { Module::ImageAudio }
                }
            };
            self.active = target;
            if !matches!(self.page, Page::Editor) {
                self.page = Page::Module(target);
            }
            self.project_mut(target).load_file(ctx, &tools, &path);
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            widgets::logo(ui, 48.0, self.settings.dark_mode);
            ui.vertical(|ui| {
                ui.add_space(2.0);
                ui.label(RichText::new("Awilmaka").size(20.0).strong().color(pal.side_text));
                ui.label(RichText::new("Sticker Studio").size(11.5).color(pal.side_accent));
            });
        });
        ui.add_space(18.0);
        let items: Vec<(Page, &str, &str)> = vec![
            (Page::Home, "🏠", "Inicio"),
            (Page::Module(Module::Video), "🎬", "Video a sticker"),
            (Page::Module(Module::ImageAudio), "🖼", "Imagen + audio"),
            (Page::Module(Module::Gif), "🎞", "GIF a sticker"),
            (Page::Editor, "✏", "Editor multimedia"),
            (Page::History, "🕘", "Exportaciones recientes"),
            (Page::Settings, "⚙", "Configuración"),
        ];
        for (page, icon, label) in items {
            let selected = self.page == page;
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 38.0), egui::Sense::click());
            let p = ui.painter();
            if selected {
                p.rect_filled(rect.shrink2(egui::vec2(4.0, 1.0)), 8.0, pal.side_selected);
                p.rect_filled(egui::Rect::from_min_size(rect.min + egui::vec2(4.0, 9.0), egui::vec2(3.0, 20.0)), 2.0, theme::CORAL);
            } else if resp.hovered() {
                p.rect_filled(rect.shrink2(egui::vec2(4.0, 1.0)), 8.0, pal.side_hover);
            }
            let col = if selected { pal.side_text } else { pal.side_muted };
            p.text(rect.left_center() + egui::vec2(18.0, 0.0), egui::Align2::LEFT_CENTER, icon, egui::FontId::proportional(16.0), col);
            p.text(rect.left_center() + egui::vec2(46.0, 0.0), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(14.0), col);
            if resp.clicked() {
                self.page = page;
                if let Page::Module(m) = page {
                    self.active = m;
                }
            }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                let (txt, col) = match &self.tools {
                    Some(t) => (format!("● FFmpeg {}", short_version(&t.version)), theme::OK),
                    None => ("● FFmpeg no encontrado".to_string(), theme::ERR),
                };
                ui.label(RichText::new(txt).size(11.5).color(col));
            });
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.label(RichText::new("🔒 Todo se procesa en tu equipo").size(11.5).color(pal.side_muted));
            });
            if let Some(job) = &self.export_job {
                let pr = job.task.ctl.get();
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    ui.add(egui::ProgressBar::new(pr.fraction).desired_width(ui.available_width() - 14.0).text(RichText::new("Exportando…").size(11.0)));
                });
            }
        });
    }

    fn modals(&mut self, ctx: &egui::Context) {
        let Some(modal) = self.modal.take() else { return };
        let pal = self.pal();
        let mut keep = true;
        let mut action: Option<Box<dyn FnOnce(&mut App, &egui::Context)>> = None;
        match &modal {
            Modal::AudioNotice { module, profiles } => {
                let (module, profiles) = (*module, profiles.clone());
                egui::Modal::new(egui::Id::unique("audio_notice")).show(ctx, |ui| {
                    ui.set_max_width(520.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("🔇").size(26.0));
                        ui.label(RichText::new("El sticker no conservará el audio").size(18.0).strong());
                    });
                    ui.add_space(6.0);
                    ui.label(awilmaka::whatsapp::AUDIO_NOTICE);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        widgets::badge(ui, "STICKER WEBP · SIN AUDIO", theme::STICKER);
                        widgets::badge(ui, "VIDEO MP4 · CON AUDIO", theme::VIDEO);
                    });
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if widgets::primary_button(ui, "🎬 Exportar sticker + video MP4 con audio", theme::VIDEO, true).clicked() {
                            let mut p = profiles.clone();
                            p.push(Profile::VideoMp4);
                            p.sort_by_key(|x| Profile::ALL.iter().position(|y| y == x));
                            let m = module;
                            action = Some(Box::new(move |app, ctx| {
                                app.project_mut(m).selected.insert(Profile::VideoMp4);
                                app.check_overwrite(ctx, m, p);
                            }));
                            keep = false;
                        }
                        if ui.button("Solo el sticker (sin audio)").clicked() {
                            let p = profiles.clone();
                            action = Some(Box::new(move |app, ctx| app.check_overwrite(ctx, module, p)));
                            keep = false;
                        }
                        if ui.button("Cancelar").clicked() {
                            keep = false;
                        }
                    });
                    ui.label(RichText::new("Puedes desactivar este aviso en Configuración.").size(11.5).color(pal.muted));
                });
            }
            Modal::Overwrite { module, profiles, conflicts } => {
                let (module, profiles) = (*module, profiles.clone());
                egui::Modal::new(egui::Id::unique("overwrite")).show(ctx, |ui| {
                    ui.set_max_width(520.0);
                    ui.label(RichText::new("⚠ Ya existen estos archivos").size(18.0).strong().color(theme::WARN));
                    ui.add_space(4.0);
                    for c in conflicts {
                        ui.label(RichText::new(c.display().to_string()).monospace().size(12.0));
                    }
                    ui.add_space(8.0);
                    ui.label("¿Quieres reemplazarlos? Los archivos anteriores se perderán.");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if widgets::primary_button(ui, "Reemplazar", theme::ERR, true).clicked() {
                            let p = profiles.clone();
                            action = Some(Box::new(move |app, ctx| app.start_export(ctx, module, p, true)));
                            keep = false;
                        }
                        if ui.button("Cambiar el nombre automáticamente").clicked() {
                            let p = profiles.clone();
                            action = Some(Box::new(move |app, ctx| {
                                app.project_mut(module).bump_name();
                                app.check_overwrite(ctx, module, p);
                            }));
                            keep = false;
                        }
                        if ui.button("Cancelar").clicked() {
                            keep = false;
                        }
                    });
                });
            }
        }
        if keep {
            self.modal = Some(modal);
        }
        if let Some(a) = action {
            a(self, ctx);
        }
    }

    fn screenshot_step(&mut self, ctx: &egui::Context) {
        let Some(s) = self.screenshot.as_mut() else { return };
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        ctx.request_repaint();
        if s.done.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        s.frames += 1;
        // Esperar ~120 fotogramas y, si se abrió un archivo, a que termine su análisis.
        let busy = !self.pending_open.is_empty() || self.projects.iter().any(|p| p.busy());
        let s = self.screenshot.as_mut().expect("screenshot");
        if s.frames >= 120 && (!busy || s.frames >= 1200) && !s.requested {
            s.requested = true;
            let path = s.path.clone();
            let done = s.done.clone();
            ctx.request_screenshot(move |img| {
                let [w, h] = img.resolution();
                let mut buf = Vec::with_capacity(w * h * 4);
                for c in img.pixels() {
                    let [r, g, b, _] = c.to_srgba_unmultiplied();
                    buf.extend_from_slice(&[r, g, b, 255]);
                }
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if let Some(im) = image::RgbaImage::from_raw(w as u32, h as u32, buf) {
                    if let Err(e) = im.save(&path) {
                        eprintln!("No se pudo guardar la captura: {e}");
                    }
                }
                done.store(true, Ordering::SeqCst);
            });
        }
    }
}

fn short_version(v: &str) -> String {
    v.split('-').take(3).collect::<Vec<_>>().join("-").chars().take(18).collect()
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.applied_dark != Some(self.settings.dark_mode) {
            theme::apply(&ctx, self.settings.dark_mode);
            self.applied_dark = Some(self.settings.dark_mode);
        }
        self.screenshot_step(&ctx);
        self.handle_drops(&ctx);
        self.poll_export(&ctx);
        if let Some(p) = self.player.as_mut() {
            if let Ok(Some(_)) = p.child.try_wait() {
                self.player = None;
            }
        }
        let tools = self.tools.clone();
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        let mut animating = false;
        for p in self.projects.iter_mut() {
            animating |= p.poll(&ctx, tools.as_deref(), dt);
        }
        if animating || self.export_job.is_some() || self.player.is_some() {
            ctx.request_repaint();
        }

        let pal = self.pal();
        egui::Panel::left("nav")
            .exact_size(236.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(pal.side_bg).inner_margin(egui::Margin::symmetric(8, 0)))
            .show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(pal.bg).inner_margin(egui::Margin::same(24)))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.page {
                    Page::Home => self.home_page(ui),
                    Page::Module(m) => self.module_page(ui, m),
                    Page::Editor => self.editor_page(ui),
                    Page::History => self.history_page(ui),
                    Page::Settings => self.settings_page(ui),
                });
            });

        // Archivos arrastrados encima: resaltar la ventana.
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if hovering {
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop")));
            let r = ctx.content_rect();
            painter.rect_filled(r, 0.0, Color32::from_black_alpha(150));
            painter.rect_stroke(r.shrink(16.0), 16.0, egui::Stroke::new(3.0, theme::ACCENT), egui::StrokeKind::Inside);
            painter.text(r.center(), egui::Align2::CENTER_CENTER, "Suelta el archivo para importarlo", egui::FontId::proportional(26.0), Color32::WHITE);
        }

        if let Some((text, color, until)) = self.toast.clone() {
            let now = ctx.input(|i| i.time);
            if now > until {
                self.toast = None;
            } else {
                egui::Area::new(egui::Id::unique("toast"))
                    .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -24.0))
                    .show(&ctx, |ui| {
                        egui::Frame::new()
                            .fill(pal.card)
                            .stroke(egui::Stroke::new(1.5, color))
                            .corner_radius(10)
                            .inner_margin(egui::Margin::symmetric(16, 10))
                            .show(ui, |ui| ui.label(RichText::new(text).color(pal.text)));
                    });
                ctx.request_repaint();
            }
        }
        self.modals(&ctx);
    }

    fn on_exit(&mut self) {
        self.player = None;
        if let Some(j) = &self.export_job {
            j.task.ctl.cancel();
        }
        // Una captura automática no debe cambiar las preferencias guardadas.
        if self.screenshot.is_none() {
            let _ = self.settings.save();
        }
        let _ = self.history.save();
    }
}
