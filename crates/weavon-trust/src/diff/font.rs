use weavon_cos::{CosDoc, Dict, Name};

use crate::budget::Budget;
use crate::error::Result;

const TEXT_FONTS: [&[u8]; 4] = [b"Helvetica", b"Times", b"Courier", b"Arial"];
/// The ends of the glyph names of letters that are not in ASCII.
const LETTER_ENDS: [&[u8]; 16] = [
    b"acute",
    b"grave",
    b"dieresis",
    b"circumflex",
    b"tilde",
    b"cedilla",
    b"caron",
    b"ring",
    b"breve",
    b"ogonek",
    b"slash",
    b"germandbls",
    b"AE",
    b"ae",
    b"OE",
    b"oe",
];

#[derive(Debug, Clone, Copy)]
pub(super) struct Font {
    /// The reader draws the text with a text font of its own.
    is_built_in: bool,
    /// One bit for each code that can show something other than its letter.
    odd_codes: [u64; 4],
}

impl Font {
    pub(super) const UNKNOWN: Font = Font {
        is_built_in: false,
        odd_codes: [u64::MAX; 4],
    };

    pub(super) fn read(doc: &CosDoc<'_>, font: &Dict, budget: &mut Budget) -> Result<Font> {
        let has_type = |name: &[u8]| font.has_name(b"Subtype", name);
        if has_type(b"Type0") {
            return Ok(Font::UNKNOWN);
        }
        let encoding = budget.dict(doc, font.get(b"Encoding"))?.unwrap_or_default();
        let mut odd_codes = [0; 4];
        let mut code = 0;
        for item in budget.array(doc, encoding.get(b"Differences"))? {
            let Some(name) = item.as_name().map(Name::as_bytes) else {
                code = item.as_int().map_or(0, |code| code as usize);
                continue;
            };
            if let Some(codes) = odd_codes.get_mut(code / 64)
                && !is_letter_of(code, name)
            {
                *codes |= 1 << (code % 64);
            }
            code = code.wrapping_add(1);
        }
        let family = font.get_name(b"BaseFont").map(Name::as_bytes);
        let is_built_in = (has_type(b"Type1") || has_type(b"TrueType"))
            && family.is_some_and(|name| TEXT_FONTS.iter().any(|text| name.starts_with(text)))
            && font.get(b"FontDescriptor").is_none();
        Ok(Font {
            is_built_in,
            odd_codes,
        })
    }

    pub(super) fn has_letters(&self, text: &[u8]) -> bool {
        text.iter()
            .all(|&code| self.odd_codes[usize::from(code / 64)] >> (code % 64) & 1 == 0)
    }

    pub(super) fn is_plain(&self, text: &[u8]) -> bool {
        self.is_built_in && self.has_letters(text)
    }
}

fn is_letter_of(code: usize, name: &[u8]) -> bool {
    match code {
        0x20 => name == b"space",
        0x27 => matches!(name, b"quotesingle" | b"quoteright"),
        0x2D => matches!(name, b"hyphen" | b"minus"),
        0x60 => matches!(name, b"grave" | b"quoteleft"),
        0x21..=0x7E => *name == [code as u8],
        _ => LETTER_ENDS.iter().any(|end| name.ends_with(end)),
    }
}
