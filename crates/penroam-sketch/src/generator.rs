//! The generator session: one ONNX Runtime run turns a prompt into a drawing's pen tokens.
//!
//! The whole generation (prompt reader, sampler, the loop over pen tokens) is one graph, so
//! this module only feeds the eight input tensors ([`GraphInputs`]) and reads the token list
//! back; [`crate::decode`] turns it into strokes. A run takes from a fraction of a second to a
//! few seconds on a desktop CPU, so callers run [`Generator::generate`] off the UI thread.
//!
//! Sampling is seeded and deterministic: the same bundle, prompt, settings and seed give the
//! same tokens on any machine that runs the same runtime build. The graph uses ONNX `Loop`,
//! `If` and 64-bit shifts (opset 18), which ONNX Runtime 1.22 supports; a runtime that does
//! not fails when the model loads, not mid-drawing.
//!
//! Loading runs native code on a file that was not part of the app, so the app wraps
//! [`Generator::load`] in a crash guard (see `apps/desktop-mobile/src-tauri/src/sketch.rs`).

use crate::bundle::ModelBundle;
use crate::decode::{decode, Drawing, Walks};
use crate::manifest::{Manifest, SketchError};
use crate::request::{GraphInputs, Options};
use crate::tokenizer::Tokenizer;
use ort::session::Session;
use ort::value::Tensor;
use std::path::Path;

fn rt(e: impl std::fmt::Display) -> SketchError {
    SketchError::Runtime(e.to_string())
}

/// A loaded sketch model: the graph's session with the tokenizer and decoder tables.
pub struct Generator {
    bundle: ModelBundle,
    tokenizer: Tokenizer,
    walks: Walks,
    session: Session,
}

impl Generator {
    /// Verifies the packed bundle in `dir` and loads it (two intra-op threads: drawing happens
    /// in the background and must not take the whole CPU).
    pub fn load(dir: &Path) -> Result<Generator, SketchError> {
        Self::from_bundle(ModelBundle::open(dir)?)
    }

    /// Loads a bundle that was opened already, verified or not.
    pub fn from_bundle(bundle: ModelBundle) -> Result<Generator, SketchError> {
        let tokenizer =
            Tokenizer::from_file(&bundle.merges_path(), bundle.manifest.tokenizer.positions)?;
        let walks = Walks::new(&bundle.manifest.sketch)?;
        let session = Session::builder()
            .map_err(rt)?
            .with_intra_threads(2)
            .map_err(rt)?
            .commit_from_file(bundle.graph_path())
            .map_err(rt)?;
        Ok(Generator {
            bundle,
            tokenizer,
            walks,
            session,
        })
    }

    /// The loaded model's manifest.
    pub fn manifest(&self) -> &Manifest {
        &self.bundle.manifest
    }

    /// Runs the graph for already prepared inputs and returns the pen tokens (the end token
    /// excluded). This is the deterministic part; tests compare it to recorded tokens.
    pub fn run_tokens(&mut self, inputs: &GraphInputs) -> Result<Vec<i64>, SketchError> {
        let names = &self.bundle.manifest.graph;
        let n = inputs.input_ids.len();
        let ids = Tensor::from_array(([1usize, n], inputs.input_ids.clone().into_boxed_slice()))
            .map_err(rt)?;
        let hints = Tensor::from_array((
            [1usize, inputs.hints.len()],
            inputs.hints.to_vec().into_boxed_slice(),
        ))
        .map_err(rt)?;
        let one_i64 = |v: i64| Tensor::from_array(([1usize], vec![v].into_boxed_slice()));
        let one_f32 = |v: f32| Tensor::from_array(([1usize], vec![v].into_boxed_slice()));
        let outputs = self
            .session
            .run(ort::inputs![
                names.inputs[0].as_str() => ids,
                names.inputs[1].as_str() => hints,
                names.inputs[2].as_str() => one_i64(inputs.source).map_err(rt)?,
                names.inputs[3].as_str() => one_f32(inputs.guidance).map_err(rt)?,
                names.inputs[4].as_str() => one_f32(inputs.temperature).map_err(rt)?,
                names.inputs[5].as_str() => one_i64(inputs.top_k).map_err(rt)?,
                names.inputs[6].as_str() => one_i64(inputs.seed).map_err(rt)?,
                names.inputs[7].as_str() => one_i64(inputs.max_tokens).map_err(rt)?,
            ])
            .map_err(rt)?;
        let (shape, tokens) = outputs[names.output.as_str()]
            .try_extract_tensor::<i64>()
            .map_err(rt)?;
        if shape.len() != 1 {
            return Err(SketchError::Runtime(format!(
                "expected tokens [m], got {shape:?}"
            )));
        }
        Ok(tokens.to_vec())
    }

    /// Draws `options`: tokenizes, runs the graph, decodes the pen tokens into strokes and
    /// normalises them. The drawing can be empty when the model stopped before putting the pen
    /// down; another seed usually helps.
    pub fn generate(&mut self, options: &Options) -> Result<Drawing, SketchError> {
        let inputs = GraphInputs::new(options, &self.bundle.manifest, &self.tokenizer)?;
        let tokens = self.run_tokens(&inputs)?;
        let strokes = decode(&tokens, &self.walks, &self.bundle.manifest.sketch);
        Ok(Drawing::from_strokes(&strokes))
    }
}
