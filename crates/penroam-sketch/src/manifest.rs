//! `model.json`: what a sketch model bundle contains and how to run it.
//!
//! The manifest is written by the pipeline that trains the model and is read here, never
//! interpreted loosely: [`parse_manifest`] checks the format name and version, that the graph's
//! tensors are the ones this crate feeds, that the merge table is internally consistent and
//! that every file name stays inside the bundle directory. A bundle that fails any check is
//! refused as a whole, because a graph run with the wrong tokens would draw nonsense or fail
//! deep inside the runtime.
//!
//! The packed `.penroam-model` archive adds a `files` map (size and SHA-256 of each file),
//! which [`crate::bundle::ModelBundle::open`] verifies. Contract:
//! `docs/formats/sketch-model.md`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The only `format` value this build reads.
pub const FORMAT: &str = "penroam-sketch-model";
/// Highest `formatVersion` this build reads.
pub const FORMAT_VERSION: u32 = 1;
/// Name of the manifest inside a bundle directory or archive.
pub const MANIFEST_FILE: &str = "model.json";
/// The graph's inputs, in the order the manifest lists them.
pub const GRAPH_INPUTS: [&str; 8] = [
    "input_ids",
    "hints",
    "source",
    "guidance",
    "temperature",
    "top_k",
    "seed",
    "max_tokens",
];
/// The graph's only output: the drawing's pen tokens.
pub const GRAPH_OUTPUT: &str = "tokens";
/// Length of the hint vector the graph reads.
pub const HINT_FLAGS: usize = 40;
/// Largest merge table accepted (the real model has 1,024).
const MAX_MERGES: usize = 1 << 16;

/// Why a sketch model cannot be used. Sketching is optional; the rest of the app is unaffected.
#[derive(Debug, thiserror::Error)]
pub enum SketchError {
    /// A bundle file is missing or unreadable.
    #[error("sketch model: cannot read {0}")]
    Io(String),
    /// `model.json` is not a valid manifest, or the archive is not a bundle.
    #[error("sketch model: invalid manifest: {0}")]
    Manifest(String),
    /// A newer format than this build understands.
    #[error("sketch model format {0} is newer than this version of Penroam supports")]
    TooNew(u32),
    /// A file's size or SHA-256 differs from the manifest.
    #[error("sketch model file {0} does not match its checksum")]
    Checksum(String),
    /// The request cannot be made with this model (unknown style, no words and so on).
    #[error("sketch: {0}")]
    Request(String),
    /// ONNX Runtime failed to load or run the graph.
    #[error("sketch model runtime error: {0}")]
    Runtime(String),
}

/// One file of the bundle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileEntry {
    /// Lowercase hex SHA-256.
    pub sha256: String,
    /// Size in bytes.
    pub bytes: u64,
}

/// The graph file and its tensor names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphSpec {
    /// Bundle file holding the ONNX graph.
    pub file: String,
    /// Input tensor names; must equal [`GRAPH_INPUTS`].
    pub inputs: Vec<String>,
    /// Output tensor name; must equal [`GRAPH_OUTPUT`].
    pub output: String,
}

/// The prompt tokenizer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TokenizerSpec {
    /// Only `clip-bpe` exists.
    pub kind: String,
    /// Bundle file with the merge list, one `a b` pair per line, rank = line number.
    pub merges: String,
    /// Positions in the prompt reader: begin, text and end tokens together.
    pub positions: usize,
}

/// Ids of the special pen tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PenTokens {
    /// Pen down.
    pub down: u32,
    /// Pen up.
    pub up: u32,
    /// Padding; this and every id above it is not a pen move.
    pub pad: u32,
    /// End of drawing.
    pub end: u32,
    /// Word marker.
    pub word: u32,
    /// Begin of drawing.
    pub bos: u32,
}

/// Default sampling settings (a request may override them).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Defaults {
    /// Classifier-free guidance; 1 = the words are ignored.
    #[serde(default = "default_guidance")]
    pub guidance: f32,
    /// Sampling temperature; 0 or less is greedy.
    #[serde(default = "default_temperature")]
    pub temperature: f32,
}

fn default_guidance() -> f32 {
    2.0
}
fn default_temperature() -> f32 {
    0.6
}

impl Default for Defaults {
    fn default() -> Self {
        Defaults {
            guidance: default_guidance(),
            temperature: default_temperature(),
        }
    }
}

/// How pen tokens become strokes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SketchSpec {
    /// Size of one grid step in model units (the drawing's longer side is about 1).
    pub grid: f64,
    /// Merge table `[a, b, merged]`: token `merged` is the walk of `a` followed by that of `b`.
    /// Entry `i` defines token `10 + i`; tokens 0..=7 are the eight compass moves.
    pub merges: Vec<[u32; 3]>,
    /// Special token ids.
    pub tokens: PenTokens,
    /// Styles the model learned to draw like. Index 0 is the empty string, "any style".
    pub sources: Vec<String>,
    /// Longest sequence the graph handles; a drawing has at most `block_size - 1` tokens.
    pub block_size: u32,
    /// Hint vector length; must be [`HINT_FLAGS`].
    pub hints: usize,
    /// Default sampling settings.
    #[serde(default)]
    pub defaults: Defaults,
}

/// `model.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    /// Always [`FORMAT`].
    pub format: String,
    /// Format version (at most [`FORMAT_VERSION`]).
    pub format_version: u32,
    /// Stable model id; it names the install directory.
    pub id: String,
    /// Model version.
    pub version: String,
    /// Name shown to the user.
    pub name: String,
    /// Licence and attribution text shown to the user before installing.
    pub license: String,
    /// BCP 47 language tags the prompt reader handles.
    #[serde(default)]
    pub languages: Vec<String>,
    /// The graph.
    pub graph: GraphSpec,
    /// The prompt tokenizer.
    pub tokenizer: TokenizerSpec,
    /// The pen-token vocabulary.
    pub sketch: SketchSpec,
    /// Free text naming the training data.
    #[serde(default)]
    pub data: String,
    /// Every file in the bundle except the manifest, with size and SHA-256. Must list the graph
    /// and the merge list.
    pub files: BTreeMap<String, FileEntry>,
    /// Free-form provenance (training run, data sources). Shown, never interpreted.
    pub provenance: serde_json::Value,
}

impl Manifest {
    /// Total size of the listed files in bytes.
    pub fn total_bytes(&self) -> u64 {
        self.files.values().map(|f| f.bytes).sum()
    }

    /// The styles a request may name: the manifest's sources without the "any" entry.
    pub fn styles(&self) -> Vec<String> {
        self.sketch
            .sources
            .iter()
            .filter(|s| !s.is_empty())
            .cloned()
            .collect()
    }
}

/// A file name that stays inside the bundle directory.
pub(crate) fn plain_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\', ':']) && !name.starts_with('.')
}

/// Parses and validates `model.json`. Checks only the manifest itself; whether the files
/// match their checksums is [`crate::bundle::ModelBundle::open`]'s job.
pub fn parse_manifest(bytes: &[u8]) -> Result<Manifest, SketchError> {
    let bad = |m: &str| SketchError::Manifest(m.to_string());
    let m: Manifest =
        serde_json::from_slice(bytes).map_err(|e| SketchError::Manifest(e.to_string()))?;
    if m.format != FORMAT {
        return Err(SketchError::Manifest(format!(
            "unknown format {:?}",
            m.format
        )));
    }
    if m.format_version > FORMAT_VERSION {
        return Err(SketchError::TooNew(m.format_version));
    }
    if m.format_version == 0 {
        return Err(bad("formatVersion 0"));
    }
    // the id names a directory
    if m.id.is_empty()
        || m.id.len() > 128
        || !m
            .id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(SketchError::Manifest(format!("bad model id {:?}", m.id)));
    }
    if m.graph.inputs != GRAPH_INPUTS || m.graph.output != GRAPH_OUTPUT {
        return Err(bad(
            "the graph's inputs or output are not the ones this version of Penroam feeds",
        ));
    }
    if m.tokenizer.kind != "clip-bpe" || !(3..=512).contains(&m.tokenizer.positions) {
        return Err(bad("unsupported tokenizer"));
    }
    for required in [&m.graph.file, &m.tokenizer.merges] {
        if !m.files.contains_key(required) {
            return Err(SketchError::Manifest(format!(
                "{required} is not listed in files"
            )));
        }
    }
    for name in std::iter::once(&m.graph.file)
        .chain(std::iter::once(&m.tokenizer.merges))
        .chain(m.files.keys())
    {
        if !plain_name(name) {
            return Err(SketchError::Manifest(format!("bad file name {name:?}")));
        }
    }
    let s = &m.sketch;
    if !(s.grid.is_finite() && s.grid > 0.0) {
        return Err(bad("unusable grid"));
    }
    if s.hints != HINT_FLAGS {
        return Err(bad("unsupported hint vector"));
    }
    if s.block_size < 2 {
        return Err(bad("unusable blockSize"));
    }
    if s.sources.first().map(String::as_str) != Some("") {
        return Err(bad("sources must start with the empty \"any style\" entry"));
    }
    if !(s.defaults.guidance.is_finite() && s.defaults.temperature.is_finite()) {
        return Err(bad("unusable sampling defaults"));
    }
    // The merge table defines tokens 10.. in order, each from tokens that already exist.
    if s.merges.len() > MAX_MERGES {
        return Err(bad("merge table is too large"));
    }
    for (i, [a, b, c]) in s.merges.iter().enumerate() {
        let defined = 10 + i as u32;
        if *c != defined || *a >= defined || *b >= defined {
            return Err(SketchError::Manifest(format!("bad merge {i}")));
        }
    }
    let n = 10 + s.merges.len() as u32;
    let t = &s.tokens;
    if (t.down, t.up, t.pad, t.end, t.word, t.bos) != (8, 9, n, n + 1, n + 2, n + 3) {
        return Err(bad("special tokens do not follow the merge table"));
    }
    Ok(m)
}
