//! Shared by the integration tests: fixture paths and a packer that turns the tiny bundle into
//! `.penroam-model` archives with altered manifests.

#![allow(dead_code)]

use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

pub fn tiny_dir() -> PathBuf {
    fixtures().join("sketch-tiny")
}

pub fn json(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

/// The tiny bundle's manifest as shipped.
pub fn packed_manifest() -> Vec<u8> {
    std::fs::read(tiny_dir().join("model.json")).unwrap()
}

/// SHA-256 of a file's bytes, lowercase hex.
pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A packed archive of the tiny bundle; `extra` adds more entries.
pub fn archive(manifest: &[u8], extra: &[(&str, &[u8])]) -> Vec<u8> {
    let dir = tiny_dir();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("model.json", opts).unwrap();
    zip.write_all(manifest).unwrap();
    for name in ["model.onnx", "merges.txt"] {
        zip.start_file(name, opts).unwrap();
        zip.write_all(&std::fs::read(dir.join(name)).unwrap())
            .unwrap();
    }
    for (name, bytes) in extra {
        zip.start_file(*name, opts).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
