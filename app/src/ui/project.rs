//! Proyecto de cada módulo (origen, edición, vista previa, exportación) y sus pantallas.

use super::widgets::{self, PreviewView};
use super::{theme, App, Task};
use awilmaka::config::Settings;
use awilmaka::engine::animate::{AnimSettings, Entrance, Exit};
use awilmaka::engine::edit::{Aspect, EditSettings, Fit, QualityPreset};
use awilmaka::engine::export::{AudioPlan, ExportRequest, ExportResult, Profile, Visual};
use awilmaka::engine::preview::{decode_result, preview, thumbnails, PreviewClip};
use awilmaka::engine::probe::{probe, MediaInfo};
use awilmaka::engine::validate::Status;
use awilmaka::engine::{EngineError, Tools};
use awilmaka::files::{self, fmt_time, human_size, FileRole};
use awilmaka::whatsapp as wa;
use eframe::egui::{self, vec2, Color32, RichText, TextureHandle, TextureOptions};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Module {
    Video,
    ImageAudio,
    Gif,
}

impl Module {
    pub const ALL: [Module; 3] = [Module::Video, Module::ImageAudio, Module::Gif];
    pub fn index(self) -> usize {
        match self {
            Module::Video => 0,
            Module::ImageAudio => 1,
            Module::Gif => 2,
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Module::Video => "Video a sticker",
            Module::ImageAudio => "Imagen + audio",
            Module::Gif => "GIF a sticker",
        }
    }
    pub fn subtitle(self) -> &'static str {
        match self {
            Module::Video => "Convierte un fragmento de video en sticker animado y conserva el audio en un MP4 aparte.",
            Module::ImageAudio => "Da vida a una imagen con efectos sincronizados con una pista de audio.",
            Module::Gif => "Convierte un GIF en sticker respetando sus fotogramas, tiempos y repeticiones.",
        }
    }
    pub fn color(self) -> Color32 {
        match self {
            Module::Video => theme::MAYA,
            Module::ImageAudio => theme::CORAL,
            Module::Gif => theme::GIF,
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Module::Video => "🎬",
            Module::ImageAudio => "🖼",
            Module::Gif => "🎞",
        }
    }
    pub fn accepts(self, role: FileRole) -> bool {
        match self {
            Module::Video => role == FileRole::Video,
            Module::ImageAudio => matches!(role, FileRole::Image | FileRole::Audio),
            Module::Gif => matches!(role, FileRole::Gif | FileRole::Audio),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LoadTarget {
    Media,
    Audio,
}

type ImageLoad = Result<(PathBuf, image::RgbaImage, (u32, u32)), String>;

pub struct Project {
    pub module: Module,
    pub media: Option<MediaInfo>,
    pub image: Option<PathBuf>,
    pub image_tex: Option<TextureHandle>,
    pub image_dims: (u32, u32),
    pub audio: Option<MediaInfo>,
    pub edit: EditSettings,
    pub anim: AnimSettings,
    pub view_profile: Profile,
    pub selected: HashSet<Profile>,
    pub out_name: String,
    pub out_dir: PathBuf,
    pub thumbs: Vec<TextureHandle>,
    thumbs_task: Option<Task<Result<PreviewClip, EngineError>>>,
    pub wave: Vec<f32>,
    wave_task: Option<Task<Vec<f32>>>,
    load_tasks: Vec<(LoadTarget, Task<Result<MediaInfo, EngineError>>)>,
    image_task: Option<Task<ImageLoad>>,
    pub preview: Option<PreviewView>,
    preview_task: Option<Task<Result<PreviewClip, EngineError>>>,
    preview_key: String,
    preview_due: Option<f64>,
    pub preview_error: Option<String>,
    pub status: Option<(String, bool)>,
    pub results: Vec<ExportResult>,
    pub result_view: Option<PreviewView>,
    result_task: Option<Task<Result<PreviewClip, EngineError>>>,
}

impl Project {
    pub fn new(module: Module, settings: &Settings) -> Self {
        let mut edit = EditSettings { quality: settings.quality, max_side: settings.video_max_side, ..Default::default() };
        let mut selected = HashSet::new();
        selected.insert(Profile::StickerWebp);
        match module {
            Module::Video => {}
            Module::ImageAudio => {
                edit.aspect = Aspect::Square;
                selected.insert(Profile::VideoMp4);
            }
            Module::Gif => {
                edit.max_side = 480;
                edit.keep_timing = true;
            }
        }
        Project {
            module,
            media: None,
            image: None,
            image_tex: None,
            image_dims: (0, 0),
            audio: None,
            edit,
            anim: AnimSettings::default(),
            view_profile: Profile::StickerWebp,
            selected,
            out_name: String::new(),
            out_dir: settings.output_dir.clone(),
            thumbs: vec![],
            thumbs_task: None,
            wave: vec![],
            wave_task: None,
            load_tasks: vec![],
            image_task: None,
            preview: None,
            preview_task: None,
            preview_key: String::new(),
            preview_due: None,
            preview_error: None,
            status: None,
            results: vec![],
            result_view: None,
            result_task: None,
        }
    }

    pub fn ready(&self) -> bool {
        match self.module {
            Module::ImageAudio => self.image.is_some(),
            _ => self.media.is_some(),
        }
    }

    /// Hay trabajo de fondo pendiente (carga, miniaturas, vista previa).
    pub fn busy(&self) -> bool {
        self.loading()
            || self.thumbs_task.is_some()
            || self.wave_task.is_some()
            || self.preview_task.is_some()
            || self.preview_due.is_some()
            || self.result_task.is_some()
    }

    pub fn loading(&self) -> bool {
        !self.load_tasks.is_empty() || self.image_task.is_some()
    }

    pub fn source_path(&self) -> Option<PathBuf> {
        match self.module {
            Module::ImageAudio => self.image.clone(),
            _ => self.media.as_ref().map(|m| m.path.clone()),
        }
    }

    pub fn source_has_audio(&self) -> bool {
        self.audio.is_some() || self.media.as_ref().map(|m| m.has_audio()).unwrap_or(false)
    }

    pub fn timeline_duration(&self) -> f64 {
        match self.module {
            Module::ImageAudio => self.audio.as_ref().map(|a| a.duration).unwrap_or(self.edit.duration),
            _ => self.media.as_ref().map(|m| m.duration).unwrap_or(0.0),
        }
    }

    pub fn request(&self, profile: Profile, overwrite: bool) -> Option<ExportRequest> {
        let visual = match self.module {
            Module::ImageAudio => Visual::Image { path: self.image.clone()?, anim: self.anim.clone() },
            _ => Visual::Media(self.media.clone()?),
        };
        let audio = match self.module {
            Module::Video => None,
            _ => self.audio.clone(),
        };
        Some(ExportRequest {
            visual,
            audio,
            edit: self.edit.clone(),
            profile,
            output: self.output_path(profile),
            overwrite,
        })
    }

    pub fn profile_available(&self, p: Profile) -> bool {
        if !self.ready() {
            return false;
        }
        match p {
            Profile::StickerSound => self.edit.audio_enabled && self.source_has_audio(),
            _ => true,
        }
    }

    pub fn audio_plan_for_listening(&self) -> Option<AudioPlan> {
        self.request(Profile::VideoMp4, false)?.audio_plan()
    }

    fn clean_name(&self) -> String {
        let n: String = self
            .out_name
            .trim()
            .chars()
            .map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '_' } else { c })
            .collect();
        if n.is_empty() { "awilmaka".into() } else { n.chars().take(100).collect() }
    }

    pub fn output_path(&self, p: Profile) -> PathBuf {
        self.out_dir.join(format!("{}{}.{}", self.clean_name(), p.suffix(), p.extension()))
    }

    pub fn bump_name(&mut self) {
        let base = self.clean_name();
        for n in 2..1000 {
            self.out_name = format!("{base}_{n}");
            if !self.selected.iter().any(|p| self.output_path(*p).exists()) {
                return;
            }
        }
    }

    pub fn set_results(&mut self, ctx: &egui::Context, tools: Option<Arc<Tools>>, results: Vec<ExportResult>) {
        self.results = results;
        self.result_view = None;
        let pick = self
            .results
            .iter()
            .find(|r| r.profile == Profile::StickerWebp)
            .or_else(|| self.results.iter().find(|r| r.profile != Profile::StickerSound))
            .map(|r| r.output.clone());
        if let (Some(path), Some(tools)) = (pick, tools) {
            self.result_task = Some(Task::spawn(ctx, move |_| decode_result(&tools, &path, 256)));
        }
    }

    pub fn load_file(&mut self, ctx: &egui::Context, tools: &Arc<Tools>, path: &Path) {
        if let Err(e) = files::check_input(path) {
            self.status = Some((e, true));
            return;
        }
        let role = files::role_of(path);
        let Some(role) = role.filter(|r| self.module.accepts(*r)) else {
            self.status = Some(("Este módulo no admite ese tipo de archivo.".into(), true));
            return;
        };
        self.status = None;
        let target = match role {
            FileRole::Image => {
                let p = path.to_path_buf();
                self.image_task = Some(Task::spawn(ctx, move |_| {
                    let img = image::open(&p).map_err(|e| format!("No se pudo abrir la imagen: {e}"))?;
                    let dims = (img.width(), img.height());
                    let small = img.thumbnail(640, 640).to_rgba8();
                    Ok((p, small, dims))
                }));
                return;
            }
            FileRole::Audio => LoadTarget::Audio,
            _ => LoadTarget::Media,
        };
        let t = tools.clone();
        let p = path.to_path_buf();
        self.load_tasks.push((target, Task::spawn(ctx, move |_| probe(&t, &p))));
    }

    pub fn clear_audio(&mut self) {
        self.audio = None;
        self.wave.clear();
        if self.module == Module::ImageAudio {
            self.edit.start = 0.0;
            self.edit.end = 0.0;
        }
        self.selected.remove(&Profile::StickerSound);
    }

    fn set_default_name(&mut self, p: &Path) {
        if self.out_name.is_empty() || self.module != Module::ImageAudio {
            self.out_name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("awilmaka").chars().take(60).collect();
        }
    }

    /// Procesa tareas terminadas y avanza las animaciones. Devuelve true si hay algo animándose.
    pub fn poll(&mut self, ctx: &egui::Context, tools: Option<&Tools>, dt: f32) -> bool {
        let mut busy = false;
        // Carga de archivos.
        let mut i = 0;
        while i < self.load_tasks.len() {
            if let Some(res) = self.load_tasks[i].1.take() {
                let (target, _) = self.load_tasks.remove(i);
                match res {
                    Ok(info) => self.on_loaded(ctx, tools, target, info),
                    Err(e) => self.status = Some((e.to_string(), true)),
                }
            } else {
                i += 1;
                busy = true;
            }
        }
        if let Some(t) = &self.image_task {
            busy = true;
            if let Some(res) = t.take() {
                self.image_task = None;
                match res {
                    Ok((p, small, dims)) => {
                        let ci = egui::ColorImage::from_rgba_unmultiplied([small.width() as usize, small.height() as usize], small.as_raw());
                        self.image_tex = Some(ctx.load_texture("source-image", ci, TextureOptions::LINEAR));
                        self.image_dims = dims;
                        self.set_default_name(&p);
                        self.image = Some(p);
                        self.results.clear();
                        self.result_view = None;
                    }
                    Err(e) => self.status = Some((e, true)),
                }
            }
        }
        if let Some(t) = &self.thumbs_task {
            if let Some(res) = t.take() {
                self.thumbs_task = None;
                if let Ok(clip) = res {
                    self.thumbs = clip
                        .frames
                        .iter()
                        .enumerate()
                        .map(|(i, f)| {
                            let ci = egui::ColorImage::from_rgba_unmultiplied([clip.w as usize, clip.h as usize], f);
                            ctx.load_texture(format!("thumb-{:?}-{i}", self.module), ci, TextureOptions::LINEAR)
                        })
                        .collect();
                }
            }
        }
        if let Some(t) = &self.wave_task {
            if let Some(w) = t.take() {
                self.wave_task = None;
                self.wave = w;
            }
        }
        // Vista previa con espera breve tras cada cambio.
        if self.ready() {
            let key = serde_json::to_string(&(&self.edit, &self.anim, self.view_profile, self.source_path(), self.audio.as_ref().map(|a| &a.path)))
                .unwrap_or_default();
            let now = ctx.input(|i| i.time);
            if key != self.preview_key {
                self.preview_key = key;
                self.preview_due = Some(now + 0.35);
            }
            if let (Some(due), Some(tools)) = (self.preview_due, tools) {
                if now >= due {
                    self.preview_due = None;
                    if let Some(old) = &self.preview_task {
                        old.ctl.cancel();
                    }
                    if let Some(req) = self.request(self.view_profile, false) {
                        let tools = tools.clone();
                        self.preview_task = Some(Task::spawn(ctx, move |ctl| preview(&tools, &req, 288, ctl)));
                    }
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(due - now));
                }
            }
        }
        if let Some(t) = &self.preview_task {
            busy = true;
            if let Some(res) = t.take() {
                self.preview_task = None;
                match res {
                    Ok(clip) => {
                        let (playing, tt) = self.preview.as_ref().map(|v| (v.playing, v.t)).unwrap_or((true, 0.0));
                        let mut v = PreviewView::from_clip(ctx, &format!("prev-{:?}", self.module), clip);
                        v.playing = playing;
                        v.t = tt;
                        self.preview = Some(v);
                        self.preview_error = None;
                    }
                    Err(e) if e.cancelled => {}
                    Err(e) => self.preview_error = Some(e.to_string()),
                }
            }
        }
        if let Some(t) = &self.result_task {
            if let Some(res) = t.take() {
                self.result_task = None;
                if let Ok(clip) = res {
                    self.result_view = Some(PreviewView::from_clip(ctx, &format!("res-{:?}", self.module), clip));
                }
            }
        }
        let mut anim = false;
        if let Some(v) = self.preview.as_mut() {
            v.advance(dt);
            anim |= v.playing;
        }
        if let Some(v) = self.result_view.as_mut() {
            v.advance(dt);
            anim |= v.playing;
        }
        busy || anim
    }

    fn on_loaded(&mut self, ctx: &egui::Context, tools: Option<&Tools>, target: LoadTarget, info: MediaInfo) {
        let Some(tools) = tools.cloned() else { return };
        match target {
            LoadTarget::Media => {
                if info.video.is_none() {
                    self.status = Some(("El archivo no contiene imagen de video.".into(), true));
                    return;
                }
                self.edit.start = 0.0;
                self.edit.end = info.duration;
                self.edit.speed = 1.0;
                self.set_default_name(&info.path);
                self.thumbs.clear();
                self.wave.clear();
                self.results.clear();
                self.result_view = None;
                self.preview = None;
                let m = info.clone();
                let t2 = tools.clone();
                self.thumbs_task = Some(Task::spawn(ctx, move |_| thumbnails(&t2, &m, 12, 64)));
                if info.has_audio() {
                    let p = info.path.clone();
                    let t3 = tools.clone();
                    self.wave_task = Some(Task::spawn(ctx, move |_| awilmaka::engine::export::waveform(&t3, &p, 160)));
                } else {
                    self.selected.remove(&Profile::StickerSound);
                }
                if self.module == Module::Gif {
                    self.edit.loops = info.loop_count.map(|l| l as u32).unwrap_or(0);
                }
                // Video con audio: ofrecer de entrada el MP4 con audio junto al sticker.
                if self.module == Module::Video && info.has_audio() {
                    self.selected.insert(Profile::VideoMp4);
                }
                self.media = Some(info);
            }
            LoadTarget::Audio => {
                if info.audio.is_none() {
                    self.status = Some(("El archivo no contiene audio.".into(), true));
                    return;
                }
                if self.module == Module::ImageAudio {
                    self.edit.start = 0.0;
                    self.edit.end = info.duration;
                }
                if self.module == Module::Gif {
                    self.selected.insert(Profile::VideoMp4);
                }
                let p = info.path.clone();
                self.wave_task = Some(Task::spawn(ctx, move |_| awilmaka::engine::export::waveform(&tools, &p, 160)));
                self.audio = Some(info);
            }
        }
    }
}

#[derive(Default)]
struct Actions {
    export: bool,
    listen: bool,
    stop_sound: bool,
    cancel: bool,
    load: Option<PathBuf>,
    open_editor: bool,
    goto_module: Option<Module>,
}

fn pick_file(role: FileRole) -> Option<PathBuf> {
    rfd::FileDialog::new().add_filter(role.label(), role.extensions()).pick_file()
}

fn module_header(ui: &mut egui::Ui, pal: &theme::Palette, m: Module, title: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(46.0, 46.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 12.0, m.color().gamma_multiply(0.2));
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, m.icon(), egui::FontId::proportional(22.0), m.color());
        ui.vertical(|ui| {
            ui.label(RichText::new(title).size(24.0).strong().color(pal.text));
            ui.label(RichText::new(m.subtitle()).size(13.0).color(pal.muted));
        });
    });
    ui.add_space(14.0);
}

/// Zona de importación con arrastrar y soltar o explorador de archivos.
fn drop_zone(ui: &mut egui::Ui, pal: &theme::Palette, color: Color32, icon: &str, title: &str, formats: &str, height: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), egui::Sense::click());
    let p = ui.painter();
    let fill = if resp.hovered() { pal.card_hover } else { pal.card };
    p.rect_filled(rect, 14.0, fill);
    let dash = egui::Shape::dashed_line(
        &[rect.left_top() + vec2(14.0, 0.5), rect.right_top() + vec2(-14.0, 0.5)],
        egui::Stroke::new(1.5, color.gamma_multiply(0.6)),
        8.0,
        6.0,
    );
    p.extend(dash);
    p.rect_stroke(rect, 14.0, egui::Stroke::new(1.5, color.gamma_multiply(if resp.hovered() { 0.9 } else { 0.45 })), egui::StrokeKind::Inside);
    let c = rect.center();
    p.circle_filled(c - vec2(0.0, 34.0), 26.0, color.gamma_multiply(0.18));
    p.text(c - vec2(0.0, 34.0), egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(24.0), color);
    p.text(c + vec2(0.0, 6.0), egui::Align2::CENTER_CENTER, title, egui::FontId::proportional(16.0), pal.text);
    p.text(c + vec2(0.0, 28.0), egui::Align2::CENTER_CENTER, "Arrastra el archivo aquí o haz clic para buscarlo", egui::FontId::proportional(12.5), pal.muted);
    p.text(c + vec2(0.0, 48.0), egui::Align2::CENTER_CENTER, formats, egui::FontId::proportional(11.5), color.gamma_multiply(0.9));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn status_line(ui: &mut egui::Ui, status: &Option<(String, bool)>) {
    if let Some((msg, err)) = status {
        let color = if *err { theme::ERR } else { theme::OK };
        egui::Frame::new()
            .fill(color.gamma_multiply(0.12))
            .stroke(egui::Stroke::new(1.0, color.gamma_multiply(0.6)))
            .corner_radius(8)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(format!("{} {msg}", if *err { "✖" } else { "✔" })).color(color));
            });
    }
}

const SIDES: [u32; 6] = [360, 480, 540, 720, 1080, 1280];
const FPS: [f64; 8] = [0.0, 8.0, 10.0, 12.0, 15.0, 20.0, 24.0, 30.0];

/// Controles de edición. `full = true` muestra todas las herramientas del editor.
fn edit_controls(ui: &mut egui::Ui, pal: &theme::Palette, proj: &mut Project, full: bool, act: &mut Actions, playing: bool) {
    let m = proj.module;
    let total = proj.timeline_duration();
    let has_audio = proj.source_has_audio();
    ui.spacing_mut().slider_width = (ui.available_width() - 330.0).clamp(90.0, 220.0);
    egui::Grid::new(("edit-grid", m.index(), full)).num_columns(2).spacing([14.0, 10.0]).show(ui, |ui| {
        let trim_label = if m == Module::ImageAudio { "Recorte del audio" } else { "Recorte" };
        if m != Module::ImageAudio || proj.audio.is_some() {
            ui.label(trim_label);
            ui.horizontal(|ui| {
                let end_eff = if proj.edit.end <= 0.0 { total } else { proj.edit.end };
                let mut start = proj.edit.start;
                let mut end = end_eff;
                ui.label(RichText::new("Inicio").color(pal.muted));
                if ui.add(egui::DragValue::new(&mut start).range(0.0..=(end - 0.1).max(0.0)).speed(0.05).suffix(" s").max_decimals(2)).changed() {
                    proj.edit.start = start;
                }
                ui.label(RichText::new("Final").color(pal.muted));
                if ui.add(egui::DragValue::new(&mut end).range((start + 0.1)..=total.max(0.1)).speed(0.05).suffix(" s").max_decimals(2)).changed() {
                    proj.edit.end = end;
                }
                if ui.small_button("Todo").on_hover_text("Usar el archivo completo").clicked() {
                    proj.edit.start = 0.0;
                    proj.edit.end = total;
                }
            });
            ui.end_row();
        } else {
            ui.label("Duración");
            ui.add(egui::Slider::new(&mut proj.edit.duration, 1.0..=30.0).suffix(" s").step_by(0.5));
            ui.end_row();
        }
        if m != Module::ImageAudio {
            ui.label("Velocidad");
            ui.horizontal(|ui| {
                ui.add(egui::Slider::new(&mut proj.edit.speed, 0.25..=4.0).logarithmic(true).suffix("x").max_decimals(2));
                if ui.small_button("1x").on_hover_text("Velocidad normal").clicked() {
                    proj.edit.speed = 1.0;
                }
            });
            ui.end_row();
        }
        let out = proj.request(Profile::StickerWebp, false).map(|r| r.visual_duration()).unwrap_or(0.0);
        ui.label("Duración resultante");
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{:.2} s", out)).strong());
            if out > wa::STICKER_MAX_DURATION_S && proj.selected.contains(&Profile::StickerWebp) {
                widgets::badge(ui, "EL STICKER SE RECORTARÁ A 10 s", theme::WARN);
            }
        });
        ui.end_row();

        ui.label("Encuadre");
        egui::ComboBox::from_id_salt(("fit", m.index(), full)).selected_text(proj.edit.fit.label()).show_ui(ui, |ui| {
            for f in Fit::ALL {
                ui.selectable_value(&mut proj.edit.fit, f, f.label());
            }
        });
        ui.end_row();

        if full {
            ui.label("Relación de aspecto");
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(("aspect", m.index())).selected_text(proj.edit.aspect.label()).show_ui(ui, |ui| {
                    for a in Aspect::ALL {
                        ui.selectable_value(&mut proj.edit.aspect, a, a.label());
                    }
                })
                .response
                .on_hover_text("Para el video MP4 y el GIF. El sticker siempre mide 512x512.");
                ui.label(RichText::new("video y GIF").size(11.5).color(pal.muted));
            });
            ui.end_row();
            ui.label("Tamaño (lado mayor)");
            egui::ComboBox::from_id_salt(("side", m.index())).selected_text(format!("{} px", proj.edit.max_side)).show_ui(ui, |ui| {
                for s in SIDES {
                    ui.selectable_value(&mut proj.edit.max_side, s, format!("{s} px"));
                }
            });
            ui.end_row();
            ui.label("Fotogramas por segundo");
            egui::ComboBox::from_id_salt(("fps", m.index()))
                .selected_text(if proj.edit.fps <= 0.0 { "Automático".to_string() } else { format!("{:.0} fps", proj.edit.fps) })
                .show_ui(ui, |ui| {
                    for f in FPS {
                        let l = if f <= 0.0 { "Automático".to_string() } else { format!("{f:.0} fps") };
                        ui.selectable_value(&mut proj.edit.fps, f, l);
                    }
                });
            ui.end_row();
            ui.label("Repetición");
            egui::ComboBox::from_id_salt(("loops", m.index()))
                .selected_text(match proj.edit.loops {
                    0 => "Infinita".to_string(),
                    1 => "Una vez".to_string(),
                    n => format!("{n} veces"),
                })
                .show_ui(ui, |ui| {
                    for (v, l) in [(0u32, "Infinita"), (1, "Una vez"), (2, "2 veces"), (3, "3 veces"), (5, "5 veces")] {
                        ui.selectable_value(&mut proj.edit.loops, v, l);
                    }
                })
                .response
                .on_hover_text("Sticker y GIF: número de ciclos. MP4: cuántas veces se repite el fragmento.");
            ui.end_row();
            ui.label("Perfil de optimización");
            ui.horizontal(|ui| {
                for q in QualityPreset::ALL {
                    ui.selectable_value(&mut proj.edit.quality, q, q.label());
                }
            });
            ui.end_row();
            ui.label("Fondo del video");
            ui.horizontal(|ui| {
                ui.color_edit_button_srgb(&mut proj.edit.background)
                    .on_hover_text("Relleno de los márgenes del MP4. El sticker y el GIF usan transparencia.");
                ui.label(RichText::new("márgenes del MP4").size(11.5).color(pal.muted));
            });
            ui.end_row();
            if m == Module::Gif {
                ui.label("Tiempos del GIF");
                ui.checkbox(&mut proj.edit.keep_timing, "Conservar tiempos originales")
                    .on_hover_text("Mantiene la duración de cada fotograma del GIF (si no cambias velocidad ni fps).");
                ui.end_row();
            }
        }

        ui.label("Audio");
        ui.horizontal(|ui| {
            if has_audio {
                let label = if m == Module::Video { "Conservar el audio original en el MP4" } else { "Usar el audio" };
                ui.checkbox(&mut proj.edit.audio_enabled, label);
            } else {
                ui.label(RichText::new("Sin audio").color(pal.muted));
            }
        });
        ui.end_row();
        if has_audio {
            ui.label("Volumen");
            ui.horizontal(|ui| {
                let mut pct = proj.edit.volume * 100.0;
                if ui.add_enabled(proj.edit.audio_enabled, egui::Slider::new(&mut pct, 0.0..=200.0).suffix(" %").max_decimals(0)).changed() {
                    proj.edit.volume = pct / 100.0;
                }
                if playing {
                    if ui.button("⏹ Detener").clicked() {
                        act.stop_sound = true;
                    }
                } else if ui.add_enabled(proj.edit.audio_enabled, egui::Button::new("🔊 Escuchar")).clicked() {
                    act.listen = true;
                }
            });
            ui.end_row();
        }
    });
}

fn effects_controls(ui: &mut egui::Ui, pal: &theme::Palette, proj: &mut Project) {
    let a = &mut proj.anim;
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut a.zoom, "Zoom progresivo");
        ui.checkbox(&mut a.bounce, "Rebote");
        ui.checkbox(&mut a.camera, "Movimiento de cámara");
        ui.checkbox(&mut a.pulse, "Pulso con el audio");
        ui.checkbox(&mut a.fade_in, "Fade in");
        ui.checkbox(&mut a.fade_out, "Fade out");
    });
    egui::Grid::new("fx-grid").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
        ui.label("Movimiento horizontal");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut a.pan_x, 0, "Ninguno");
            ui.selectable_value(&mut a.pan_x, -1, "⬅ Izquierda");
            ui.selectable_value(&mut a.pan_x, 1, "Derecha ➡");
        });
        ui.end_row();
        ui.label("Movimiento vertical");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut a.pan_y, 0, "Ninguno");
            ui.selectable_value(&mut a.pan_y, -1, "⬆ Arriba");
            ui.selectable_value(&mut a.pan_y, 1, "Abajo ⬇");
        });
        ui.end_row();
        ui.label("Animación de entrada");
        egui::ComboBox::from_id_salt("entrance").selected_text(a.entrance.label()).show_ui(ui, |ui| {
            for e in Entrance::ALL {
                ui.selectable_value(&mut a.entrance, e, e.label());
            }
        });
        ui.end_row();
        ui.label("Animación de salida");
        egui::ComboBox::from_id_salt("exit").selected_text(a.exit.label()).show_ui(ui, |ui| {
            for e in Exit::ALL {
                ui.selectable_value(&mut a.exit, e, e.label());
            }
        });
        ui.end_row();
        ui.label("Intensidad");
        ui.add(egui::Slider::new(&mut a.intensity, 0.2..=2.0).max_decimals(1));
        ui.end_row();
    });
    if a.first_frame_incomplete() && proj.selected.contains(&Profile::StickerWebp) {
        ui.label(
            RichText::new("⚠ WhatsApp detiene los stickers en el primer fotograma: con entrada o fade in, ese fotograma no muestra la imagen completa.")
                .size(12.0)
                .color(theme::WARN),
        );
    }
    if a.pulse && proj.audio.is_none() {
        ui.label(RichText::new("El pulso necesita una pista de audio.").size(12.0).color(pal.muted));
    }
}

impl App {
    fn job_info(&self, m: Module) -> Option<(f32, String, usize, usize)> {
        let j = self.export_job.as_ref().filter(|j| j.module == m)?;
        let pr = j.task.ctl.get();
        Some((pr.fraction, pr.stage, j.index.load(Ordering::SeqCst), j.profiles.len()))
    }

    fn handle_actions(&mut self, ctx: &egui::Context, m: Module, act: Actions) {
        if let Some(p) = act.load {
            if let Some(t) = self.tools.clone() {
                self.project_mut(m).load_file(ctx, &t, &p);
            } else {
                self.toast(ctx, "Falta FFmpeg: configúralo en Configuración.", theme::ERR);
            }
        }
        if act.export {
            self.request_export(ctx, m);
        }
        if act.listen {
            self.play_sound(ctx, m);
        }
        if act.stop_sound {
            self.player = None;
        }
        if act.cancel {
            if let Some(j) = &self.export_job {
                j.task.ctl.cancel();
            }
        }
        if act.open_editor {
            self.active = m;
            self.page = super::Page::Editor;
        }
        if let Some(g) = act.goto_module {
            self.active = g;
            self.page = super::Page::Module(g);
        }
    }

    pub fn module_page(&mut self, ui: &mut egui::Ui, m: Module) {
        let pal = self.pal();
        let dark = self.settings.dark_mode;
        let ctx = ui.ctx().clone();
        let job = self.job_info(m);
        let busy = self.export_job.is_some();
        let playing = self.player.as_ref().map(|p| p.module == m).unwrap_or(false);
        let mut act = Actions::default();
        module_header(ui, &pal, m, m.title());
        let proj = &mut self.projects[m.index()];

        if !proj.ready() {
            let loading = proj.loading();
            match m {
                Module::Video => {
                    if drop_zone(ui, &pal, m.color(), "🎬", "Importa un video", "MP4 · MOV · WEBM · MKV · AVI y otros formatos de FFmpeg", 260.0) {
                        act.load = pick_file(FileRole::Video);
                    }
                }
                Module::Gif => {
                    if drop_zone(ui, &pal, m.color(), "🎞", "Importa un GIF animado", "GIF", 260.0) {
                        act.load = pick_file(FileRole::Gif);
                    }
                }
                Module::ImageAudio => {
                    ui.columns(2, |c| {
                        if drop_zone(&mut c[0], &pal, m.color(), "🖼", "1. Elige una imagen", "PNG · JPG · JPEG · WEBP", 240.0) {
                            act.load = pick_file(FileRole::Image);
                        }
                        let t = match &proj.audio {
                            Some(a) => format!("✔ {}", a.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()),
                            None => "2. Añade audio (opcional)".into(),
                        };
                        if drop_zone(&mut c[1], &pal, theme::SOUND, "🎵", &t, "MP3 · WAV · AAC · M4A · OGG", 240.0) {
                            act.load = pick_file(FileRole::Audio);
                        }
                    });
                }
            }
            if loading {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Analizando el archivo…");
                });
            }
            ui.add_space(10.0);
            status_line(ui, &proj.status);
            ui.add_space(14.0);
            widgets::card(ui, &pal, |ui| {
                ui.set_width(ui.available_width());
                widgets::section_title(ui, &pal, "Qué vas a obtener", "");
                ui.horizontal_wrapped(|ui| {
                    for p in [Profile::StickerWebp, Profile::VideoMp4, Profile::Gif, Profile::StickerSound] {
                        widgets::badge(ui, &format!("{} {} · {}", theme::profile_icon(p), p.label(), theme::audio_badge(p).0), theme::profile_color(p));
                    }
                });
                widgets::muted(ui, &pal, "El sticker WebP nunca lleva sonido. Si tu archivo tiene audio, Awilmaka lo conserva en el video MP4 o en un sonido de sticker aparte.");
            });
            self.handle_actions(&ctx, m, act);
            return;
        }

        let avail = ui.available_width();
        let left_w = (avail * 0.46).clamp(340.0, 560.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(left_w);
                preview_card(ui, &pal, dark, proj, &mut act, left_w);
                ui.add_space(12.0);
                timeline_card(ui, &pal, proj);
                ui.add_space(12.0);
                results_card(ui, &pal, dark, proj, &ctx);
            });
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 36.0);
                source_card(ui, &pal, proj, &mut act);
                ui.add_space(12.0);
                widgets::card(ui, &pal, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        widgets::section_title(ui, &pal, "Edición rápida", "");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("✏ Abrir en el editor").clicked() {
                                act.open_editor = true;
                            }
                        });
                    });
                    edit_controls(ui, &pal, proj, false, &mut act, playing);
                });
                if m == Module::ImageAudio {
                    ui.add_space(12.0);
                    widgets::card(ui, &pal, |ui| {
                        ui.set_width(ui.available_width());
                        widgets::section_title(ui, &pal, "Efectos de animación", "Se sincronizan con la duración del audio");
                        effects_controls(ui, &pal, proj);
                    });
                }
                ui.add_space(12.0);
                export_card(ui, &pal, proj, &mut act, job.clone(), busy);
            });
        });
        self.handle_actions(&ctx, m, act);
    }

    pub fn editor_page(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        let dark = self.settings.dark_mode;
        let ctx = ui.ctx().clone();
        let m = self.active;
        let job = self.job_info(m);
        let busy = self.export_job.is_some();
        let playing = self.player.as_ref().map(|p| p.module == m).unwrap_or(false);
        let mut act = Actions::default();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Editor multimedia").size(24.0).strong().color(pal.text));
            ui.add_space(16.0);
            for mm in Module::ALL {
                let ready = self.projects[mm.index()].ready();
                let txt = format!("{} {}{}", mm.icon(), mm.title(), if ready { "" } else { " (vacío)" });
                if ui.selectable_label(self.active == mm, txt).clicked() {
                    self.active = mm;
                }
            }
        });
        ui.label(RichText::new("Recorte, velocidad, tamaño, relación de aspecto, volumen, repetición y perfiles de optimización con vista previa del resultado.").size(13.0).color(pal.muted));
        ui.add_space(14.0);
        let m = self.active;
        let proj = &mut self.projects[m.index()];
        if !proj.ready() {
            widgets::card(ui, &pal, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Este proyecto está vacío").size(16.0).strong());
                widgets::muted(ui, &pal, "Importa un archivo para empezar a editar.");
                ui.add_space(6.0);
                if widgets::primary_button(ui, &format!("Ir a {}", m.title()), m.color(), true).clicked() {
                    act.goto_module = Some(m);
                }
            });
            self.handle_actions(&ctx, m, act);
            return;
        }
        let avail = ui.available_width();
        let left_w = (avail * 0.5).clamp(360.0, 640.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(left_w);
                preview_card(ui, &pal, dark, proj, &mut act, left_w);
            });
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 36.0);
                widgets::card(ui, &pal, |ui| {
                    ui.set_width(ui.available_width());
                    widgets::section_title(ui, &pal, "Herramientas", "");
                    edit_controls(ui, &pal, proj, true, &mut act, playing);
                });
                if m == Module::ImageAudio {
                    ui.add_space(12.0);
                    widgets::card(ui, &pal, |ui| {
                        ui.set_width(ui.available_width());
                        widgets::section_title(ui, &pal, "Efectos de animación", "");
                        effects_controls(ui, &pal, proj);
                    });
                }
            });
        });
        ui.add_space(12.0);
        timeline_card(ui, &pal, proj);
        ui.add_space(12.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(left_w);
                results_card(ui, &pal, dark, proj, &ctx);
                if proj.results.is_empty() {
                    widgets::card(ui, &pal, |ui| {
                        ui.set_width(left_w - 34.0);
                        widgets::section_title(ui, &pal, "Resultado", "");
                        widgets::muted(ui, &pal, "Aquí verás el archivo exportado con su validación automática.");
                    });
                }
            });
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 36.0);
                export_card(ui, &pal, proj, &mut act, job, busy);
            });
        });
        self.handle_actions(&ctx, m, act);
    }
}

fn preview_card(ui: &mut egui::Ui, pal: &theme::Palette, dark: bool, proj: &mut Project, act: &mut Actions, width: f32) {
    widgets::card(ui, pal, |ui| {
        ui.set_width(width - 34.0);
        ui.horizontal(|ui| {
            widgets::section_title(ui, pal, "Vista previa", "");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if proj.preview_task.is_some() {
                    ui.spinner();
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Ver como:").color(pal.muted));
            for p in [Profile::StickerWebp, Profile::VideoMp4, Profile::Gif] {
                let sel = proj.view_profile == p;
                let short = match p {
                    Profile::StickerWebp => "Sticker",
                    Profile::VideoMp4 => "Video MP4",
                    _ => "GIF",
                };
                let txt = RichText::new(format!("{} {short}", theme::profile_icon(p))).color(if sel { theme::profile_color(p) } else { pal.muted });
                if ui.selectable_label(sel, txt).clicked() {
                    proj.view_profile = p;
                }
            }
        });
        ui.add_space(6.0);
        let has_audio = proj.source_has_audio() && proj.edit.audio_enabled;
        let max = vec2(ui.available_width(), 340.0);
        match proj.preview.as_mut() {
            Some(v) => {
                if widgets::preview_player(ui, pal, dark, v, max, has_audio) {
                    act.listen = true;
                }
            }
            None => {
                let (rect, _) = ui.allocate_exact_size(vec2(max.x, 260.0), egui::Sense::hover());
                widgets::checkerboard(&ui.painter_at(rect), rect, dark);
                if let (Some(tex), Module::ImageAudio) = (&proj.image_tex, proj.module) {
                    let s = tex.resolution_vec2();
                    let k = (rect.width() / s.x).min(rect.height() / s.y);
                    let r = egui::Rect::from_center_size(rect.center(), s * k);
                    ui.painter().image(tex.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                } else {
                    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "Generando vista previa…", egui::FontId::proportional(14.0), pal.muted);
                }
            }
        }
        if let Some(e) = &proj.preview_error {
            ui.label(RichText::new(format!("✖ {e}")).color(theme::ERR).size(12.0));
        }
        let note = match proj.view_profile {
            Profile::StickerWebp => "Sticker 512x512 con fondo transparente. Sin audio.",
            Profile::VideoMp4 => "Video con el tamaño y relación de aspecto elegidos. Con audio.",
            _ => "GIF con transparencia. Sin audio.",
        };
        widgets::muted(ui, pal, note);
    });
}

fn timeline_card(ui: &mut egui::Ui, pal: &theme::Palette, proj: &mut Project) {
    widgets::card(ui, pal, |ui| {
        ui.set_width(ui.available_width());
        let total = proj.timeline_duration();
        let title = if proj.module == Module::ImageAudio { "Línea de tiempo del audio" } else { "Línea de tiempo" };
        let start = proj.edit.start;
        let end = if proj.edit.end <= 0.0 { total } else { proj.edit.end };
        widgets::section_title(
            ui,
            pal,
            title,
            &format!("Arrastra las asas para elegir el fragmento · {} → {} ({:.2} s)", fmt_time(start), fmt_time(end), end - start),
        );
        if proj.module == Module::ImageAudio && proj.audio.is_none() {
            widgets::muted(ui, pal, "Sin audio: la duración se ajusta con el control «Duración».");
            return;
        }
        let playhead = proj.preview.as_ref().map(|v| {
            let d = v.duration().max(0.001);
            let frac = (v.t % d) / d;
            let seg = end - start;
            start + seg * frac as f64
        });
        let color = proj.module.color();
        let (mut s, mut e) = (proj.edit.start, proj.edit.end);
        if widgets::timeline(ui, pal, total, &mut s, &mut e, &proj.thumbs, &proj.wave, playhead, color) {
            proj.edit.start = s;
            proj.edit.end = e;
        }
    });
}

fn source_card(ui: &mut egui::Ui, pal: &theme::Palette, proj: &mut Project, act: &mut Actions) {
    widgets::card(ui, pal, |ui| {
        ui.set_width(ui.available_width());
        widgets::section_title(ui, pal, "Archivo de origen", "");
        let name_of = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        match proj.module {
            Module::ImageAudio => {
                if let Some(p) = &proj.image {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("🖼 {}", name_of(p))).strong());
                        ui.label(RichText::new(format!("{}x{}", proj.image_dims.0, proj.image_dims.1)).color(pal.muted));
                        if ui.small_button("Cambiar").clicked() {
                            act.load = pick_file(FileRole::Image);
                        }
                    });
                }
                ui.horizontal(|ui| match &proj.audio {
                    Some(a) => {
                        ui.label(RichText::new(format!("🎵 {}", name_of(&a.path))).strong());
                        ui.label(RichText::new(a.summary()).size(12.0).color(pal.muted));
                        if ui.small_button("Cambiar").clicked() {
                            act.load = pick_file(FileRole::Audio);
                        }
                        if ui.small_button("Quitar").clicked() {
                            proj.clear_audio();
                        }
                    }
                    None => {
                        ui.label(RichText::new("Sin audio").color(pal.muted));
                        if ui.button("🎵 Añadir audio").clicked() {
                            act.load = pick_file(FileRole::Audio);
                        }
                    }
                });
            }
            _ => {
                if let Some(mi) = &proj.media {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{} {}", proj.module.icon(), name_of(&mi.path))).strong());
                        if ui.small_button("Cambiar").clicked() {
                            act.load = pick_file(if proj.module == Module::Gif { FileRole::Gif } else { FileRole::Video });
                        }
                    });
                    ui.label(RichText::new(mi.summary()).size(12.5).color(pal.muted));
                    if proj.module == Module::Gif {
                        let loops = match mi.loop_count {
                            Some(0) => "bucle infinito".to_string(),
                            Some(n) => format!("{} repeticiones", n as u32 + 1),
                            None => "se reproduce una vez".to_string(),
                        };
                        let min = mi.frame_delays_ms.iter().min().copied().unwrap_or(0);
                        let max = mi.frame_delays_ms.iter().max().copied().unwrap_or(0);
                        ui.label(RichText::new(format!("{} fotogramas · {min}–{max} ms por fotograma · {loops}", mi.frame_delays_ms.len())).size(12.5).color(pal.muted));
                    }
                    ui.horizontal(|ui| {
                        if mi.has_audio() {
                            widgets::badge(ui, "🔊 CONTIENE AUDIO", theme::VIDEO);
                        } else {
                            widgets::badge(ui, "🔇 SIN AUDIO", pal.muted);
                        }
                    });
                }
                if proj.module == Module::Gif {
                    ui.horizontal(|ui| match &proj.audio {
                        Some(a) => {
                            ui.label(RichText::new(format!("🎵 Audio para el MP4: {}", name_of(&a.path))).size(12.5));
                            if ui.small_button("Quitar").clicked() {
                                proj.clear_audio();
                            }
                        }
                        None => {
                            if ui.button("🎵 Añadir audio para un MP4 (opcional)").clicked() {
                                act.load = pick_file(FileRole::Audio);
                            }
                        }
                    });
                }
            }
        }
        status_line(ui, &proj.status);
    });
}

fn export_card(ui: &mut egui::Ui, pal: &theme::Palette, proj: &mut Project, act: &mut Actions, job: Option<(f32, String, usize, usize)>, busy: bool) {
    widgets::card(ui, pal, |ui| {
        ui.set_width(ui.available_width());
        widgets::section_title(ui, pal, "Exportar", "Elige uno o varios formatos. Cada uno se verifica al terminar.");
        for p in Profile::ALL {
            let available = proj.profile_available(p);
            let color = theme::profile_color(p);
            let mut on = proj.selected.contains(&p);
            let frame = if on { egui::Frame::new().fill(color.gamma_multiply(0.10)).stroke(egui::Stroke::new(1.5, color)) } else { egui::Frame::new().fill(pal.bg).stroke(egui::Stroke::new(1.0, pal.border)) };
            let resp = frame
                .corner_radius(10)
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(available, |ui| {
                            if ui.checkbox(&mut on, "").changed() {
                                if on {
                                    proj.selected.insert(p);
                                } else {
                                    proj.selected.remove(&p);
                                }
                            }
                        });
                        ui.label(RichText::new(theme::profile_icon(p)).size(18.0).color(color));
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(p.label()).strong().color(if available { pal.text } else { pal.muted }));
                                let (t, c) = theme::audio_badge(p);
                                widgets::badge(ui, t, c);
                            });
                            ui.label(RichText::new(p.format_label()).size(12.0).color(color));
                            let usage = if available { p.usage().to_string() } else { "No disponible: el proyecto no tiene audio activo.".to_string() };
                            ui.label(RichText::new(usage).size(11.5).color(pal.muted));
                        });
                    });
                })
                .response;
            if available && resp.interact(egui::Sense::click()).clicked() {
                if proj.selected.contains(&p) {
                    proj.selected.remove(&p);
                } else {
                    proj.selected.insert(p);
                }
            }
            ui.add_space(2.0);
        }
        // Aviso de audio: diferenciar sticker y video con audio.
        if proj.source_has_audio() && proj.selected.contains(&Profile::StickerWebp) {
            ui.add_space(4.0);
            egui::Frame::new()
                .fill(theme::WARN.gamma_multiply(0.10))
                .stroke(egui::Stroke::new(1.0, theme::WARN.gamma_multiply(0.6)))
                .corner_radius(8)
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("🔇 El sticker no conservará el audio").strong().color(theme::WARN));
                    ui.label(RichText::new(wa::AUDIO_NOTICE).size(12.0));
                    if !proj.selected.contains(&Profile::VideoMp4) && ui.button("🎬 Añadir también el video MP4 con audio").clicked() {
                        proj.selected.insert(Profile::VideoMp4);
                    }
                });
        }
        ui.add_space(8.0);
        egui::Grid::new(("out-grid", proj.module.index())).num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            ui.label("Nombre");
            ui.add(egui::TextEdit::singleline(&mut proj.out_name).desired_width(f32::INFINITY));
            ui.end_row();
            ui.label("Carpeta");
            ui.horizontal(|ui| {
                ui.label(RichText::new(proj.out_dir.display().to_string()).size(12.0).color(pal.muted));
                if ui.small_button("Cambiar…").clicked() {
                    if let Some(d) = rfd::FileDialog::new().set_directory(&proj.out_dir).pick_folder() {
                        proj.out_dir = d;
                    }
                }
            });
            ui.end_row();
        });
        let files: Vec<String> = Profile::ALL
            .into_iter()
            .filter(|p| proj.selected.contains(p) && proj.profile_available(*p))
            .map(|p| {
                let path = proj.output_path(p);
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                if path.exists() { format!("{name}  (ya existe: se pedirá confirmación)") } else { name }
            })
            .collect();
        for f in &files {
            ui.label(RichText::new(format!("→ {f}")).monospace().size(11.5).color(pal.muted));
        }
        ui.add_space(8.0);
        match job {
            Some((frac, stage, idx, n)) => {
                ui.label(RichText::new(format!("Archivo {} de {} · {}", idx + 1, n, stage)).size(12.5));
                ui.horizontal(|ui| {
                    ui.add(egui::ProgressBar::new(frac).show_percentage().desired_width(ui.available_width() - 110.0).animate(true));
                    if ui.button("✖ Cancelar").clicked() {
                        act.cancel = true;
                    }
                });
            }
            None => {
                let n = files.len();
                let label = if n == 0 { "Elige un formato".to_string() } else { format!("⬇ Exportar {n} archivo(s)") };
                if widgets::primary_button(ui, &label, proj.module.color(), n > 0 && !busy).clicked() {
                    act.export = true;
                }
                if busy {
                    widgets::muted(ui, pal, "Hay otra exportación en curso.");
                }
            }
        }
    });
}

fn results_card(ui: &mut egui::Ui, pal: &theme::Palette, dark: bool, proj: &mut Project, ctx: &egui::Context) {
    if proj.results.is_empty() {
        return;
    }
    widgets::card(ui, pal, |ui| {
        ui.set_width(ui.available_width());
        widgets::section_title(ui, pal, "Resultado", "Validado automáticamente al terminar");
        if let Some(v) = proj.result_view.as_mut() {
            let max = vec2(ui.available_width().min(260.0), 220.0);
            widgets::preview_player(ui, pal, dark, v, max, false);
        }
        for r in &proj.results {
            let color = theme::profile_color(r.profile);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(RichText::new(theme::profile_icon(r.profile)).size(18.0).color(color));
                let name = r.output.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                ui.label(RichText::new(name).strong());
                ui.label(RichText::new(human_size(r.size_bytes)).color(pal.muted));
                if r.report.ok() {
                    if r.report.warnings() > 0 {
                        widgets::badge(ui, &format!("⚠ {} AVISO(S)", r.report.warnings()), theme::WARN);
                    } else {
                        widgets::badge(ui, "✔ VERIFICADO", theme::OK);
                    }
                } else {
                    widgets::badge(ui, "✖ NO CUMPLE", theme::ERR);
                }
            });
            ui.label(RichText::new(r.profile.format_label()).size(12.0).color(color));
            for n in &r.notes {
                ui.label(RichText::new(format!("• {n}")).size(12.0).color(pal.muted));
            }
            ui.horizontal(|ui| {
                if ui.button("📂 Abrir ubicación").clicked() {
                    let _ = files::open_location(&r.output);
                }
                if ui.button("▶ Abrir / compartir").on_hover_text("Abre el archivo con la aplicación predeterminada del sistema").clicked() {
                    let _ = files::open_file(&r.output);
                }
                if ui.button("📋 Copiar ruta").clicked() {
                    ctx.copy_text(r.output.display().to_string());
                }
            });
            egui::CollapsingHeader::new(RichText::new("Información técnica y validación").size(12.5))
                .id_salt(("res", r.output.display().to_string()))
                .show(ui, |ui| {
                    egui::Grid::new(("facts", r.output.display().to_string())).num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                        for (k, v) in &r.report.facts {
                            ui.label(RichText::new(k).color(pal.muted).size(12.0));
                            ui.label(RichText::new(v).size(12.0));
                            ui.end_row();
                        }
                    });
                    ui.add_space(4.0);
                    for c in &r.report.checks {
                        let (icon, col) = match c.status {
                            Status::Pass => ("✔", theme::OK),
                            Status::Warn => ("⚠", theme::WARN),
                            Status::Fail => ("✖", theme::ERR),
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(icon).color(col));
                            ui.label(RichText::new(&c.label).size(12.0));
                            ui.label(RichText::new(&c.detail).size(11.5).color(pal.muted));
                        });
                    }
                });
        }
    });
}
