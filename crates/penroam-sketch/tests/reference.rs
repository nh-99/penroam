//! Replays fixtures recorded from the model's Python reference: prompt token ids, hint flags,
//! the request tensors, and decoded strokes. None of it needs ONNX Runtime.

mod common;

use common::*;
use penroam_sketch::manifest::parse_manifest;
use penroam_sketch::request::hint_flags;
use penroam_sketch::{decode::decode, GraphInputs, ModelBundle, Options, Tokenizer, Walks};

fn tokenizer() -> Tokenizer {
    let b = ModelBundle::open(&tiny_dir()).unwrap();
    Tokenizer::from_file(&b.merges_path(), b.manifest.tokenizer.positions).unwrap()
}

#[test]
fn prompts_tokenize_like_the_reference() {
    let tok = tokenizer();
    let fixture = json(&fixtures().join("tokens.json"));
    let prompts = fixture["prompts"].as_array().unwrap();
    assert!(prompts.len() >= 15);
    for p in prompts {
        let text = p["text"].as_str().unwrap();
        let want: Vec<i64> = p["ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap())
            .collect();
        assert_eq!(tok.encode(text), want, "prompt {text:?}");
    }
    // text beyond the prompt reader's 77 positions is cut, and the end token stays last
    let ids = tok.encode(&"a very long prompt ".repeat(40));
    assert_eq!((ids.len(), ids[0], ids[76]), (77, 49406, 49407));
}

#[test]
fn tokenizer_special_ids_are_clips() {
    let tok = tokenizer();
    assert_eq!((tok.bos(), tok.eos()), (49406, 49407));
    assert_eq!(tok.encode(""), vec![49406, 49407]);
}

fn close(got: &[Vec<[f32; 2]>], want: &serde_json::Value, tol: f64, what: &str) {
    let want = want.as_array().unwrap();
    assert_eq!(got.len(), want.len(), "{what}: stroke count");
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        let w = w.as_array().unwrap();
        assert_eq!(g.len(), w.len(), "{what}: stroke {i} length");
        for (k, (gp, wp)) in g.iter().zip(w).enumerate() {
            for d in 0..2 {
                let (a, b) = (f64::from(gp[d]), wp[d].as_f64().unwrap());
                assert!(
                    (a - b).abs() < tol,
                    "{what}: stroke {i} point {k}: {a} vs {b}"
                );
            }
        }
    }
}

fn narrow(strokes: Vec<Vec<[f64; 2]>>) -> Vec<Vec<[f32; 2]>> {
    strokes
        .into_iter()
        .map(|s| s.into_iter().map(|p| [p[0] as f32, p[1] as f32]).collect())
        .collect()
}

fn tokens_of(v: &serde_json::Value) -> Vec<i64> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_i64().unwrap())
        .collect()
}

#[test]
fn requests_and_decoding_match_the_tiny_reference_cases() {
    let bundle = ModelBundle::open(&tiny_dir()).unwrap();
    let tok = tokenizer();
    let walks = Walks::new(&bundle.manifest.sketch).unwrap();
    let expected = json(&tiny_dir().join("expected.json"));
    let cases = expected["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 4);
    for c in cases {
        let prompt = c["prompt"].as_str().unwrap();
        let mut o = Options::new(prompt, c["seed"].as_u64().unwrap() as u32);
        let style = bundle.manifest.sketch.sources[c["source"].as_u64().unwrap() as usize].clone();
        o.style = (!style.is_empty()).then_some(style);
        o.guidance = Some(c["guidance"].as_f64().unwrap() as f32);
        o.temperature = Some(c["temperature"].as_f64().unwrap() as f32);
        o.top_k = c["top_k"].as_u64().unwrap() as u32;
        o.max_tokens = Some(c["max_tokens"].as_u64().unwrap() as u32);
        if let Some(h) = c["hints"].as_object() {
            o.ink = Some(h["ink"].as_f64().unwrap() as f32);
            o.strokes = Some(h["strokes"].as_u64().unwrap() as u32);
        }
        let g = GraphInputs::new(&o, &bundle.manifest, &tok).unwrap();
        assert_eq!(g.input_ids, tokens_of(&c["input_ids"]), "{prompt:?} ids");
        let flags: Vec<f64> = c["hint_flags"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        assert_eq!(
            g.hints.iter().map(|v| f64::from(*v)).collect::<Vec<_>>(),
            flags,
            "{prompt:?} hints"
        );
        assert_eq!(g.source, c["source"].as_i64().unwrap());
        assert_eq!(g.seed, c["seed"].as_i64().unwrap());
        assert_eq!(g.max_tokens, c["max_tokens"].as_i64().unwrap());

        let strokes = decode(&tokens_of(&c["tokens"]), &walks, &bundle.manifest.sketch);
        close(&narrow(strokes), &c["strokes"], 1e-5, prompt);
    }
}

#[test]
fn decoding_matches_the_reference_with_the_real_merge_table() {
    let fixture = json(&fixtures().join("decode.json"));
    let mut manifest = json(&tiny_dir().join("model.json"));
    manifest["sketch"]["grid"] = fixture["grid"].clone();
    manifest["sketch"]["merges"] = fixture["merges"].clone();
    let n = 10 + fixture["merges"].as_array().unwrap().len();
    manifest["sketch"]["tokens"] = serde_json::json!({
        "down": 8, "up": 9, "pad": n, "end": n + 1, "word": n + 2, "bos": n + 3 });
    let m = parse_manifest(&serde_json::to_vec(&manifest).unwrap()).unwrap();
    let walks = Walks::new(&m.sketch).unwrap();
    for c in fixture["cases"].as_array().unwrap() {
        let strokes = decode(&tokens_of(&c["tokens"]), &walks, &m.sketch);
        close(
            &narrow(strokes),
            &c["strokes"],
            1e-5,
            c["prompt"].as_str().unwrap(),
        );
    }
}

#[test]
fn hint_flags_write_two_digits_per_hint() {
    let on = |f: [f32; 40]| {
        f.iter()
            .enumerate()
            .filter(|(_, v)| **v == 1.0)
            .map(|(i, _)| i)
            .collect::<Vec<_>>()
    };
    assert!(on(hint_flags(None, None)).is_empty());
    // ink 6.0 -> 12, strokes 5 -> 05
    assert_eq!(on(hint_flags(Some(6.0), Some(5))), vec![1, 12, 20, 35]);
    assert_eq!(on(hint_flags(None, Some(120))), vec![29, 39]);
    // ink is rounded half to even and clipped: 2 * 0.25 = 0.5 -> 0, 2 * 0.75 = 1.5 -> 2
    assert_eq!(on(hint_flags(Some(0.25), None)), vec![0, 10]);
    assert_eq!(on(hint_flags(Some(0.75), None)), vec![0, 12]);
    assert_eq!(on(hint_flags(Some(500.0), None)), vec![9, 19]);
}

#[test]
fn drawings_are_normalised_to_the_origin_and_unit_longer_side() {
    let d =
        penroam_sketch::Drawing::from_strokes(&[vec![[-0.5, 2.0], [0.5, 2.5]], vec![[0.0, 3.0]]]);
    assert_eq!((d.width, d.height), (1.0, 1.0));
    assert_eq!(d.strokes[0][0], [0.0, 0.0]);
    assert_eq!(d.strokes[0][1], [1.0, 0.5]);
    assert_eq!(d.strokes[1][0], [0.5, 1.0]);
    let empty = penroam_sketch::Drawing::from_strokes(&[]);
    assert!(empty.strokes.is_empty() && empty.width == 0.0);
    let dot = penroam_sketch::Drawing::from_strokes(&[vec![[3.0, 4.0]]]);
    assert_eq!(
        (dot.strokes[0][0], dot.width, dot.height),
        ([0.0, 0.0], 0.0, 0.0)
    );
}

#[test]
fn unknown_styles_are_refused_with_the_known_ones_named() {
    let bundle = ModelBundle::open(&tiny_dir()).unwrap();
    let mut o = Options::new("cat", 0);
    o.style = Some("oilpainting".into());
    let err = GraphInputs::new(&o, &bundle.manifest, &tokenizer())
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("oilpainting") && err.contains("quickdraw"),
        "{err}"
    );
    assert!(!bundle.manifest.styles().contains(&String::new()));
}

#[test]
fn manifests_that_break_a_rule_are_refused() {
    let good = json(&tiny_dir().join("model.json"));
    type Break = Box<dyn Fn(&mut serde_json::Value)>;
    let breakers: Vec<(&str, Break)> = vec![
        (
            "no files",
            Box::new(|m| {
                m.as_object_mut().unwrap().remove("files");
            }),
        ),
        ("format", Box::new(|m| m["format"] = "other".into())),
        ("id", Box::new(|m| m["id"] = "../x".into())),
        (
            "inputs",
            Box::new(|m| m["graph"]["inputs"] = serde_json::json!(["a"])),
        ),
        (
            "graph name",
            Box::new(|m| m["graph"]["file"] = "../model.onnx".into()),
        ),
        (
            "merges name",
            Box::new(|m| m["tokenizer"]["merges"] = ".hidden".into()),
        ),
        (
            "tokenizer",
            Box::new(|m| m["tokenizer"]["kind"] = "bpe".into()),
        ),
        ("grid", Box::new(|m| m["sketch"]["grid"] = 0.into())),
        (
            "sources",
            Box::new(|m| m["sketch"]["sources"] = serde_json::json!(["quickdraw"])),
        ),
        (
            "merge",
            Box::new(|m| m["sketch"]["merges"][5] = serde_json::json!([0, 1, 99])),
        ),
        (
            "specials",
            Box::new(|m| m["sketch"]["tokens"]["pad"] = 7.into()),
        ),
    ];
    for (what, f) in breakers {
        let mut m = good.clone();
        f(&mut m);
        assert!(
            parse_manifest(&serde_json::to_vec(&m).unwrap()).is_err(),
            "{what}"
        );
    }
    let mut newer = good.clone();
    newer["formatVersion"] = 2.into();
    assert!(matches!(
        parse_manifest(&serde_json::to_vec(&newer).unwrap()),
        Err(penroam_sketch::SketchError::TooNew(2))
    ));
    // unknown fields are ignored so a newer pipeline can add some
    let mut extra = good;
    extra["somethingNew"] = true.into();
    assert!(parse_manifest(&serde_json::to_vec(&extra).unwrap()).is_ok());
}

#[test]
fn packed_bundles_install_and_damaged_ones_do_not() {
    let models = tempfile::tempdir().unwrap();
    let manifest = packed_manifest();
    let bytes = archive(&manifest, &[("notes.txt", b"not listed")]);

    let inspected = penroam_sketch::inspect_archive(&bytes).unwrap();
    assert_eq!(inspected.id, "penroam-sketch");
    assert!(inspected.total_bytes() > 2_000_000);

    let bundle =
        penroam_sketch::install_archive_from(std::io::Cursor::new(&bytes), models.path()).unwrap();
    assert_eq!(bundle.dir, models.path().join("penroam-sketch"));
    assert!(bundle.dir.join("model.onnx").is_file());
    assert!(
        !bundle.dir.join("notes.txt").exists(),
        "unlisted files are dropped"
    );
    ModelBundle::open(&bundle.dir).unwrap();
    assert_eq!(penroam_sketch::installed(models.path()).len(), 1);

    // a damaged graph is refused and the installed copy stays
    let mut m: serde_json::Value = serde_json::from_slice(&manifest).unwrap();
    m["files"]["model.onnx"]["sha256"] = "0".repeat(64).into();
    let bad = archive(&serde_json::to_vec(&m).unwrap(), &[]);
    let err = penroam_sketch::install_archive_from(std::io::Cursor::new(&bad), models.path());
    assert!(matches!(err, Err(penroam_sketch::SketchError::Checksum(_))));
    ModelBundle::open(&bundle.dir).unwrap();
    assert_eq!(
        std::fs::read_dir(models.path()).unwrap().count(),
        1,
        "no staging left behind"
    );

    // a manifest that does not list its files is refused
    let mut m: serde_json::Value = serde_json::from_slice(&manifest).unwrap();
    m.as_object_mut().unwrap().remove("files");
    let unlisted = archive(&serde_json::to_vec(&m).unwrap(), &[]);
    assert!(
        penroam_sketch::install_archive_from(std::io::Cursor::new(&unlisted), models.path())
            .is_err()
    );

    // the archive as the release pipeline packs it installs too
    let shipped = tiny_dir().join("penroam-sketch-test-tiny.penroam-model");
    let other = tempfile::tempdir().unwrap();
    let b =
        penroam_sketch::install_archive_from(std::fs::File::open(shipped).unwrap(), other.path())
            .unwrap();
    assert_eq!(b.manifest.version, "test-tiny");
    assert_eq!(
        sha256(&std::fs::read(b.merges_path()).unwrap()),
        b.manifest.files["merges.txt"].sha256
    );

    // names that could leave the directory are refused
    let sneaky = archive(&manifest, &[("../evil", b"x")]);
    assert!(
        penroam_sketch::install_archive_from(std::io::Cursor::new(&sneaky), models.path()).is_err()
    );
    assert!(penroam_sketch::inspect_archive(b"not a zip").is_err());
}
