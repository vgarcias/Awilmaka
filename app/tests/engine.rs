//! Pruebas de aceptación del motor con FFmpeg real. Generan sus propios archivos de prueba.
//! Si FFmpeg no está instalado, las pruebas se omiten con un aviso.

use awilmaka::engine::animate::{AnimSettings, Entrance};
use awilmaka::engine::container::{gif_info, webp_info};
use awilmaka::engine::edit::{Aspect, EditSettings, QualityPreset};
use awilmaka::engine::export::{export, ExportRequest, Profile, Visual};
use awilmaka::engine::job::JobControl;
use awilmaka::engine::preview::preview;
use awilmaka::engine::probe::{probe, MediaKind};
use awilmaka::engine::Tools;
use std::path::{Path, PathBuf};
use std::process::Command;

fn tools() -> Option<Tools> {
    match Tools::locate(None) {
        Ok(t) => Some(t),
        Err(e) => {
            eprintln!("FFmpeg no disponible, prueba omitida: {e}");
            None
        }
    }
}

fn workdir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("awilmaka-tests-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn ff(t: &Tools, args: &[&str]) {
    let st = Command::new(&t.ffmpeg).args(["-hide_banner", "-loglevel", "error", "-y"]).args(args).status().unwrap();
    assert!(st.success(), "ffmpeg falló: {args:?}");
}

fn video_with_audio(t: &Tools, dir: &Path, secs: u32, size: &str) -> PathBuf {
    let p = dir.join("con_audio.mp4");
    ff(t, &[
        "-f", "lavfi", "-i", &format!("testsrc2=size={size}:rate=25:duration={secs}"),
        "-f", "lavfi", "-i", &format!("sine=frequency=440:duration={secs}"),
        "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest", p.to_str().unwrap(),
    ]);
    p
}

fn video_no_audio(t: &Tools, dir: &Path) -> PathBuf {
    let p = dir.join("sin_audio.mp4");
    ff(t, &["-f", "lavfi", "-i", "testsrc=size=360x640:rate=30:duration=3", "-c:v", "libx264", "-pix_fmt", "yuv420p", p.to_str().unwrap()]);
    p
}

fn gif(t: &Tools, dir: &Path) -> PathBuf {
    let p = dir.join("anim.gif");
    ff(t, &["-f", "lavfi", "-i", "testsrc=size=200x150:rate=10:duration=2", "-loop", "0", p.to_str().unwrap()]);
    p
}

fn wav(t: &Tools, dir: &Path, secs: u32) -> PathBuf {
    let p = dir.join("tono.wav");
    ff(t, &["-f", "lavfi", "-i", &format!("sine=frequency=330:duration={secs}"), p.to_str().unwrap()]);
    p
}

fn png(dir: &Path) -> PathBuf {
    let p = dir.join("imagen.png");
    let img = image::RgbaImage::from_fn(300, 200, |x, y| {
        let dx = x as f32 - 150.0;
        let dy = y as f32 - 100.0;
        if dx * dx + dy * dy < 90.0 * 90.0 {
            image::Rgba([(x % 255) as u8, 120, (y % 255) as u8, 255])
        } else {
            image::Rgba([0, 0, 0, 0])
        }
    });
    img.save(&p).unwrap();
    p
}

fn req(visual: Visual, audio: Option<awilmaka::engine::probe::MediaInfo>, edit: EditSettings, profile: Profile, out: PathBuf) -> ExportRequest {
    ExportRequest { visual, audio, edit, profile, output: out, overwrite: false }
}

fn assert_ok(r: &awilmaka::engine::export::ExportResult) {
    for c in &r.report.checks {
        eprintln!("  {:?} {} — {}", c.status, c.label, c.detail);
    }
    assert!(r.report.ok(), "la validación falló");
}

#[test]
fn video_sin_audio_a_sticker_webp() {
    let Some(t) = tools() else { return };
    let d = workdir("v2webp");
    let m = probe(&t, &video_no_audio(&t, &d)).unwrap();
    assert!(!m.has_audio());
    assert_eq!(m.dims(), (360, 640));
    let out = d.join("s.webp");
    let r = export(&t, &req(Visual::Media(m), None, EditSettings::default(), Profile::StickerWebp, out.clone()), &JobControl::new()).unwrap();
    assert_ok(&r);
    let w = webp_info(&std::fs::read(&out).unwrap()).unwrap();
    assert!(w.animated && w.width == 512 && w.height == 512 && w.has_alpha);
    assert!(r.size_bytes <= 500 * 1024);
}

#[test]
fn video_con_audio_a_mp4_conserva_audio() {
    let Some(t) = tools() else { return };
    let d = workdir("v2mp4");
    let m = probe(&t, &video_with_audio(&t, &d, 4, "640x360")).unwrap();
    assert!(m.has_audio());
    let out = d.join("v.mp4");
    let r = export(&t, &req(Visual::Media(m), None, EditSettings::default(), Profile::VideoMp4, out.clone()), &JobControl::new()).unwrap();
    assert_ok(&r);
    let o = probe(&t, &out).unwrap();
    assert_eq!(o.audio.as_ref().unwrap().codec, "aac");
    assert_eq!(o.video.as_ref().unwrap().codec, "h264");
    assert!((o.duration - 4.0).abs() < 0.3, "duración {}", o.duration);
}

#[test]
fn video_con_audio_sticker_avisa_y_recorte_velocidad() {
    let Some(t) = tools() else { return };
    let d = workdir("trim");
    let m = probe(&t, &video_with_audio(&t, &d, 4, "640x360")).unwrap();
    let edit = EditSettings { start: 1.0, end: 3.0, speed: 2.0, aspect: Aspect::Square, max_side: 480, ..Default::default() };
    let r = export(&t, &req(Visual::Media(m.clone()), None, edit.clone(), Profile::VideoMp4, d.join("t.mp4")), &JobControl::new()).unwrap();
    assert_ok(&r);
    let o = probe(&t, &d.join("t.mp4")).unwrap();
    assert!((o.duration - 1.0).abs() < 0.2, "duración {}", o.duration);
    assert_eq!(o.dims(), (480, 480));
    let s = export(&t, &req(Visual::Media(m), None, edit, Profile::StickerWebp, d.join("t.webp")), &JobControl::new()).unwrap();
    assert_ok(&s);
    assert!(s.notes.iter().any(|n| n.contains("audio")), "debe avisar que el sticker no lleva audio");
}

#[test]
fn imagen_mas_audio_a_mp4_y_sticker() {
    let Some(t) = tools() else { return };
    let d = workdir("img");
    let a = probe(&t, &wav(&t, &d, 3)).unwrap();
    let img = png(&d);
    let anim = AnimSettings { bounce: true, fade_out: true, camera: true, ..Default::default() };
    let visual = Visual::Image { path: img.clone(), anim: anim.clone() };
    let edit = EditSettings { aspect: Aspect::Square, max_side: 480, ..Default::default() };
    let r = export(&t, &req(visual.clone(), Some(a.clone()), edit.clone(), Profile::VideoMp4, d.join("i.mp4")), &JobControl::new()).unwrap();
    assert_ok(&r);
    let o = probe(&t, &d.join("i.mp4")).unwrap();
    assert!(o.has_audio());
    assert!((o.duration - 3.0).abs() < 0.3, "duración {}", o.duration);
    let s = export(&t, &req(visual.clone(), Some(a.clone()), edit.clone(), Profile::StickerWebp, d.join("i.webp")), &JobControl::new()).unwrap();
    assert_ok(&s);
    let g = export(&t, &req(visual, Some(a.clone()), edit.clone(), Profile::Gif, d.join("i.gif")), &JobControl::new()).unwrap();
    assert_ok(&g);
    // Entrada animada: aviso de primer fotograma incompleto.
    let v2 = Visual::Image { path: img, anim: AnimSettings { entrance: Entrance::Pop, ..Default::default() } };
    let s2 = export(&t, &req(v2, Some(a), edit, Profile::StickerWebp, d.join("i2.webp")), &JobControl::new()).unwrap();
    assert!(s2.report.warnings() >= 1);
}

#[test]
fn gif_a_webp_conserva_fotogramas_y_bucle() {
    let Some(t) = tools() else { return };
    let d = workdir("gif");
    let g = gif(&t, &d);
    let m = probe(&t, &g).unwrap();
    assert_eq!(m.kind, MediaKind::Gif);
    assert_eq!(m.frame_delays_ms.len(), 20);
    let r = export(&t, &req(Visual::Media(m.clone()), None, EditSettings::default(), Profile::StickerWebp, d.join("g.webp")), &JobControl::new()).unwrap();
    assert_ok(&r);
    let w = webp_info(&std::fs::read(d.join("g.webp")).unwrap()).unwrap();
    assert_eq!(w.frame_durations_ms.len(), 20, "debe conservar los 20 fotogramas");
    assert!((w.total_ms() as i64 - 2000).abs() <= 20);
    assert_eq!(w.loop_count, 0);
    // GIF optimizado
    let r2 = export(&t, &req(Visual::Media(m), None, EditSettings::default(), Profile::Gif, d.join("g2.gif")), &JobControl::new()).unwrap();
    assert_ok(&r2);
    let gi = gif_info(&std::fs::read(d.join("g2.gif")).unwrap()).unwrap();
    assert_eq!(gi.delays_ms.len(), 20);
}

#[test]
fn gif_a_mp4_con_y_sin_audio() {
    let Some(t) = tools() else { return };
    let d = workdir("gifmp4");
    let m = probe(&t, &gif(&t, &d)).unwrap();
    let r = export(&t, &req(Visual::Media(m.clone()), None, EditSettings::default(), Profile::VideoMp4, d.join("a.mp4")), &JobControl::new()).unwrap();
    assert!(r.report.ok());
    let a = probe(&t, &wav(&t, &d, 5)).unwrap();
    let r2 = export(&t, &req(Visual::Media(m), Some(a), EditSettings::default(), Profile::VideoMp4, d.join("b.mp4")), &JobControl::new()).unwrap();
    assert_ok(&r2);
    let o = probe(&t, &d.join("b.mp4")).unwrap();
    assert!(o.has_audio());
    assert!((o.duration - 5.0).abs() < 0.3, "el GIF se repite durante el audio: {}", o.duration);
}

#[test]
fn sonido_de_sticker_opus() {
    let Some(t) = tools() else { return };
    let d = workdir("sound");
    let m = probe(&t, &video_with_audio(&t, &d, 12, "320x240")).unwrap();
    let r = export(&t, &req(Visual::Media(m), None, EditSettings::default(), Profile::StickerSound, d.join("s.opus")), &JobControl::new()).unwrap();
    assert_ok(&r);
    let o = probe(&t, &d.join("s.opus")).unwrap();
    assert!(o.duration <= 10.05);
}

#[test]
fn archivo_danado_da_error_comprensible() {
    let Some(t) = tools() else { return };
    let d = workdir("bad");
    let p = d.join("roto.mp4");
    std::fs::write(&p, b"esto no es un video valido 1234567890").unwrap();
    let e = probe(&t, &p).unwrap_err();
    assert!(e.message.contains("dañado"), "{}", e.message);
    let empty = d.join("vacio.mp4");
    std::fs::write(&empty, b"").unwrap();
    assert!(probe(&t, &empty).is_err());
}

#[test]
fn diferentes_resoluciones() {
    let Some(t) = tools() else { return };
    let d = workdir("res");
    for size in ["160x90", "1280x720", "720x1280"] {
        let m = probe(&t, &video_with_audio(&t, &d, 2, size)).unwrap();
        let r = export(&t, &req(Visual::Media(m.clone()), None, EditSettings::default(), Profile::StickerWebp, d.join(format!("{size}.webp"))), &JobControl::new()).unwrap();
        assert_ok(&r);
        let r = export(&t, &req(Visual::Media(m), None, EditSettings::default(), Profile::VideoMp4, d.join(format!("{size}.mp4"))), &JobControl::new()).unwrap();
        assert_ok(&r);
    }
}

#[test]
fn cancelacion_no_deja_archivos() {
    let Some(t) = tools() else { return };
    let d = workdir("cancel");
    let m = probe(&t, &video_with_audio(&t, &d, 30, "1920x1080")).unwrap();
    let out = d.join("c.mp4");
    let ctl = JobControl::new();
    let c2 = ctl.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(600));
        c2.cancel();
    });
    let edit = EditSettings { max_side: 1080, quality: QualityPreset::Max, ..Default::default() };
    let e = export(&t, &req(Visual::Media(m), None, edit, Profile::VideoMp4, out.clone()), &ctl).unwrap_err();
    assert!(e.cancelled);
    assert!(!out.exists());
    let leftovers: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains("awilmaka-tmp")).collect();
    assert!(leftovers.is_empty(), "quedaron temporales");
}

#[test]
fn no_sobrescribe_sin_autorizacion() {
    let Some(t) = tools() else { return };
    let d = workdir("over");
    let m = probe(&t, &gif(&t, &d)).unwrap();
    let out = d.join("x.webp");
    std::fs::write(&out, b"existente").unwrap();
    let mut rq = req(Visual::Media(m), None, EditSettings::default(), Profile::StickerWebp, out.clone());
    assert!(export(&t, &rq, &JobControl::new()).is_err());
    assert_eq!(std::fs::read(&out).unwrap(), b"existente");
    rq.overwrite = true;
    assert!(export(&t, &rq, &JobControl::new()).is_ok());
}

#[test]
fn vista_previa_y_paquete() {
    let Some(t) = tools() else { return };
    let d = workdir("prev");
    let m = probe(&t, &video_with_audio(&t, &d, 2, "320x240")).unwrap();
    let rq = req(Visual::Media(m.clone()), None, EditSettings::default(), Profile::StickerWebp, d.join("p.webp"));
    let clip = preview(&t, &rq, 256, &JobControl::new()).unwrap();
    assert!(!clip.frames.is_empty());
    assert_eq!((clip.w, clip.h), (256, 256));
    let mut items = vec![];
    for i in 0..3 {
        let out = d.join(format!("p{i}.webp"));
        export(&t, &req(Visual::Media(m.clone()), None, EditSettings::default(), Profile::StickerWebp, out.clone()), &JobControl::new()).unwrap();
        items.push(awilmaka::pack::PackItem { sticker: out, sound: None });
    }
    let p = awilmaka::pack::create_pack("Mi paquete", "Yo", &items, &d).unwrap();
    assert!(p.folder.join("contents.json").exists());
    assert!(p.folder.join("tray.png").exists());
}

/// Archivo grande (1080p, 2 min). Ejecutar con `cargo test -- --ignored`.
#[test]
#[ignore]
fn archivo_grande() {
    let Some(t) = tools() else { return };
    let d = workdir("big");
    let m = probe(&t, &video_with_audio(&t, &d, 120, "1920x1080")).unwrap();
    let edit = EditSettings { start: 30.0, end: 38.0, ..Default::default() };
    let r = export(&t, &req(Visual::Media(m.clone()), None, edit.clone(), Profile::StickerWebp, d.join("b.webp")), &JobControl::new()).unwrap();
    assert_ok(&r);
    let r = export(&t, &req(Visual::Media(m), None, EditSettings::default(), Profile::VideoMp4, d.join("b.mp4")), &JobControl::new()).unwrap();
    assert_ok(&r);
}
