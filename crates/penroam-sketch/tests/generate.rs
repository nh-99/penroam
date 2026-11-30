//! Runs the tiny random-weights graph with ONNX Runtime and compares with the reference.
//!
//! The graph's sampling is seeded and counter-based, so every case must reproduce the
//! reference's tokens exactly, not approximately: a difference means the runtime evaluates an
//! operator differently (Loop, If, 64-bit shifts) or the inputs are laid out wrongly. The real
//! model is run by `real_model_draws_a_picture`, ignored by default because the model is not
//! kept in the repository.

mod common;

use common::*;
use penroam_sketch::{Generator, GraphInputs, ModelBundle, Options, Tokenizer};

fn options_of(c: &serde_json::Value, styles: &[String]) -> Options {
    let mut o = Options::new(
        c["prompt"].as_str().unwrap(),
        c["seed"].as_u64().unwrap() as u32,
    );
    let style = &styles[c["source"].as_u64().unwrap() as usize];
    o.style = (!style.is_empty()).then(|| style.clone());
    o.guidance = Some(c["guidance"].as_f64().unwrap() as f32);
    o.temperature = Some(c["temperature"].as_f64().unwrap() as f32);
    o.top_k = c["top_k"].as_u64().unwrap() as u32;
    o.max_tokens = Some(c["max_tokens"].as_u64().unwrap() as u32);
    if let Some(h) = c["hints"].as_object() {
        o.ink = Some(h["ink"].as_f64().unwrap() as f32);
        o.strokes = Some(h["strokes"].as_u64().unwrap() as u32);
    }
    o
}

#[test]
fn the_tiny_graph_reproduces_the_reference_tokens() {
    let mut g = Generator::from_bundle(ModelBundle::open(&tiny_dir()).unwrap()).unwrap();
    let tok = Tokenizer::from_file(
        &tiny_dir().join("merges.txt"),
        g.manifest().tokenizer.positions,
    )
    .unwrap();
    let expected = json(&tiny_dir().join("expected.json"));
    for c in expected["cases"].as_array().unwrap() {
        let o = options_of(c, &g.manifest().sketch.sources.clone());
        let inputs = GraphInputs::new(&o, g.manifest(), &tok).unwrap();
        let want: Vec<i64> = c["tokens"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t.as_i64().unwrap())
            .collect();
        assert_eq!(g.run_tokens(&inputs).unwrap(), want, "{:?}", o.prompt);
        // and again: the same seed draws the same thing
        assert_eq!(
            g.run_tokens(&inputs).unwrap(),
            want,
            "{:?} (second run)",
            o.prompt
        );
    }
}

#[test]
fn generate_decodes_and_normalises() {
    let mut g = Generator::from_bundle(ModelBundle::open(&tiny_dir()).unwrap()).unwrap();
    let expected = json(&tiny_dir().join("expected.json"));
    // the second case draws one stroke
    let c = &expected["cases"][1];
    let d = g
        .generate(&options_of(c, &g.manifest().sketch.sources.clone()))
        .unwrap();
    assert_eq!(d.strokes.len(), c["strokes"].as_array().unwrap().len());
    assert!(d
        .strokes
        .iter()
        .flatten()
        .all(|p| p[0] >= 0.0 && p[1] >= 0.0 && p[0] <= 1.0 && p[1] <= 1.0));
    assert_eq!(d.width.max(d.height), 1.0);
}

#[test]
fn an_installed_bundle_loads_after_verification() {
    let models = tempfile::tempdir().unwrap();
    let bytes = archive(&packed_manifest(), &[]);
    let b =
        penroam_sketch::install_archive_from(std::io::Cursor::new(bytes), models.path()).unwrap();
    let mut g = Generator::load(&b.dir).unwrap();
    g.generate(&Options::new("house", 3)).unwrap();
}

/// `PENROAM_SKETCH_MODEL=<a .penroam-model file> cargo test -p penroam-sketch --release
/// --features onnx -- --ignored real_model --nocapture`
#[test]
#[ignore = "needs the real model (PENROAM_SKETCH_MODEL)"]
fn real_model_draws_a_picture() {
    let file = std::env::var("PENROAM_SKETCH_MODEL").expect("PENROAM_SKETCH_MODEL");
    let models = tempfile::tempdir().unwrap();
    let t = std::time::Instant::now();
    let bundle =
        penroam_sketch::install_archive_from(std::fs::File::open(file).unwrap(), models.path())
            .unwrap();
    eprintln!("install (unpack + verify): {:?}", t.elapsed());
    let t = std::time::Instant::now();
    let mut g = Generator::from_bundle(bundle).unwrap();
    eprintln!("load: {:?}", t.elapsed());
    for prompt in ["neutron", "a cat", "house"] {
        let t = std::time::Instant::now();
        let d = g.generate(&Options::new(prompt, 1)).unwrap();
        let points: usize = d.strokes.iter().map(Vec::len).sum();
        eprintln!(
            "{prompt}: {} strokes, {points} points, {:.2} x {:.2}, {:?}",
            d.strokes.len(),
            d.width,
            d.height,
            t.elapsed()
        );
        assert!(!d.strokes.is_empty(), "{prompt} drew nothing");
    }
}
