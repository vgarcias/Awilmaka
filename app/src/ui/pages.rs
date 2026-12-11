//! Pantallas de Inicio, Exportaciones recientes y Configuración.

use super::project::Module;
use super::widgets;
use super::{theme, App, Page};
use awilmaka::engine::export::Profile;
use awilmaka::engine::edit::QualityPreset;
use awilmaka::files::{self, human_size};
use awilmaka::history::format_unix;
use awilmaka::pack::{create_pack, PackItem};
use awilmaka::whatsapp as wa;
use eframe::egui::{self, vec2, Color32, RichText};

/// Texto de la Licencia MIT incluido en el programa.
const LICENSE_TEXT: &str = include_str!("../../../LICENSE");

impl App {
    pub fn home_page(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        // Cabecera de marca con franja Maya / crema / coral y el logo de cada tema:
        // arena clara con el logo de contorno marino, o marino con el logo de borde marfil.
        let dark = self.settings.dark_mode;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 170.0), egui::Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 16.0, pal.hero_bg);
        let stripe_h = 6.0;
        let third = rect.width() / 3.0;
        for (i, c) in [theme::MAYA, theme::CREAM, theme::CORAL].iter().enumerate() {
            let r = egui::Rect::from_min_size(
                egui::pos2(rect.left() + third * i as f32, rect.bottom() - stripe_h),
                vec2(third + 0.5, stripe_h),
            );
            let rad = match i {
                0 => egui::CornerRadius { nw: 0, ne: 0, sw: 16, se: 0 },
                2 => egui::CornerRadius { nw: 0, ne: 0, sw: 0, se: 16 },
                _ => egui::CornerRadius::ZERO,
            };
            p.rect_filled(r, rad, *c);
        }
        let logo_size = 140.0;
        let logo_rect = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 30.0 - logo_size / 2.0, rect.center().y - stripe_h / 2.0),
            vec2(logo_size, logo_size),
        );
        widgets::paint_logo(ui, logo_rect, dark);
        p.text(rect.left_top() + vec2(30.0, 30.0), egui::Align2::LEFT_TOP, "Awilmaka", egui::FontId::proportional(15.0), pal.hero_kicker);
        p.text(rect.left_top() + vec2(30.0, 54.0), egui::Align2::LEFT_TOP, "Crea stickers animados para WhatsApp", egui::FontId::proportional(28.0), pal.hero_title);
        p.text(
            rect.left_top() + vec2(30.0, 96.0),
            egui::Align2::LEFT_TOP,
            "Stickers WebP reales sin audio · Videos MP4 con audio · GIF · Sonidos de sticker",
            egui::FontId::proportional(15.0),
            pal.hero_title.gamma_multiply(0.9),
        );
        p.text(
            rect.left_top() + vec2(30.0, 124.0),
            egui::Align2::LEFT_TOP,
            "Arrastra un video, imagen, audio o GIF a cualquier parte de la ventana para empezar.",
            egui::FontId::proportional(13.0),
            pal.hero_text,
        );
        ui.add_space(18.0);

        // Módulos.
        let mut goto = None;
        ui.columns(3, |cols| {
            for (i, m) in Module::ALL.iter().enumerate() {
                let ui = &mut cols[i];
                let ready = self.projects[m.index()].ready();
                let resp = widgets::accent_card(ui, &pal, m.color(), |ui| {
                    ui.set_min_height(150.0);
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(40.0, 40.0), egui::Sense::hover());
                        ui.painter().rect_filled(r, 10.0, m.color().gamma_multiply(0.25));
                        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, m.icon(), egui::FontId::proportional(20.0), m.color());
                        ui.label(RichText::new(m.title()).size(17.0).strong().color(pal.text));
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new(m.subtitle()).size(12.5).color(pal.muted));
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        let outs: &[Profile] = match m {
                            Module::Video => &[Profile::StickerWebp, Profile::VideoMp4, Profile::StickerSound],
                            Module::ImageAudio => &[Profile::StickerWebp, Profile::VideoMp4, Profile::Gif],
                            Module::Gif => &[Profile::StickerWebp, Profile::Gif, Profile::VideoMp4],
                        };
                        for p in outs {
                            widgets::badge(ui, p.label(), theme::profile_color(*p));
                        }
                    });
                    ui.add_space(6.0);
                    let label = if ready { "Continuar →" } else { "Empezar →" };
                    ui.label(RichText::new(label).strong().color(m.color()));
                });
                let _ = resp;
                let r = ui.min_rect();
                let click = ui.interact(r, egui::Id::unique(("home-card", i)), egui::Sense::click());
                if click.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if click.clicked() {
                    goto = Some(*m);
                }
            }
        });
        if let Some(m) = goto {
            self.active = m;
            self.page = Page::Module(m);
        }
        ui.add_space(16.0);

        // Sticker frente a video con audio.
        ui.columns(2, |cols| {
            widgets::accent_card(&mut cols[0], &pal, theme::STICKER, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("🖼 Sticker animado").size(16.0).strong().color(theme::STICKER));
                    widgets::badge(ui, "SIN AUDIO", Color32::from_rgb(150, 156, 172));
                });
                ui.label(RichText::new("WebP animado · 512x512 · ≤ 500 KB · ≤ 10 s").size(12.5).color(pal.text));
                widgets::muted(ui, &pal, "Se añade a un paquete de stickers. El formato WebP no tiene pista de audio: un sticker nunca suena por sí mismo.");
            });
            widgets::accent_card(&mut cols[1], &pal, theme::VIDEO, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("🎬 Video con audio").size(16.0).strong().color(theme::VIDEO));
                    widgets::badge(ui, "CON AUDIO", theme::VIDEO);
                });
                ui.label(RichText::new("MP4 · H.264 + AAC · audio sincronizado").size(12.5).color(pal.text));
                widgets::muted(ui, &pal, "Se envía como video normal en el chat. Conserva el sonido, pero no es un sticker.");
            });
        });
        ui.add_space(16.0);

        ui.columns(2, |cols| {
            widgets::card(&mut cols[0], &pal, |ui| {
                ui.set_width(ui.available_width());
                widgets::section_title(ui, &pal, "Requisitos oficiales de WhatsApp", "Fuente: github.com/WhatsApp/stickers");
                for (k, v) in wa::requirement_lines() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("{k}:")).size(12.5).color(pal.muted));
                        ui.label(RichText::new(v).size(12.5));
                    });
                }
            });
            widgets::card(&mut cols[1], &pal, |ui| {
                ui.set_width(ui.available_width());
                widgets::section_title(ui, &pal, "Exportaciones recientes", "");
                if self.history.entries.is_empty() {
                    widgets::muted(ui, &pal, "Aún no hay exportaciones. Tus archivos aparecerán aquí.");
                }
                let mut open_hist = false;
                for e in self.history.entries.iter().take(6) {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(theme::profile_icon(e.profile)).color(theme::profile_color(e.profile)));
                        let name = e.output.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        ui.label(RichText::new(name).size(12.5));
                        ui.label(RichText::new(human_size(e.size_bytes)).size(11.5).color(pal.muted));
                        ui.label(RichText::new(if e.ok { "✔" } else { "✖" }).color(if e.ok { theme::OK } else { theme::ERR }));
                    });
                }
                if !self.history.entries.is_empty() && ui.link("Ver todo el historial →").clicked() {
                    open_hist = true;
                }
                if open_hist {
                    self.page = Page::History;
                }
                ui.add_space(8.0);
                match &self.tools {
                    Some(t) => {
                        ui.horizontal_wrapped(|ui| {
                            for (name, ok) in t.capabilities() {
                                widgets::badge(ui, &format!("{} {}", if ok { "✔" } else { "✖" }, name), if ok { theme::OK } else { theme::ERR });
                            }
                        });
                    }
                    None => {
                        ui.label(RichText::new(format!("✖ {}", self.tools_error.clone().unwrap_or_default())).color(theme::ERR));
                        if ui.button("Abrir Configuración").clicked() {
                            self.page = Page::Settings;
                        }
                    }
                }
            });
        });
    }

    pub fn history_page(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        ui.label(RichText::new("Exportaciones recientes").size(24.0).strong().color(pal.text));
        ui.label(RichText::new("Historial de conversiones guardado sólo en este equipo.").size(13.0).color(pal.muted));
        ui.add_space(14.0);
        let mut remove = None;
        let mut clear = false;
        widgets::card(ui, &pal, |ui| {
            ui.set_width(ui.available_width());
            if self.history.entries.is_empty() {
                widgets::muted(ui, &pal, "Aún no hay exportaciones.");
                return;
            }
            ui.horizontal(|ui| {
                widgets::section_title(ui, &pal, &format!("{} archivo(s)", self.history.entries.len()), "Marca stickers para preparar un paquete");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("🗑 Vaciar historial").on_hover_text("Sólo borra la lista; los archivos no se eliminan").clicked() {
                        clear = true;
                    }
                });
            });
            for e in &self.history.entries {
                let color = theme::profile_color(e.profile);
                let exists = e.output.exists();
                egui::Frame::new()
                    .fill(pal.bg)
                    .stroke(egui::Stroke::new(1.0, pal.border))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            if e.profile == Profile::StickerWebp {
                                let mut sel = self.pack.selected.contains(&e.id);
                                if ui.add_enabled(exists, egui::Checkbox::without_text(&mut sel)).on_hover_text("Incluir en el paquete").changed() {
                                    if sel {
                                        self.pack.selected.insert(e.id);
                                    } else {
                                        self.pack.selected.remove(&e.id);
                                    }
                                }
                            } else {
                                ui.add_space(26.0);
                            }
                            ui.label(RichText::new(theme::profile_icon(e.profile)).size(18.0).color(color));
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    let name = e.output.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                    ui.label(RichText::new(name).strong());
                                    widgets::badge(ui, e.profile.label(), color);
                                    let (t, c) = theme::audio_badge(e.profile);
                                    widgets::badge(ui, t, c);
                                    if !e.ok {
                                        widgets::badge(ui, "✖ NO CUMPLE", theme::ERR);
                                    } else if e.warnings > 0 {
                                        widgets::badge(ui, &format!("⚠ {}", e.warnings), theme::WARN);
                                    } else {
                                        widgets::badge(ui, "✔ VERIFICADO", theme::OK);
                                    }
                                    if !exists {
                                        widgets::badge(ui, "ARCHIVO MOVIDO O BORRADO", pal.muted);
                                    }
                                });
                                let facts: Vec<String> = e.facts.iter().filter(|(k, _)| k != "Archivo").map(|(k, v)| format!("{k}: {v}")).collect();
                                ui.label(RichText::new(format!("{} · {} · {}", format_unix(e.when_unix), e.module, human_size(e.size_bytes))).size(11.5).color(pal.muted));
                                ui.label(RichText::new(facts.join(" · ")).size(11.5).color(pal.muted));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("✖").on_hover_text("Quitar de la lista").clicked() {
                                    remove = Some(e.id);
                                }
                                if ui.add_enabled(exists, egui::Button::new("▶ Abrir").small()).clicked() {
                                    let _ = files::open_file(&e.output);
                                }
                                if ui.add_enabled(exists, egui::Button::new("📂 Ubicación").small()).clicked() {
                                    let _ = files::open_location(&e.output);
                                }
                            });
                        });
                    });
                ui.add_space(2.0);
            }
        });
        if let Some(id) = remove {
            self.history.remove(id);
            self.pack.selected.remove(&id);
            let _ = self.history.save();
        }
        if clear {
            self.history.entries.clear();
            self.pack.selected.clear();
            let _ = self.history.save();
        }
        ui.add_space(14.0);
        let selected: Vec<_> = self.history.entries.iter().filter(|e| self.pack.selected.contains(&e.id)).cloned().collect();
        widgets::accent_card(ui, &pal, theme::STICKER, |ui| {
            ui.set_width(ui.available_width());
            widgets::section_title(
                ui,
                &pal,
                "Preparar paquete de stickers",
                &format!("{} a {} stickers del mismo tipo · icono de bandeja 96x96 · contents.json · sonidos opcionales", wa::PACK_MIN_STICKERS, wa::PACK_MAX_STICKERS),
            );
            egui::Grid::new("pack-grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label("Nombre del paquete");
                ui.text_edit_singleline(&mut self.pack.name);
                ui.end_row();
                ui.label("Autor");
                ui.text_edit_singleline(&mut self.pack.publisher);
                ui.end_row();
            });
            ui.label(RichText::new(format!("Seleccionados: {}", selected.len())).strong());
            widgets::muted(ui, &pal, "Si existe un sonido de sticker con el mismo nombre (…_sonido.opus) se incluye automáticamente.");
            let can = (wa::PACK_MIN_STICKERS..=wa::PACK_MAX_STICKERS).contains(&selected.len());
            if widgets::primary_button(ui, "📦 Crear paquete", theme::STICKER, can).clicked() {
                if let Some(dest) = rfd::FileDialog::new().set_directory(&self.settings.output_dir).pick_folder() {
                    let items: Vec<PackItem> = selected
                        .iter()
                        .rev()
                        .map(|e| {
                            let stem = e.output.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                            let base = stem.strip_suffix(Profile::StickerWebp.suffix()).unwrap_or(stem);
                            let sound = e.output.with_file_name(format!("{base}{}.opus", Profile::StickerSound.suffix()));
                            PackItem { sticker: e.output.clone(), sound: sound.exists().then_some(sound) }
                        })
                        .collect();
                    let publisher = if self.pack.publisher.trim().is_empty() { "Awilmaka".to_string() } else { self.pack.publisher.clone() };
                    self.pack.message = Some(match create_pack(&self.pack.name, &publisher, &items, &dest) {
                        Ok(r) => {
                            let _ = files::open_location(&r.folder.join("contents.json"));
                            let mut msg = format!("Paquete creado en {}", r.folder.display());
                            for w in r.warnings {
                                msg.push_str(&format!("\n{w}"));
                            }
                            (msg, false)
                        }
                        Err(e) => (e, true),
                    });
                }
            }
            if let Some((m, err)) = &self.pack.message {
                ui.label(RichText::new(m).color(if *err { theme::ERR } else { theme::OK }));
            }
        });
    }

    pub fn settings_page(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        let mut changed = false;
        ui.label(RichText::new("Configuración").size(24.0).strong().color(pal.text));
        ui.add_space(14.0);
        widgets::card(ui, &pal, |ui| {
            ui.set_width(ui.available_width());
            widgets::section_title(ui, &pal, "FFmpeg", "Motor multimedia local. Se busca junto a la aplicación, en la carpeta indicada o en el PATH del sistema.");
            ui.horizontal(|ui| {
                ui.label("Carpeta de FFmpeg");
                ui.add(egui::TextEdit::singleline(&mut self.ffmpeg_dir_text).hint_text("Automático").desired_width(360.0));
                if ui.button("Buscar…").clicked() {
                    if let Some(d) = rfd::FileDialog::new().pick_folder() {
                        self.ffmpeg_dir_text = d.display().to_string();
                    }
                }
                if ui.button("🔄 Detectar").clicked() {
                    let t = self.ffmpeg_dir_text.trim();
                    self.settings.ffmpeg_dir = if t.is_empty() { None } else { Some(t.into()) };
                    self.redetect_tools();
                    changed = true;
                }
            });
            match &self.tools {
                Some(t) => {
                    ui.label(RichText::new(format!("✔ FFmpeg {} · {}", t.version, t.ffmpeg.display())).color(theme::OK).size(12.5));
                    ui.horizontal_wrapped(|ui| {
                        for (name, ok) in t.capabilities() {
                            widgets::badge(ui, &format!("{} {}", if ok { "✔" } else { "✖" }, name), if ok { theme::OK } else { theme::ERR });
                        }
                    });
                }
                None => {
                    ui.label(RichText::new(format!("✖ {}", self.tools_error.clone().unwrap_or_default())).color(theme::ERR));
                    widgets::muted(ui, &pal, "Descarga FFmpeg desde ffmpeg.org (Windows: compilación «full» o «essentials»; macOS: brew install ffmpeg; Linux: el gestor de paquetes).");
                }
            }
        });
        ui.add_space(12.0);
        widgets::card(ui, &pal, |ui| {
            ui.set_width(ui.available_width());
            widgets::section_title(ui, &pal, "Exportación", "");
            egui::Grid::new("set-grid").num_columns(2).spacing([14.0, 10.0]).show(ui, |ui| {
                ui.label("Carpeta de destino");
                ui.horizontal(|ui| {
                    ui.label(RichText::new(self.settings.output_dir.display().to_string()).size(12.5));
                    if ui.button("Cambiar…").clicked() {
                        if let Some(d) = rfd::FileDialog::new().pick_folder() {
                            self.settings.output_dir = d.clone();
                            for p in self.projects.iter_mut() {
                                p.out_dir = d.clone();
                            }
                            changed = true;
                        }
                    }
                });
                ui.end_row();
                ui.label("Perfil de optimización");
                ui.horizontal(|ui| {
                    for q in QualityPreset::ALL {
                        if ui.selectable_value(&mut self.settings.quality, q, q.label()).changed() {
                            for p in self.projects.iter_mut() {
                                p.edit.quality = q;
                            }
                            changed = true;
                        }
                    }
                });
                ui.end_row();
                ui.label("Tamaño de video predeterminado");
                egui::ComboBox::from_id_salt("vside").selected_text(format!("{} px", self.settings.video_max_side)).show_ui(ui, |ui| {
                    for s in [480u32, 540, 720, 1080] {
                        changed |= ui.selectable_value(&mut self.settings.video_max_side, s, format!("{s} px")).changed();
                    }
                });
                ui.end_row();
                ui.label("Aviso de audio");
                changed |= ui
                    .checkbox(&mut self.settings.offer_mp4_with_sticker, "Al crear un sticker de un archivo con audio, avisar y ofrecer el MP4 con audio")
                    .changed();
                ui.end_row();
                ui.label("Al terminar");
                changed |= ui.checkbox(&mut self.settings.open_folder_after, "Abrir la carpeta del archivo exportado").changed();
                ui.end_row();
                ui.label("Sobrescritura");
                ui.label(RichText::new("Siempre se pide confirmación antes de reemplazar un archivo.").color(pal.muted));
                ui.end_row();
                ui.label("Tema");
                ui.horizontal(|ui| {
                    changed |= ui.selectable_value(&mut self.settings.dark_mode, true, "🌙 Oscuro").changed();
                    changed |= ui.selectable_value(&mut self.settings.dark_mode, false, "☀ Claro").changed();
                });
                ui.end_row();
                ui.label("Archivos temporales");
                if ui.button("🧹 Limpiar temporales de la carpeta de destino").clicked() {
                    let n = files::cleanup_temp(&self.settings.output_dir);
                    let ctx = ui.ctx().clone();
                    self.toast(&ctx, format!("Se eliminaron {n} temporales."), theme::OK);
                }
                ui.end_row();
            });
        });
        ui.add_space(12.0);
        widgets::card(ui, &pal, |ui| {
            ui.set_width(ui.available_width());
            widgets::section_title(ui, &pal, "Privacidad y licencias", "");
            ui.label("🔒 Todo el procesamiento ocurre en tu equipo. Awilmaka no sube archivos ni recopila datos personales; sólo guarda tus preferencias y el historial en la carpeta de configuración local.");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                widgets::badge(ui, "LICENCIA MIT", theme::MAYA);
                ui.label(format!("Awilmaka {} es software libre bajo la Licencia MIT.", env!("CARGO_PKG_VERSION")));
            });
            egui::CollapsingHeader::new("Ver el texto de la licencia").id_salt("mit-license").show(ui, |ui| {
                ui.label(RichText::new(LICENSE_TEXT).monospace().size(11.5).color(pal.muted));
            });
            ui.add_space(4.0);
            widgets::muted(ui, &pal, "FFmpeg se usa como programa externo (LGPL/GPL según la compilación) y no forma parte del código de Awilmaka. Si distribuyes Awilmaka junto con FFmpeg, incluye su licencia y el enlace a su código fuente.");
            widgets::muted(ui, &pal, format!("Configuración: {}", awilmaka::config::config_dir().display()));
        });
        if changed {
            let _ = self.settings.save();
        }
    }
}
