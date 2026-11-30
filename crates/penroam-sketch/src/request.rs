//! What the generator graph is asked: [`Options`] from the caller, checked against a model's
//! manifest and turned into the graph's eight input tensors ([`GraphInputs`]).
//!
//! Nothing here needs ONNX Runtime, so the whole request path (tokenizing, style lookup, hint
//! flags, defaults) is tested without it. The tensor layout is the graph contract in
//! `docs/formats/sketch-model.md`.

use crate::manifest::{Manifest, SketchError, HINT_FLAGS};
use crate::tokenizer::Tokenizer;

/// A request to draw something.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// What to draw, in a few words ("neutron", "a cat on a bicycle"). Empty draws whatever
    /// the model likes.
    pub prompt: String,
    /// Another seed, another drawing; the same seed and settings draw the same thing.
    pub seed: u32,
    /// A style the model learned (one of [`Manifest::styles`]); `None` for any.
    pub style: Option<String>,
    /// How hard the drawing follows the words; 1 ignores them. `None` for the model's default.
    pub guidance: Option<f32>,
    /// Randomness; 0 or less always draws the same thing. `None` for the model's default.
    pub temperature: Option<f32>,
    /// Sample only from the `k` likeliest moves; 0 for all.
    pub top_k: u32,
    /// Ink length over the drawing's longer side, about 2 to 20 (more is busier); `None` lets
    /// the model choose.
    pub ink: Option<f32>,
    /// Number of strokes to ask for; `None` lets the model choose.
    pub strokes: Option<u32>,
    /// Longest drawing in pen tokens; `None` for the longest the model handles.
    pub max_tokens: Option<u32>,
}

impl Options {
    /// A request for `prompt` with every other setting left to the model.
    pub fn new(prompt: impl Into<String>, seed: u32) -> Options {
        Options {
            prompt: prompt.into(),
            seed,
            style: None,
            guidance: None,
            temperature: None,
            top_k: 0,
            ink: None,
            strokes: None,
            max_tokens: None,
        }
    }
}

/// The hint flags: the drawing's ink length and stroke count, each written as two decimal
/// digits with ten flags per digit. A hint left out leaves its flags at zero.
pub fn hint_flags(ink: Option<f32>, strokes: Option<u32>) -> [f32; HINT_FLAGS] {
    let mut flags = [0.0f32; HINT_FLAGS];
    let values = [
        // round half to even, as the reference does
        ink.map(|v| (2.0 * f64::from(v)).round_ties_even().clamp(0.0, 99.0) as u32),
        strokes.map(|v| v.min(99)),
    ];
    for (i, v) in values.into_iter().enumerate() {
        if let Some(v) = v {
            flags[10 * (2 * i) + (v / 10) as usize] = 1.0;
            flags[10 * (2 * i + 1) + (v % 10) as usize] = 1.0;
        }
    }
    flags
}

/// The graph's input tensors for one drawing (batch size 1).
#[derive(Debug, Clone, PartialEq)]
pub struct GraphInputs {
    /// `input_ids`, int64 `[1, n]`: begin, the prompt's tokens, end.
    pub input_ids: Vec<i64>,
    /// `hints`, float32 `[1, 40]`.
    pub hints: [f32; HINT_FLAGS],
    /// `source`, int64 `[1]`: index of the style in the manifest's `sources`, 0 for any.
    pub source: i64,
    /// `guidance`, float32 `[1]`.
    pub guidance: f32,
    /// `temperature`, float32 `[1]`.
    pub temperature: f32,
    /// `top_k`, int64 `[1]`.
    pub top_k: i64,
    /// `seed`, int64 `[1]`.
    pub seed: i64,
    /// `max_tokens`, int64 `[1]`.
    pub max_tokens: i64,
}

impl GraphInputs {
    /// Checks `options` against the model and fills in its defaults. The prompt is trimmed
    /// before tokenizing. An unknown style is an error that names the styles there are.
    pub fn new(
        options: &Options,
        manifest: &Manifest,
        tokenizer: &Tokenizer,
    ) -> Result<GraphInputs, SketchError> {
        let sketch = &manifest.sketch;
        let source = match options.style.as_deref() {
            None | Some("") => 0,
            Some(style) => sketch
                .sources
                .iter()
                .position(|s| s == style)
                .ok_or_else(|| {
                    SketchError::Request(format!(
                        "unknown style {style:?}; this model knows {}",
                        manifest.styles().join(", ")
                    ))
                })?,
        };
        let guidance = options.guidance.unwrap_or(sketch.defaults.guidance);
        let temperature = options.temperature.unwrap_or(sketch.defaults.temperature);
        if !(guidance.is_finite() && temperature.is_finite()) {
            return Err(SketchError::Request(
                "guidance and temperature must be numbers".into(),
            ));
        }
        let longest = i64::from(sketch.block_size) - 1;
        Ok(GraphInputs {
            input_ids: tokenizer.encode(options.prompt.trim()),
            hints: hint_flags(options.ink, options.strokes),
            source: source as i64,
            guidance,
            temperature,
            top_k: i64::from(options.top_k),
            seed: i64::from(options.seed),
            max_tokens: options
                .max_tokens
                .map_or(longest, |m| i64::from(m).clamp(1, longest)),
        })
    }
}
