# Sketch model bundle, format 1 (normative)

Status: implemented contract. Reference implementation: `crates/penroam-sketch` (manifest and
bundle checks in `manifest.rs` and `bundle.rs`, the prompt tokenizer in `tokenizer.rs`, the
decoder in `decode.rs`, the ONNX Runtime session in `generator.rs`) and the app's commands in
`apps/desktop-mobile/src-tauri/src/sketch.rs`.

The sketch model is what "sketch from words" runs: the user types a few words ("neutron") and
the model draws a matching sketch as ordinary ink strokes. It is optional and kept outside the
app. The app does not include one; a model is installed from a `.penroam-model` file the user
picks. (The signed catalog of §12c of
[`../protocol/sync-protocol-v1.md`](../protocol/sync-protocol-v1.md) has an entry kind for sketch
models, but the app does not download them yet.)

Generation is entirely on the device. The words, the drawing and the model's output are never
sent anywhere, and no part of this feature makes a network request. Once the user keeps a
drawing it is plain ink in the notebook; nothing about the model or the prompt is stored with it,
and removing the model changes nothing in any notebook.

## Files

A bundle is a directory:

```text
model.json    the manifest (below)
model.onnx    the generator graph (any name; listed in the manifest)
merges.txt    the prompt tokenizer's merge list (any name; listed in the manifest)
LICENSE       any other files the licence requires (listed in the manifest)
```

A packed bundle is a `.penroam-model` file (conventionally `<id>-<version>.penroam-model`): a zip
with those files at the top level. The manifest's `files` map
(`{ "<name>": { "sha256": "<lowercase hex>", "bytes": n } }`) has one entry for every file except
the manifest. It is the same container and the same rules as the handwriting model's
([`handwriting-model.md`](handwriting-model.md)), with a different manifest and format name.

Installing (`install_archive_from`) streams the archive into a staging directory, refuses names
with `/`, `\`, `:` or a leading `.`, caps the total at 512 MiB, verifies every file's size and
SHA-256 against the manifest, drops unlisted files and only then replaces
`<app data>/models/sketch/<id>/`. A failed install leaves the installed model in place. One
sketch model is installed at a time. The checksums arrive with the bundle, so they catch damage
and not substitution: the user is shown the name, version and licence before choosing to
install, and chooses what to trust.

## `model.json`

```json
{
  "format": "penroam-sketch-model",
  "formatVersion": 1,
  "id": "penroam-sketch",
  "version": "2026.11.1",
  "name": "Penroam sketch model",
  "license": "…shown to the user before installing…",
  "languages": ["en"],
  "graph": {
    "file": "model.onnx",
    "inputs": ["input_ids", "hints", "source", "guidance", "temperature", "top_k", "seed", "max_tokens"],
    "output": "tokens"
  },
  "tokenizer": { "kind": "clip-bpe", "merges": "merges.txt", "positions": 77 },
  "sketch": {
    "grid": 0.0125,
    "merges": [[0, 0, 10], [2, 2, 11], "…"],
    "tokens": { "down": 8, "up": 9, "pad": 1034, "end": 1035, "word": 1036, "bos": 1037 },
    "sources": ["", "quickdraw", "icons", "…"],
    "blockSize": 768,
    "hints": 40,
    "defaults": { "guidance": 2.0, "temperature": 0.6 }
  },
  "data": "free text naming the training data",
  "files": { "model.onnx": { "sha256": "…", "bytes": 177086972 }, "merges.txt": { "sha256": "…", "bytes": 524605 } },
  "provenance": { "…": "free-form, shown, never interpreted" }
}
```

Rules (`manifest::parse_manifest`):

* `format` must equal `penroam-sketch-model`; a `formatVersion` above 1 is refused ("newer than
  this version of Penroam supports"). Unknown fields are ignored.
* `id` is `[A-Za-z0-9_-]+` and names the install directory; `version` is opaque.
* `graph.inputs` and `graph.output` must be exactly the names above: a graph that wants other
  tensors cannot be run by this version. `sketch.hints` must be 40.
* File names (`graph.file`, `tokenizer.merges`, the keys of `files`) are plain
  names: no `/`, `\`, `:` or leading dot.
* `tokenizer.kind` is `clip-bpe`; `positions` (3 to 512) is the prompt reader's length, begin and
  end tokens included.
* `sketch.merges` is the pen vocabulary's merge table. Entry `i` is `[a, b, 10 + i]`: token
  `10 + i` is the walk of token `a` followed by that of token `b`, both already defined.
  Tokens 0 to 7 are the eight compass moves (below), 8 is pen down and 9 is pen up. The special
  tokens follow the table: with `n = 10 + merges.length`, `pad = n`, `end = n + 1`,
  `word = n + 2`, `bos = n + 3`.
* `sketch.sources[0]` must be `""`, meaning "any style". The other entries are the styles a
  request may name (the names of the datasets the model learned from, for example `quickdraw`
  or `icons`).
* `version`, `files` and `provenance` are required, and `files` must list the graph and the merge list. Fields
  the training pipeline writes for its own use (`minAppVersion`, `extraFiles`) are not part of the
  packed manifest, and other unknown fields are ignored. `sketch.graph` and `provenance` are
  free-form and shown, never interpreted.
* What keeps an app that cannot read a model from being offered it is the catalog entry (§12c),
  not the bundle.

## Graph contract

One `session.run` makes one drawing. The graph holds the whole generation: the prompt reader, a
sampler and the loop over pen tokens, so the app carries no sampler of its own.

| Input | Type and shape | Meaning |
|---|---|---|
| `input_ids` | int64 `[1, n]` | the prompt's token ids, begin to end. `n = 2` (nothing between) draws "untold" |
| `hints` | float32 `[1, 40]` | the ink-length and stroke-count hint flags, or zeros |
| `source` | int64 `[1]` | index into `sketch.sources`; 0 is any style |
| `guidance` | float32 `[1]` | classifier-free guidance; 1 ignores the words |
| `temperature` | float32 `[1]` | sampling temperature; 0 or less is greedy |
| `top_k` | int64 `[1]` | sample only from the k likeliest moves; 0 for all |
| `seed` | int64 `[1]` | sampling seed |
| `max_tokens` | int64 `[1]` | longest drawing in pen tokens, at most `blockSize - 1` |

Output `tokens`: int64 `[m]`, the drawing's pen tokens, the end token excluded.

Sampling is Gumbel-max with counter-based noise (splitmix64 over seed, step and vocabulary index),
so the same graph, inputs and seed give the same tokens on every machine. The graph uses ONNX
`Loop` and `If` and 64-bit shifts (opset 18); ONNX Runtime 1.22 runs it. A runtime that cannot
fails when the model is loaded.

**Hint flags.** Each of the two hints is written as two decimal digits, ten flags per digit:
`flags[10 * k + digit] = 1` with digits ordered ink tens, ink ones, stroke-count tens,
stroke-count ones. Ink is the ink length over the drawing's longer side (about 2 to 20; higher is
busier), stored as `round(2 · ink)` (half to even) clipped to 0 to 99; the stroke count is clipped
to 0 to 99. A hint that is left out leaves its flags at zero. The app currently sets neither.

## Prompt tokenizer

CLIP's byte-level BPE, rebuilt from `merges.txt` (one `a b` pair per line, rank = line number;
blank lines are skipped). Only the merge list ships; the vocabulary is derived from it as CLIP
builds it:

1. The 256 byte symbols in GPT-2's order: bytes 33 to 126, 161 to 172 and 174 to 255 map to the
   character with that code point, in that order; the other bytes follow, mapped to code points
   256 and up.
2. The same symbols again, each with `</w>` appended.
3. One token per merge line, the pair joined without the space.
4. `<|startoftext|>` and `<|endoftext|>`.

A prompt is encoded as follows (`tokenizer::Tokenizer::encode`):

1. Trim, normalise to Unicode NFC and lower-case.
2. Split into words with CLIP's pattern `'s|'t|'re|'ve|'m|'ll|'d|\p{L}+|\p{N}|[^\s\p{L}\p{N}]+`,
   as a scanner that tries the alternatives in that order at each position and skips white space.
   `\p{L}` and `\p{N}` are the Unicode general categories beginning with L and N.
3. For each word take its UTF-8 bytes as symbols, append `</w>` to the last one, and repeatedly
   merge the adjacent pair of lowest rank (the leftmost on a tie; every occurrence, left to
   right) until no pair is in the merge list.
4. Map each resulting unit to its id; a unit that is not in the vocabulary becomes the end token.
5. Put the begin token in front, keep at most `positions - 1` ids, and finish with the end token.

The tokenizer is a port of the training pipeline's Python reference; `tests/reference.rs` checks
it against ids recorded from that reference for prompts with accents, CJK, contractions, symbols
and over-long text.

## Decoder

Each pen token is a walk on a grid of `sketch.grid`-sized steps. Tokens 0 to 7 are the compass
moves `(1,0) (1,1) (0,1) (-1,1) (-1,0) (-1,-1) (0,-1) (1,-1)` (x right, y down), token 8 puts the
pen down at the current position, token 9 lifts it, and a merged token is the walk of its two
parts. Tokens at or past `pad` are ignored. Points are collected while the pen is down; each
pen-down run is a stroke. The decoder (`decode::decode`) then improves each stroke the way the
training data's own tooling did:

1. A 3-point average of the interior points.
2. Duplicate consecutive points are dropped, and corners are found: the points that lie further
   than half a grid step from the straight line between their neighbours, found by recursive
   splitting at the farthest point.
3. The corner polyline is cut at sharp turns (120 degrees or more), each piece is rounded with
   four Chaikin passes, and a walk that returns to within one grid step of its start, with no
   sharp turn, is rounded as a closed outline.
4. Each piece is resampled by length so that the stroke keeps its original point count.

Strokes of fewer than three points are returned as they are. Coordinates are in the model's
units: the longer side of the drawing is about 1, y points down and the first pen-down is near
the middle. The app normalises that (`Drawing::from_strokes`): translated so the smallest x and y
are 0 and scaled so the longer side is 1. The decoder is a port of the Python reference and is
checked against its output to 1e-5 (`tests/reference.rs`).

## Runtime

ONNX Runtime on the CPU with two intra-op threads, on a background thread. Linking is as for the
handwriting model: desktop and iOS use pyke's prebuilt runtime, Android loads Microsoft's
`libonnxruntime.so` (`ort` stays on `api-21`, see `apps/desktop-mobile/src-tauri/Cargo.toml`).

The model is loaded by the first drawing, not at launch, and then kept in memory until it is
removed or replaced. Loading and running it is native code on a downloaded file, so the app holds
the crash guard `penroam_search::model::LoadGuard` from the start of the load to the end of the
first drawing: two launches in a row that die inside it turn the model off (the settings show
why) until it is installed again or the app is updated. The app always opens.

## Provenance and licences

The weights of the Penroam sketch model are derived from PenGPT (Sam Greydanus, Apache 2.0,
<https://github.com/greydanus/pengpt>). The prompt reader is PenGPT's TinyCLIP stand-in: the
TinyCLIP text tower (MIT), tuned to SigLIP 2 (Apache 2.0). The CLIP merge list is the one CLIP
and its derivatives use. The training data and its licences are named in the bundle's `data` and
`provenance`, and the bundle's `license` text, which carries these attributions, is shown to the
user before installing. A model must carry a licence that allows redistribution, and its licence
text ships in the bundle. Model weights and benchmark datasets are not kept in this repository;
the only model files here are the tiny random-weights test bundle in
`crates/penroam-sketch/tests/fixtures/sketch-tiny/` (2.4 MB, no trained content).

## Tests and measurements

* `cargo test -p penroam-sketch` replays fixtures recorded from the Python reference: prompt ids,
  hint flags, request tensors and decoded strokes (also with the real model's merge table), and
  the install, checksum and name-safety rules. No runtime is needed.
* `cargo test -p penroam-sketch --features onnx` also runs the tiny random-weights graph with ONNX
  Runtime for four seeded cases and requires the reference's tokens exactly.
* The real model is run by hand, see [`../development.md`](../development.md#sketch-from-words).
