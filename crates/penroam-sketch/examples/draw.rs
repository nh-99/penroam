//! Draws a prompt with a bundle directory and writes an SVG: a way to try a model, and to time
//! it, without the app.
//!
//! ```text
//! cargo run -p penroam-sketch --release --features onnx --example draw -- \
//!     <bundle dir or .penroam-model file> "a cat" out.svg [seed] [style]
//! ```
//!
//! A packed `.penroam-model` file is unpacked and verified in a temporary directory first; a
//! directory must be an unpacked bundle, and its files are verified as well.

use penroam_sketch::{Generator, ModelBundle, Options};
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, prompt, out, rest @ ..] = &args[..] else {
        return Err(
            "usage: draw <bundle dir or .penroam-model> <prompt> <out.svg> [seed] [style]".into(),
        );
    };
    let path = std::path::Path::new(dir);
    let scratch = tempfile::tempdir()?;
    let bundle = if path.is_file() {
        penroam_sketch::install_archive_from(std::fs::File::open(path)?, scratch.path())?
    } else {
        ModelBundle::open(path)?
    };
    let t = Instant::now();
    let mut generator = Generator::from_bundle(bundle)?;
    eprintln!("loaded in {:?}", t.elapsed());
    let mut options = Options::new(prompt.as_str(), rest.first().map_or(Ok(0), |s| s.parse())?);
    options.style = rest.get(1).cloned();
    let t = Instant::now();
    let drawing = generator.generate(&options)?;
    eprintln!(
        "{} strokes, {} points in {:?}",
        drawing.strokes.len(),
        drawing.strokes.iter().map(Vec::len).sum::<usize>(),
        t.elapsed()
    );
    let scale = 400.0;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"-10 -10 {w} {h}\"><g fill=\"none\" stroke=\"#1a237e\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\">",
        w = drawing.width * scale + 20.0,
        h = drawing.height * scale + 20.0
    );
    for s in &drawing.strokes {
        let d: Vec<String> = s
            .iter()
            .map(|p| format!("{:.1},{:.1}", p[0] * scale, p[1] * scale))
            .collect();
        svg.push_str(&format!("<path d=\"M{}\"/>", d.join(" L")));
    }
    svg.push_str("</g></svg>");
    std::fs::write(out, svg)?;
    Ok(())
}
