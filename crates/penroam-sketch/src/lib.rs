//! Penroam sketch from words: type a few words and an on-device model draws a matching sketch
//! as ordinary ink strokes.
//!
//! * [`manifest`]: `model.json`, the description of a sketch model bundle, and its
//!   validation.
//! * [`bundle`]: opening a bundle directory with every file's size and SHA-256 verified, and
//!   installing or inspecting a packed `.penroam-model` archive.
//! * [`tokenizer`]: the prompt tokenizer, CLIP byte-level BPE built from the bundle's merge
//!   list, producing exactly the ids the model's prompt reader was trained on.
//! * [`request`]: everything the generator graph takes as input (prompt ids, style, hint flags,
//!   sampling settings), validated against the manifest and independent of any runtime.
//! * [`decode`]: pen tokens to strokes, with the curve smoothing the model's training data
//!   was drawn with.
//! * [`Drawing`]: the result, normalised for placing on a page.
//! * `generator` (feature `onnx`): the ONNX Runtime session that runs the graph.
//!
//! Generation is fully local: prompts and drawings never leave the device, and the crate has no
//! network code. A drawing is derived data until the user keeps it; the caller turns its strokes
//! into ordinary ink and the model plays no further part. The bundle contract, the tokenizer
//! and the decoder are specified in `docs/formats/sketch-model.md`.
//!
//! The tokenizer and the decoder are ports of the model's Python reference (`serving.py` in the
//! training pipeline). The tests replay fixtures made with that reference: token ids, hint
//! flags, decoded strokes and, with the `onnx` feature, a seeded generation through a tiny
//! random-weights graph, which must reproduce the reference's tokens exactly.

#![warn(missing_docs)]

pub mod bundle;
pub mod decode;
#[cfg(feature = "onnx")]
pub mod generator;
pub mod manifest;
pub mod request;
pub mod tokenizer;

pub use bundle::{inspect_archive, install_archive_from, installed, ModelBundle};
pub use decode::{Drawing, Walks};
#[cfg(feature = "onnx")]
pub use generator::Generator;
pub use manifest::{Manifest, SketchError};
pub use request::{GraphInputs, Options};
pub use tokenizer::Tokenizer;
