//! Sketch model bundles on disk: opening one with every file verified, and installing a packed
//! `.penroam-model` archive.
//!
//! A bundle is a directory of plain files: `model.json`, the graph, the tokenizer's
//! merge list and any licence texts the manifest lists. The manifest of a packed bundle lists
//! each file's size and SHA-256, and [`ModelBundle::open`] refuses a bundle whose files do not
//! match, so a damaged or swapped file is never handed to the runtime. The checksums arrive
//! with the bundle, so they catch damage and not substitution: for a download, the signed
//! catalog's checksum of the whole archive provides that, and for a file the user chose, the
//! user is shown the name, version and licence first.
//!
//! Installing extracts the archive into a staging directory beside the install location,
//! verifies it there and only then swaps it in, so a bad archive leaves the installed model
//! alone. One sketch model is installed at a time; the app removes others after a successful
//! install. Layout and rules: `docs/formats/sketch-model.md`.

use crate::manifest::{parse_manifest, Manifest, SketchError, MANIFEST_FILE};
use sha2::{Digest, Sha256};
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};

/// Largest archive accepted when installing, counted uncompressed.
pub const MAX_ARCHIVE_BYTES: u64 = 512 << 20;
/// Largest manifest accepted, in bytes (the real model's is about 40 KB).
const MAX_MANIFEST_BYTES: u64 = 4 << 20;
/// File extension of a packed model bundle (a zip of the bundle directory's files).
pub const ARCHIVE_EXTENSION: &str = "penroam-model";

/// A bundle on disk whose manifest reads. [`ModelBundle::open`] also checks its files.
#[derive(Debug, Clone)]
pub struct ModelBundle {
    /// Bundle directory.
    pub dir: PathBuf,
    /// Its manifest.
    pub manifest: Manifest,
}

fn io_err(path: &Path, e: std::io::Error) -> SketchError {
    SketchError::Io(format!("{}: {e}", path.display()))
}

fn sha256_file(path: &Path) -> Result<(String, u64), SketchError> {
    let mut f = std::fs::File::open(path).map_err(|e| io_err(path, e))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut n = 0u64;
    loop {
        let k = f.read(&mut buf).map_err(|e| io_err(path, e))?;
        if k == 0 {
            break;
        }
        h.update(&buf[..k]);
        n += k as u64;
    }
    Ok((h.finalize().iter().map(|b| format!("{b:02x}")).collect(), n))
}

impl ModelBundle {
    /// Reads `model.json` without looking at the other files (to show the model's
    /// name and licence, or to list what is installed).
    pub fn read_manifest(dir: &Path) -> Result<Manifest, SketchError> {
        let path = dir.join(MANIFEST_FILE);
        let bytes = std::fs::read(&path).map_err(|e| io_err(&path, e))?;
        parse_manifest(&bytes)
    }

    /// Opens a bundle: the manifest must list the graph and the merge list (checked when it is
    /// parsed), and every listed file's size and SHA-256 must match.
    pub fn open(dir: &Path) -> Result<ModelBundle, SketchError> {
        let manifest = Self::read_manifest(dir)?;
        for (name, entry) in &manifest.files {
            let (sha, n) = sha256_file(&dir.join(name))?;
            if n != entry.bytes || !sha.eq_ignore_ascii_case(&entry.sha256) {
                return Err(SketchError::Checksum(name.clone()));
            }
        }
        Ok(ModelBundle {
            dir: dir.to_path_buf(),
            manifest,
        })
    }

    /// Path of the ONNX graph.
    pub fn graph_path(&self) -> PathBuf {
        self.dir.join(&self.manifest.graph.file)
    }

    /// Path of the tokenizer's merge list.
    pub fn merges_path(&self) -> PathBuf {
        self.dir.join(&self.manifest.tokenizer.merges)
    }
}

/// Installs a packed bundle (`.penroam-model`: a zip holding `model.json` and the files
/// it lists, all at the top level) into `models_dir/<model id>/`, replacing an installed model
/// with the same id. Files are streamed to a staging directory and verified with
/// [`ModelBundle::open`] before anything installed is touched, so a bad archive leaves the
/// current model in place. Names with a path separator, a colon or a leading dot are refused,
/// the total is capped at [`MAX_ARCHIVE_BYTES`], and files the manifest does not list are
/// dropped.
pub fn install_archive_from<R: Read + Seek>(
    reader: R,
    models_dir: &Path,
) -> Result<ModelBundle, SketchError> {
    let mut zip = zip::ZipArchive::new(reader)
        .map_err(|e| SketchError::Manifest(format!("not a model archive: {e}")))?;
    std::fs::create_dir_all(models_dir).map_err(|e| io_err(models_dir, e))?;
    let staging = models_dir.join(format!(".staging-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| io_err(&staging, e))?;
    let result = (|| {
        let mut total = 0u64;
        for i in 0..zip.len() {
            let mut f = zip
                .by_index(i)
                .map_err(|e| SketchError::Manifest(e.to_string()))?;
            if f.is_dir() {
                continue;
            }
            let name = f
                .name()
                .map_err(|e| SketchError::Manifest(e.to_string()))?
                .to_string();
            if !crate::manifest::plain_name(&name) {
                return Err(SketchError::Manifest(format!(
                    "bad file name {name:?} in archive"
                )));
            }
            // the declared size can lie; the cap is enforced on what is actually written
            let path = staging.join(&name);
            let mut out = std::fs::File::create(&path).map_err(|e| io_err(&path, e))?;
            let allowed = MAX_ARCHIVE_BYTES - total;
            let written = std::io::copy(&mut (&mut f).take(allowed + 1), &mut out)
                .map_err(|e| io_err(&path, e))?;
            if written > allowed {
                return Err(SketchError::Manifest("archive is too large".into()));
            }
            total += written;
        }
        let bundle = ModelBundle::open(&staging)?;
        for e in std::fs::read_dir(&staging)
            .map_err(|e| io_err(&staging, e))?
            .flatten()
        {
            let n = e.file_name().to_string_lossy().to_string();
            if n != MANIFEST_FILE && !bundle.manifest.files.contains_key(&n) {
                let _ = std::fs::remove_file(e.path());
            }
        }
        let id = &bundle.manifest.id;
        let target = models_dir.join(id);
        let old = models_dir.join(format!(".old-{id}"));
        let _ = std::fs::remove_dir_all(&old);
        if target.exists() {
            std::fs::rename(&target, &old).map_err(|e| io_err(&target, e))?;
        }
        std::fs::rename(&staging, &target).map_err(|e| io_err(&target, e))?;
        let _ = std::fs::remove_dir_all(&old);
        Ok(ModelBundle {
            dir: target,
            manifest: bundle.manifest,
        })
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    result
}

/// Reads the manifest from a packed bundle without installing anything (to show the user the
/// model's name and licence first).
pub fn inspect_archive_from<R: Read + Seek>(reader: R) -> Result<Manifest, SketchError> {
    let mut zip = zip::ZipArchive::new(reader)
        .map_err(|e| SketchError::Manifest(format!("not a model archive: {e}")))?;
    let mut f = zip
        .by_name(MANIFEST_FILE)
        .map_err(|_| SketchError::Manifest(format!("the archive has no {MANIFEST_FILE}")))?;
    let mut buf = Vec::new();
    (&mut f)
        .take(MAX_MANIFEST_BYTES)
        .read_to_end(&mut buf)
        .map_err(|e| SketchError::Io(e.to_string()))?;
    parse_manifest(&buf)
}

/// [`inspect_archive_from`] for an archive in memory.
pub fn inspect_archive(bytes: &[u8]) -> Result<Manifest, SketchError> {
    inspect_archive_from(std::io::Cursor::new(bytes))
}

/// The installed bundles under `models_dir` whose manifest reads (files are verified only when
/// a bundle is opened for use), sorted by id.
pub fn installed(models_dir: &Path) -> Vec<(PathBuf, Manifest)> {
    let mut out: Vec<(PathBuf, Manifest)> = std::fs::read_dir(models_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|e| {
            ModelBundle::read_manifest(&e.path())
                .ok()
                .map(|m| (e.path(), m))
        })
        .collect();
    out.sort_by(|a, b| a.1.id.cmp(&b.1.id));
    out
}
