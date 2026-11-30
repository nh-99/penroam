//! The prompt tokenizer: CLIP's byte-level BPE, rebuilt from the bundle's merge list.
//!
//! Only the merge list ships (`merges.txt`, one `a b` pair per line, rank = line number). The
//! vocabulary is derived from it the way CLIP builds it: the 256 byte symbols in GPT-2's
//! order (printable bytes first), the same again with an end-of-word `</w>` suffix, one token
//! per merge, then the begin and end markers. The ids therefore match the ones the prompt
//! reader was trained with without shipping a 1 MB vocabulary file.
//!
//! This is a port of the training pipeline's Python `Tokenizer`, and it must agree with it on
//! every input: the tests replay prompts (accents, CJK, contractions, over-long text) recorded
//! from the reference. Where the reference is quirky the quirk is kept on purpose: an unknown
//! symbol becomes the end token, text is NFC-normalised and lower-cased first, and `\p{L}` and
//! `\p{N}` mean the Unicode general categories starting with L and N.

use crate::manifest::SketchError;
use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

/// CLIP's contractions, tried in this order wherever a word could start.
const CONTRACTIONS: [&str; 7] = ["'s", "'t", "'re", "'ve", "'m", "'ll", "'d"];

/// GPT-2's byte-to-character table: printable bytes map to themselves, the rest to code points
/// from 256 up, so no symbol is whitespace or a control character.
fn byte_symbols() -> Vec<char> {
    let mut out = Vec::with_capacity(256);
    let mut n = 0u32;
    for b in 0u32..256 {
        if printable(b) {
            out.push(char::from_u32(b).expect("a byte is a scalar value"));
        } else {
            out.push(char::from_u32(256 + n).expect("below the surrogates"));
            n += 1;
        }
    }
    out
}

fn printable(b: u32) -> bool {
    (33..=126).contains(&b) || (161..=172).contains(&b) || b >= 174
}

fn is_letter(c: char) -> bool {
    matches!(
        c.general_category(),
        GeneralCategory::UppercaseLetter
            | GeneralCategory::LowercaseLetter
            | GeneralCategory::TitlecaseLetter
            | GeneralCategory::ModifierLetter
            | GeneralCategory::OtherLetter
    )
}

fn is_number(c: char) -> bool {
    matches!(
        c.general_category(),
        GeneralCategory::DecimalNumber
            | GeneralCategory::LetterNumber
            | GeneralCategory::OtherNumber
    )
}

/// Python's `str.isspace`: Unicode white space plus the four information separators.
fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// CLIP's pre-tokenizer, `'s|'t|'re|'ve|'m|'ll|'d|\p{L}+|\p{N}|[^\s\p{L}\p{N}]+`, as a scanner:
/// white space is skipped and at each position the alternatives are tried in that order.
pub fn split_words(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if is_space(c) {
            i += 1;
            continue;
        }
        let rest = &chars[i..];
        let hit = CONTRACTIONS.iter().find(|s| {
            let s: Vec<char> = s.chars().collect();
            rest.starts_with(&s)
        });
        let end = if let Some(s) = hit {
            i + s.chars().count()
        } else if is_letter(c) {
            let mut j = i + 1;
            while j < chars.len() && is_letter(chars[j]) {
                j += 1;
            }
            j
        } else if is_number(c) {
            i + 1
        } else {
            let mut j = i + 1;
            while j < chars.len()
                && !(is_space(chars[j]) || is_letter(chars[j]) || is_number(chars[j]))
            {
                j += 1;
            }
            j
        };
        out.push(chars[i..end].iter().collect());
        i = end;
    }
    out
}

/// CLIP BPE from its merge list.
#[derive(Debug, Clone)]
pub struct Tokenizer {
    bytes: Vec<char>,
    ids: HashMap<String, u32>,
    /// Merge rank by the two symbols joined with one space (symbols never contain a space).
    ranks: HashMap<String, usize>,
    bos: u32,
    eos: u32,
    positions: usize,
}

impl Tokenizer {
    /// Builds the tokenizer from merge lines (`"a b"`), keeping at most `positions` ids per
    /// prompt, begin and end tokens included.
    pub fn new(merges: &[String], positions: usize) -> Tokenizer {
        let bytes = byte_symbols();
        let keep: Vec<usize> = (0..256).filter(|b| printable(*b as u32)).collect();
        let rest: Vec<usize> = (0..256).filter(|b| !printable(*b as u32)).collect();
        let base: Vec<String> = keep
            .iter()
            .chain(&rest)
            .map(|&b| bytes[b].to_string())
            .collect();
        let mut vocab: Vec<String> = base.clone();
        vocab.extend(base.iter().map(|s| format!("{s}</w>")));
        vocab.extend(merges.iter().map(|m| m.replace(' ', "")));
        vocab.push("<|startoftext|>".into());
        vocab.push("<|endoftext|>".into());
        // later duplicates win, as in the reference's dict comprehension
        let ids: HashMap<String, u32> = vocab
            .into_iter()
            .enumerate()
            .map(|(i, t)| (t, i as u32))
            .collect();
        let ranks = merges
            .iter()
            .enumerate()
            .map(|(i, m)| (m.clone(), i))
            .collect();
        let bos = ids["<|startoftext|>"];
        let eos = ids["<|endoftext|>"];
        Tokenizer {
            bytes,
            ids,
            ranks,
            bos,
            eos,
            positions,
        }
    }

    /// Reads a merge list: every non-blank line, trailing newline removed.
    pub fn from_merges_text(text: &str, positions: usize) -> Tokenizer {
        let lines: Vec<String> = text
            .split_inclusive('\n')
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.strip_suffix('\n').unwrap_or(l).to_string())
            .collect();
        Tokenizer::new(&lines, positions)
    }

    /// Reads a merge list file.
    pub fn from_file(path: &std::path::Path, positions: usize) -> Result<Tokenizer, SketchError> {
        let text =
            std::fs::read(path).map_err(|e| SketchError::Io(format!("{}: {e}", path.display())))?;
        let text = String::from_utf8(text)
            .map_err(|_| SketchError::Manifest("the merge list is not UTF-8".into()))?;
        Ok(Tokenizer::from_merges_text(&text, positions))
    }

    /// Id of the begin-of-text token.
    pub fn bos(&self) -> u32 {
        self.bos
    }

    /// Id of the end-of-text token.
    pub fn eos(&self) -> u32 {
        self.eos
    }

    /// BPE of one word: its UTF-8 bytes as symbols, the last carrying `</w>`, then the
    /// lowest-ranked adjacent pair merged (every occurrence, left to right) until none is left.
    fn bpe(&self, word: &str) -> Vec<String> {
        let mut s: Vec<String> = word
            .bytes()
            .map(|b| self.bytes[b as usize].to_string())
            .collect();
        if let Some(last) = s.last_mut() {
            last.push_str("</w>");
        }
        while s.len() > 1 {
            // lowest rank, the leftmost pair on ties
            let best = (0..s.len() - 1)
                .filter_map(|i| {
                    self.ranks
                        .get(&format!("{} {}", s[i], s[i + 1]))
                        .map(|r| (*r, i))
                })
                .min();
            let Some((_, at)) = best else { break };
            let (a, b) = (s[at].clone(), s[at + 1].clone());
            let mut out = Vec::with_capacity(s.len());
            let mut i = 0;
            while i < s.len() {
                if i + 1 < s.len() && s[i] == a && s[i + 1] == b {
                    out.push(format!("{a}{b}"));
                    i += 2;
                } else {
                    out.push(s[i].clone());
                    i += 1;
                }
            }
            s = out;
        }
        s
    }

    /// The prompt as token ids: begin, the words' BPE units, end. Text beyond the reader's
    /// positions is cut. An empty prompt gives just begin and end, which asks for an untold
    /// drawing.
    pub fn encode(&self, text: &str) -> Vec<i64> {
        let text: String = text.nfc().collect::<String>().to_lowercase();
        let mut ids: Vec<i64> = vec![self.bos as i64];
        for word in split_words(&text) {
            for unit in self.bpe(&word) {
                ids.push(self.ids.get(&unit).copied().unwrap_or(self.eos) as i64);
            }
        }
        ids.truncate(self.positions - 1);
        ids.push(self.eos as i64);
        ids
    }
}
