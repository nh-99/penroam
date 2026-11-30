//! Sketch from words: the commands that install a sketch model and draw with it.
//!
//! The user types a few words and the model installed in `<app data>/models/sketch/` draws a
//! matching sketch (`penroam_sketch`; format: `docs/formats/sketch-model.md`). The result is
//! plain strokes handed to the editor, which inserts them as ordinary ink; nothing about the
//! model stays in the notebook. Everything runs on this device: the words and the drawing are
//! never sent anywhere, and there is no download route yet, only installing a `.penroam-model`
//! file the user picked.
//!
//! # Loading and crash protection
//!
//! The model is loaded lazily, by the first drawing, and then kept in memory (about 450 MB for
//! the real model) until it is removed or replaced. Loading and running it is native code on a
//! file that was not part of the app, and a crash there cannot be caught, so
//! `penroam_search::model::LoadGuard` (the guard the handwriting model uses) is held from the
//! start of the load until the first drawing has finished: two launches in a row that die
//! inside it turn the model off, with an explanation in [`SketchStatus::error`]. Because
//! nothing is loaded at launch, a bad model can never stop the app from opening; the worst case
//! is that sketching stops working until the model is installed again or the app updates.
//!
//! # Threads
//!
//! Commands are `async` Tauri commands, which run on the blocking pool and never on the UI
//! thread. One drawing runs at a time (the graph is one `session.run` that takes a second or
//! two); a second request while one is running is refused rather than queued. Install and
//! remove wait for a running drawing, because they replace the files the session was loaded
//! from. Every change of state emits `sketch://status`.

use crate::commands::CmdError;
use crate::AppState;
use penroam_search::model::LoadGuard;
use penroam_sketch::{Generator, Manifest, Options, SketchError};
use penroam_storage::ErrorCode;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager, State};

/// Shown after [`LoadGuard`] turns the model off.
const MODEL_KILLED_APP: &str = "it made Penroam close while drawing, so it was turned off. \
     Install the model again or update Penroam to retry.";
/// Prompts are cut here; the model reads far less (77 tokens), this only bounds the work.
const MAX_PROMPT_CHARS: usize = 1000;
/// Range of the guidance and temperature a request may ask for; outside it a drawing falls apart
/// or never changes, and the graph takes any number.
const GUIDANCE_RANGE: (f32, f32) = (0.0, 10.0);
const TEMPERATURE_RANGE: (f32, f32) = (0.0, 2.0);

/// An installed (or inspected) sketch model, as the UI shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SketchModelInfo {
    /// Model id.
    pub id: String,
    /// Model version.
    pub version: String,
    /// Display name.
    pub name: String,
    /// Licence and attribution text, shown before installing.
    pub license: String,
    /// Styles a request may name (the manifest's sources without "any").
    pub styles: Vec<String>,
}

impl From<&Manifest> for SketchModelInfo {
    fn from(m: &Manifest) -> Self {
        SketchModelInfo {
            id: m.id.clone(),
            version: m.version.clone(),
            name: m.name.clone(),
            license: m.license.clone(),
            styles: m.styles(),
        }
    }
}

/// What the sketch feature can do right now. Emitted as `sketch://status` on every change.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SketchStatus {
    /// The installed model, if any.
    pub model: Option<SketchModelInfo>,
    /// Whether this build can run models at all. Every build that has ONNX Runtime can, which
    /// is all of them today; the flag lets the UI hide the feature if one cannot.
    pub supported: bool,
    /// A drawing is being made.
    pub busy: bool,
    /// Why the installed model cannot be used (failed to load, or turned off after crashing).
    pub error: Option<String>,
}

/// A request to draw.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SketchRequest {
    /// What to draw.
    pub prompt: String,
    /// Another seed, another drawing; the same seed and settings repeat a drawing.
    pub seed: u32,
    /// One of the model's styles, or `None` for any.
    pub style: Option<String>,
    /// How hard the drawing follows the words; `None` for the model's default.
    pub guidance: Option<f32>,
    /// Randomness; `None` for the model's default.
    pub temperature: Option<f32>,
}

/// A finished drawing: pen-up separated polylines, y down, the longer side of the drawing being 1
/// and its top-left corner at the origin.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SketchDrawing {
    /// Points of each stroke.
    pub strokes: Vec<Vec<[f32; 2]>>,
    /// Width of the drawing (at most 1).
    pub width: f32,
    /// Height of the drawing (at most 1).
    pub height: f32,
    /// How long the model took, in milliseconds (loading included, on the first drawing).
    pub millis: u32,
}

fn err(code: ErrorCode, message: impl Into<String>) -> CmdError {
    CmdError {
        code,
        message: message.into(),
    }
}

fn sketch_err(e: SketchError) -> CmdError {
    match e {
        SketchError::Request(m) => err(ErrorCode::Invalid, m),
        e => err(ErrorCode::Io, e.to_string()),
    }
}

/// Where sketch model bundles are installed.
fn models_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|d| d.join("models").join("sketch"))
}

/// The loaded model, and the crash guard held until its first drawing is done.
#[derive(Default)]
struct Loaded {
    generator: Option<Generator>,
    /// `id@version` of what `generator` was loaded from.
    key: Option<String>,
    guard: Option<LoadGuard>,
}

/// What the UI is told about besides the installed model.
#[derive(Default)]
struct Soft {
    busy: bool,
    error: Option<String>,
    /// The model (`id@version`) the error is about, so that a model that failed to load is not
    /// loaded again for every request.
    failed: Option<String>,
}

/// The sketch model's runtime state. Independent of Tauri so it can be tested with a bundle
/// directory.
#[derive(Default)]
struct Engine {
    /// Held for the whole of a drawing; install and remove take it to wait for one to finish.
    loaded: Mutex<Loaded>,
    soft: Mutex<Soft>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // a panic during a drawing must not make sketching fail for the rest of the session
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// Marks the engine busy and clears it again however the drawing ends, panics included.
struct Busy<'a> {
    engine: &'a Engine,
    notify: &'a dyn Fn(),
}

impl<'a> Busy<'a> {
    fn enter(engine: &'a Engine, notify: &'a dyn Fn()) -> Result<Busy<'a>, CmdError> {
        {
            let mut s = lock(&engine.soft);
            if s.busy {
                return Err(err(ErrorCode::Conflict, "a drawing is already being made"));
            }
            s.busy = true;
        }
        notify();
        Ok(Busy { engine, notify })
    }
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        lock(&self.engine.soft).busy = false;
        (self.notify)();
    }
}

/// The request as the generator's options: prompt cut to a sane size, numbers kept in range.
fn options_of(r: &SketchRequest) -> Options {
    let prompt: String = r.prompt.chars().take(MAX_PROMPT_CHARS).collect();
    let mut o = Options::new(prompt, r.seed);
    o.style = r.style.clone().filter(|s| !s.is_empty());
    o.guidance = r
        .guidance
        .map(|g| g.clamp(GUIDANCE_RANGE.0, GUIDANCE_RANGE.1));
    o.temperature = r
        .temperature
        .map(|t| t.clamp(TEMPERATURE_RANGE.0, TEMPERATURE_RANGE.1));
    o
}

impl Engine {
    fn snapshot(&self) -> (bool, Option<String>) {
        let s = lock(&self.soft);
        (s.busy, s.error.clone())
    }

    /// Drops the loaded model and any recorded failure (before its files are replaced or
    /// removed). Waits for a drawing in progress.
    fn unload(&self) {
        let mut l = lock(&self.loaded);
        *l = Loaded::default();
        let mut s = lock(&self.soft);
        s.error = None;
        s.failed = None;
    }

    /// Loads the bundle in `dir` if it is not loaded yet, under the crash guard. A failure is
    /// remembered so that the next request does not try again.
    fn ensure_loaded(
        &self,
        l: &mut Loaded,
        dir: &Path,
        manifest: &Manifest,
    ) -> Result<(), CmdError> {
        let key = format!("{}@{}", manifest.id, manifest.version);
        if l.key.as_deref() == Some(&key) && l.generator.is_some() {
            return Ok(());
        }
        *l = Loaded::default();
        {
            let s = lock(&self.soft);
            if s.failed.as_deref() == Some(&key) {
                if let Some(e) = &s.error {
                    return Err(err(ErrorCode::Platform, e.clone()));
                }
            }
        }
        let fail = |message: String| {
            let mut s = lock(&self.soft);
            s.error = Some(message.clone());
            s.failed = Some(key.clone());
            err(ErrorCode::Platform, message)
        };
        // the marker changes with either version, so an update gets a fresh chance
        let guard_key = format!("sketch/{key}/{}", env!("CARGO_PKG_VERSION"));
        let Some(guard) = LoadGuard::enter(dir, &guard_key) else {
            return Err(fail(format!(
                "The installed sketch model could not be used: {MODEL_KILLED_APP}"
            )));
        };
        match Generator::load(dir) {
            Ok(g) => {
                l.generator = Some(g);
                l.key = Some(key);
                // kept until the first drawing is done: the run is native code too
                l.guard = Some(guard);
                Ok(())
            }
            Err(e) => {
                // an error is not a crash
                guard.finish();
                Err(fail(format!(
                    "The installed sketch model could not be loaded: {e}"
                )))
            }
        }
    }

    /// Draws with the model installed under `models` (the directory holding the bundles).
    fn generate(
        &self,
        models: &Path,
        request: &SketchRequest,
        notify: &dyn Fn(),
    ) -> Result<SketchDrawing, CmdError> {
        let Some((bundle_dir, manifest)) = penroam_sketch::installed(models).into_iter().next()
        else {
            return Err(err(
                ErrorCode::NotFound,
                "No sketch model is installed. Install one first.",
            ));
        };
        let options = options_of(request);
        let _busy = Busy::enter(self, notify)?;
        let started = Instant::now();
        let mut l = lock(&self.loaded);
        let result = self
            .ensure_loaded(&mut l, &bundle_dir, &manifest)
            .and_then(|()| {
                l.generator
                    .as_mut()
                    .expect("loaded above")
                    .generate(&options)
                    .map_err(sketch_err)
            });
        // the first drawing is over, whatever came of it: the process survived the model
        if let Some(guard) = l.guard.take() {
            guard.finish();
        }
        drop(l);
        let drawing = result?;
        if drawing.strokes.is_empty() {
            return Err(err(
                ErrorCode::Invalid,
                "The model did not draw anything for these words. Try again with another seed.",
            ));
        }
        Ok(SketchDrawing {
            strokes: drawing.strokes,
            width: drawing.width,
            height: drawing.height,
            millis: started.elapsed().as_millis().min(u128::from(u32::MAX)) as u32,
        })
    }
}

/// The sketch model's state, held in the app state.
#[derive(Default)]
pub struct SketchSlot {
    engine: Engine,
}

/// The status as the UI sees it.
fn status(app: &AppHandle) -> SketchStatus {
    let state = app.state::<AppState>();
    let model = models_dir(app)
        .and_then(|d| penroam_sketch::installed(&d).into_iter().next())
        .map(|(_, m)| SketchModelInfo::from(&m));
    let (busy, error) = state.sketch.engine.snapshot();
    SketchStatus {
        // a recorded failure is about an installed model, so it is not shown without one
        error: model.as_ref().and(error),
        model,
        supported: true,
        busy,
    }
}

fn emit(app: &AppHandle) {
    let _ = app.emit("sketch://status", status(app));
}

/// What the sketch feature can do right now.
#[tauri::command(async)]
pub fn sketch_status(app: AppHandle) -> Result<SketchStatus, CmdError> {
    Ok(status(&app))
}

/// Draws the prompt with the installed model. The first drawing loads the model, which takes
/// about a second more. Fails with `notFound` when no model is installed and `conflict` when a
/// drawing is already being made; a model that drew nothing is an `invalid` error (another seed
/// usually helps).
#[tauri::command(async)]
pub fn sketch_generate(
    app: AppHandle,
    state: State<'_, AppState>,
    request: SketchRequest,
) -> Result<SketchDrawing, CmdError> {
    let dir = models_dir(&app).ok_or_else(|| err(ErrorCode::Platform, "no app data directory"))?;
    let notify = || emit(&app);
    let drawing = state.sketch.engine.generate(&dir, &request, &notify);
    // a failed load is recorded in the status, which the UI may be showing
    emit(&app);
    drawing
}

/// Reads a sketch model file (`.penroam-model`) the user picked and returns what it is without
/// installing it.
#[tauri::command(async)]
pub fn sketch_inspect_model(app: AppHandle, path: String) -> Result<SketchModelInfo, CmdError> {
    let file = crate::commands::open_user_file(&app, &path)?;
    penroam_sketch::bundle::inspect_archive_from(file)
        .map(|m| SketchModelInfo::from(&m))
        .map_err(sketch_err)
}

/// Verifies and installs a sketch model file, replacing any installed one. The file is
/// unpacked into a staging directory first, so a bad file leaves the current model alone.
#[tauri::command(async)]
pub fn sketch_install_model(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<SketchModelInfo, CmdError> {
    let dir = models_dir(&app).ok_or_else(|| err(ErrorCode::Platform, "no app data directory"))?;
    let file = crate::commands::open_user_file(&app, &path)?;
    // the session reads the files that are about to be replaced
    state.sketch.engine.unload();
    let bundle = penroam_sketch::install_archive_from(file, &dir).map_err(sketch_err)?;
    // one model at a time
    for (other, m) in penroam_sketch::installed(&dir) {
        if m.id != bundle.manifest.id {
            let _ = std::fs::remove_dir_all(other);
        }
    }
    emit(&app);
    Ok(SketchModelInfo::from(&bundle.manifest))
}

/// Removes the installed sketch model.
#[tauri::command(async)]
pub fn sketch_remove_model(app: AppHandle, state: State<'_, AppState>) -> Result<(), CmdError> {
    let dir = models_dir(&app).ok_or_else(|| err(ErrorCode::Platform, "no app data directory"))?;
    state.sketch.engine.unload();
    for (path, _) in penroam_sketch::installed(&dir) {
        std::fs::remove_dir_all(path).map_err(crate::commands::io_err)?;
    }
    emit(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// The tiny random-weights bundle of `penroam-sketch`, installed into a temp directory.
    fn install_tiny(models: &Path) -> PathBuf {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../crates/penroam-sketch/tests/fixtures/sketch-tiny");
        let dir = models.join("penroam-sketch");
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["model.json", "model.onnx", "merges.txt"] {
            std::fs::copy(fixture.join(name), dir.join(name)).unwrap();
        }
        dir
    }

    fn request(prompt: &str) -> SketchRequest {
        SketchRequest {
            prompt: prompt.into(),
            seed: 5,
            style: Some("quickdraw".into()),
            guidance: Some(2.0),
            temperature: Some(1.0),
        }
    }

    #[test]
    fn no_model_is_a_clear_not_found_error() {
        let models = tempfile::tempdir().unwrap();
        let e = Engine::default()
            .generate(models.path(), &request("cat"), &|| {})
            .unwrap_err();
        assert!(matches!(e.code, ErrorCode::NotFound));
        assert!(e.message.contains("No sketch model"));
    }

    #[test]
    fn draws_lazily_keeps_the_model_and_reports_busy() {
        let models = tempfile::tempdir().unwrap();
        let dir = install_tiny(models.path());
        let engine = Engine::default();
        let events = AtomicU32::new(0);
        let notify = || {
            events.fetch_add(1, Ordering::SeqCst);
        };
        assert!(
            lock(&engine.loaded).generator.is_none(),
            "nothing is loaded up front"
        );
        // the second tiny case draws one stroke
        let d = engine
            .generate(models.path(), &request("a cat"), &notify)
            .unwrap();
        assert!(!d.strokes.is_empty());
        assert_eq!(d.width.max(d.height), 1.0);
        assert!(
            lock(&engine.loaded).generator.is_some(),
            "kept for the next drawing"
        );
        assert_eq!(events.load(Ordering::SeqCst), 2, "busy on, busy off");
        assert_eq!(engine.snapshot(), (false, None));
        // the crash marker is gone once a drawing has finished
        assert!(!dir.join(".load-attempt").exists());
        // the same request draws the same thing
        let again = engine
            .generate(models.path(), &request("a cat"), &|| {})
            .unwrap();
        assert_eq!(again.strokes, d.strokes);
    }

    #[test]
    fn a_second_request_while_one_runs_is_refused() {
        let engine = Engine::default();
        let _busy = Busy::enter(&engine, &|| {}).unwrap();
        let models = tempfile::tempdir().unwrap();
        install_tiny(models.path());
        let e = engine
            .generate(models.path(), &request("a cat"), &|| {})
            .unwrap_err();
        assert!(matches!(e.code, ErrorCode::Conflict));
    }

    #[test]
    fn unknown_styles_are_invalid_requests() {
        let models = tempfile::tempdir().unwrap();
        install_tiny(models.path());
        let mut r = request("a cat");
        r.style = Some("watercolour".into());
        let e = Engine::default()
            .generate(models.path(), &r, &|| {})
            .unwrap_err();
        assert!(matches!(e.code, ErrorCode::Invalid), "{}", e.message);
    }

    #[test]
    fn a_model_that_keeps_killing_the_app_is_turned_off() {
        let models = tempfile::tempdir().unwrap();
        let dir = install_tiny(models.path());
        let key = format!(
            "sketch/penroam-sketch@test-tiny/{}",
            env!("CARGO_PKG_VERSION")
        );
        // two launches that died inside the load leave their markers behind
        for _ in 0..penroam_search::model::MAX_LOAD_ATTEMPTS {
            let g = LoadGuard::enter(&dir, &key).expect("allowed so far");
            std::mem::forget(g);
        }
        let engine = Engine::default();
        let e = engine
            .generate(models.path(), &request("a cat"), &|| {})
            .unwrap_err();
        assert!(e.message.contains("turned off"), "{}", e.message);
        assert!(engine.snapshot().1.unwrap().contains("turned off"));
        assert!(lock(&engine.loaded).generator.is_none(), "never loaded");
        // installing again starts clean
        engine.unload();
        assert_eq!(engine.snapshot().1, None);
    }

    #[test]
    fn a_damaged_model_fails_once_and_is_not_retried() {
        let models = tempfile::tempdir().unwrap();
        let dir = install_tiny(models.path());
        std::fs::write(dir.join("model.onnx"), b"damaged").unwrap();
        let engine = Engine::default();
        let e = engine
            .generate(models.path(), &request("a cat"), &|| {})
            .unwrap_err();
        assert!(e.message.contains("could not be loaded"), "{}", e.message);
        assert!(engine.snapshot().1.is_some());
        assert!(
            !dir.join(".load-attempt").exists(),
            "an error is not a crash"
        );
        // the stored error is returned without loading again
        let again = engine
            .generate(models.path(), &request("a cat"), &|| {})
            .unwrap_err();
        assert_eq!(again.message, e.message);
    }

    #[test]
    fn requests_are_kept_in_range() {
        let mut r = request(&"x".repeat(5000));
        r.guidance = Some(500.0);
        r.temperature = Some(-3.0);
        r.style = Some(String::new());
        let o = options_of(&r);
        assert_eq!(o.prompt.chars().count(), MAX_PROMPT_CHARS);
        assert_eq!(
            (o.guidance, o.temperature, o.style),
            (Some(10.0), Some(0.0), None)
        );
    }
}
