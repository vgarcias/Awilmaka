//! Ejecución de FFmpeg con progreso y cancelación, sin bloquear la interfaz.

use super::{explain_ffmpeg_error, tail_lines, EngineError, Result, Tools};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Debug, Clone, Default)]
pub struct JobProgress {
    pub fraction: f32,
    pub stage: String,
}

type Notify = Arc<dyn Fn() + Send + Sync>;

/// Control compartido entre la interfaz y el trabajo en segundo plano.
#[derive(Clone, Default)]
pub struct JobControl {
    cancel: Arc<AtomicBool>,
    state: Arc<Mutex<JobProgress>>,
    notify: Option<Notify>,
}

impl JobControl {
    pub fn new() -> Self {
        Self::default()
    }
    /// Llama a `f` cada vez que cambia el progreso (p. ej. para repintar la interfaz).
    pub fn with_notify(mut self, f: impl Fn() + Send + Sync + 'static) -> Self {
        self.notify = Some(Arc::new(f));
        self
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() { Err(EngineError::cancelled()) } else { Ok(()) }
    }
    pub fn set(&self, fraction: f32, stage: impl Into<String>) {
        if let Ok(mut s) = self.state.lock() {
            s.fraction = fraction.clamp(0.0, 1.0);
            s.stage = stage.into();
        }
        if let Some(n) = &self.notify {
            n();
        }
    }
    pub fn set_fraction(&self, fraction: f32) {
        if let Ok(mut s) = self.state.lock() {
            s.fraction = fraction.clamp(0.0, 1.0);
        }
        if let Some(n) = &self.notify {
            n();
        }
    }
    pub fn get(&self) -> JobProgress {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

/// Rango de progreso que ocupa una etapa dentro del trabajo completo.
#[derive(Debug, Clone, Copy)]
pub struct Span(pub f32, pub f32);

impl Span {
    pub fn at(&self, f: f32) -> f32 {
        self.0 + (self.1 - self.0) * f.clamp(0.0, 1.0)
    }
}

fn collect_stderr(child: &mut Child) -> thread::JoinHandle<String> {
    let mut err = child.stderr.take();
    thread::spawn(move || {
        let mut s = String::new();
        if let Some(e) = err.as_mut() {
            let _ = e.read_to_string(&mut s);
        }
        s
    })
}

fn finish(mut child: Child, stderr: thread::JoinHandle<String>, ctl: &JobControl) -> Result<()> {
    if ctl.is_cancelled() {
        let _ = child.kill();
        let _ = child.wait();
        return Err(EngineError::cancelled());
    }
    let status = child.wait()?;
    let err = stderr.join().unwrap_or_default();
    if ctl.is_cancelled() {
        return Err(EngineError::cancelled());
    }
    if !status.success() {
        return Err(EngineError::with_detail(explain_ffmpeg_error(&err), tail_lines(&err, 4)));
    }
    Ok(())
}

/// Ejecuta FFmpeg informando el progreso según `expected_secs` de salida.
pub fn run_ffmpeg(tools: &Tools, args: &[OsString], expected_secs: f64, ctl: &JobControl, span: Span) -> Result<()> {
    ctl.check()?;
    let mut child = tools
        .command_ffmpeg()
        .args(["-hide_banner", "-nostdin", "-loglevel", "error", "-progress", "pipe:1", "-nostats"])
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| EngineError::with_detail("No se pudo iniciar FFmpeg.", e.to_string()))?;
    let stderr = collect_stderr(&mut child);
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines() {
            let Ok(line) = line else { break };
            if ctl.is_cancelled() {
                let _ = child.kill();
                break;
            }
            if let Some(v) = line.strip_prefix("out_time_us=").or_else(|| line.strip_prefix("out_time_ms=")) {
                if let Ok(us) = v.trim().parse::<f64>() {
                    if expected_secs > 0.0 {
                        ctl.set_fraction(span.at((us / 1e6 / expected_secs) as f32));
                    }
                }
            }
        }
    }
    finish(child, stderr, ctl)
}

/// Ejecuta FFmpeg enviándole fotogramas RGBA generados en Rust por la entrada estándar.
pub fn run_ffmpeg_with_frames(
    tools: &Tools,
    args: &[OsString],
    frame_count: usize,
    mut produce: impl FnMut(usize) -> Vec<u8>,
    ctl: &JobControl,
    span: Span,
) -> Result<()> {
    ctl.check()?;
    let mut cmd = tools.command_ffmpeg();
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostats"])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| EngineError::with_detail("No se pudo iniciar FFmpeg.", e.to_string()))?;
    let stderr = collect_stderr(&mut child);
    let mut write_failed = false;
    if let Some(mut stdin) = child.stdin.take() {
        for i in 0..frame_count {
            if ctl.is_cancelled() {
                break;
            }
            let frame = produce(i);
            if stdin.write_all(&frame).is_err() {
                write_failed = true;
                break;
            }
            ctl.set_fraction(span.at((i + 1) as f32 / frame_count.max(1) as f32));
        }
        drop(stdin);
    }
    let r = finish(child, stderr, ctl);
    if r.is_ok() && write_failed {
        return Err(EngineError::new("FFmpeg cerró la conversión antes de tiempo."));
    }
    r
}

/// Ejecuta FFmpeg y devuelve su salida estándar completa (p. ej. video crudo para vista previa).
pub fn run_ffmpeg_capture(tools: &Tools, args: &[OsString], ctl: Option<&JobControl>) -> Result<Vec<u8>> {
    let mut child = tools
        .command_ffmpeg()
        .args(["-hide_banner", "-nostdin", "-loglevel", "error"])
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| EngineError::with_detail("No se pudo iniciar FFmpeg.", e.to_string()))?;
    let stderr = collect_stderr(&mut child);
    let mut data = Vec::new();
    if let Some(mut out) = child.stdout.take() {
        let mut buf = vec![0u8; 1 << 16];
        loop {
            if ctl.map(|c| c.is_cancelled()).unwrap_or(false) {
                let _ = child.kill();
                break;
            }
            match out.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => data.extend_from_slice(&buf[..n]),
                Err(_) => break,
            }
        }
    }
    let ctl_default = JobControl::new();
    finish(child, stderr, ctl.unwrap_or(&ctl_default))?;
    Ok(data)
}

/// Ayuda para construir listas de argumentos.
#[derive(Default, Clone, Debug)]
pub struct Args(pub Vec<OsString>);

impl Args {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn a(&mut self, s: impl Into<OsString>) -> &mut Self {
        self.0.push(s.into());
        self
    }
    pub fn kv(&mut self, k: &str, v: impl Into<OsString>) -> &mut Self {
        self.0.push(k.into());
        self.0.push(v.into());
        self
    }
}
