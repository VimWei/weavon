use weavon_core::byte_source::SliceSource;
use weavon_cos::{
    CosDoc, CosLimits, Dict, IncrementalWriter, Indirect, ObjRef, XrefEntry, XrefKind,
};

use crate::check::CheckLimits;
use crate::error::{Result, TrustError};
use crate::lexer::{Lexer, Token, is_whitespace};

const END_OF_FILE: &[u8] = b"%%EOF";

pub(crate) fn prefix(file: &[u8], end: usize) -> SliceSource<&[u8]> {
    SliceSource(&file[..end])
}

/// Returns limits that let no reader guess the objects of a damaged file.
/// Each reader can guess different objects.
pub(crate) fn strict(limits: &CosLimits) -> CosLimits {
    CosLimits {
        max_repair_len: 0,
        ..limits.clone()
    }
}

pub(crate) fn ends(file: &[u8], limits: &CheckLimits) -> Result<Vec<usize>> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(next) = file[at..].iter().position(|&byte| byte == b's') {
        let start = at + next;
        at = start + 1;
        if !file[start..].starts_with(b"startxref") {
            continue;
        }
        let mut lexer = Lexer::new(file, start + b"startxref".len());
        let is_offset = matches!(
            lexer.next(),
            Some((_, Token::Word(word))) if word.iter().all(u8::is_ascii_digit)
        );
        let blank = file[lexer.at()..]
            .iter()
            .take_while(|&&byte| is_whitespace(byte))
            .count();
        let end = lexer.at() + blank + END_OF_FILE.len();
        let has_marker = file
            .get(..end)
            .is_some_and(|head| head.ends_with(END_OF_FILE));
        if is_offset && has_marker {
            if found.len() == limits.max_revisions {
                return Err(TrustError::Limit("max_revisions"));
            }
            found.push(end + line_end(&file[end..]));
        }
    }
    Ok(found)
}

fn line_end(rest: &[u8]) -> usize {
    match rest {
        [b'\r', b'\n', ..] => 2,
        [b'\r' | b'\n', ..] => 1,
        _ => 0,
    }
}

pub(crate) fn ends_with_eof(doc: &CosDoc<'_>) -> bool {
    IncrementalWriter::new(doc).is_ok()
}

pub(crate) fn continues(before: &CosDoc<'_>, after: &CosDoc<'_>) -> bool {
    after.revisions().ends_with(before.revisions())
}

/// Returns whether an update of `after` has two lists of objects, one for
/// old readers and one for new readers.
pub(crate) fn has_hybrid_update(before: &CosDoc<'_>, after: &CosDoc<'_>) -> bool {
    let updates = after.revisions().len() - before.revisions().len();
    after.revisions()[..updates]
        .iter()
        .any(|revision| matches!(revision.xref, XrefKind::Hybrid { .. }))
}

pub(crate) fn last_irregular_update(
    file: &[u8],
    start: usize,
    ends: &[usize],
    limits: &CosLimits,
) -> Result<Option<usize>> {
    let mut last = None;
    let mut at = start;
    for &end in ends.iter().filter(|&&end| end > start) {
        let source = prefix(file, end);
        // The data of a stream can also have the marks of an end.
        let Ok(doc) = CosDoc::open(&source, strict(limits)) else {
            continue;
        };
        if !is_regular_update(&doc, &file[..end], at)? {
            last = Some(end);
        }
        at = end;
    }
    let has_tail = Lexer::new(file, at).next().is_some();
    Ok(if has_tail { Some(file.len()) } else { last })
}

fn is_regular_update(doc: &CosDoc<'_>, file: &[u8], start: usize) -> Result<bool> {
    let list = &doc.revisions()[0];
    let mut lexer = Lexer::new(file, start);
    while let Some((place, token)) = lexer.next() {
        let Token::Word(word) = token else {
            return Ok(false);
        };
        let offset = place.start as u64;
        let ends_with: &[u8] = match word {
            b"xref" => b"trailer",
            b"startxref" => {
                lexer.next();
                continue;
            }
            _ => {
                let data_end = if list.xref == (XrefKind::Stream { offset }) {
                    data_end(file, offset, &list.trailer)
                } else {
                    match listed_object(doc, word, offset)? {
                        Some(Indirect::Stream(stream)) => {
                            usize::try_from(stream.data_offset + stream.data_len).ok()
                        }
                        Some(Indirect::Object(_)) => Some(lexer.at()),
                        None => None,
                    }
                };
                let Some(data_end) = data_end else {
                    return Ok(false);
                };
                lexer.seek(data_end);
                b"endobj"
            }
        };
        let mut words = lexer.by_ref().map(|(_, token)| token);
        if !words.any(|token| token == Token::Word(ends_with)) {
            return Ok(false);
        }
        if ends_with == b"trailer" && !skip_dictionary(&mut lexer) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn listed_object(doc: &CosDoc<'_>, word: &[u8], offset: u64) -> Result<Option<Indirect>> {
    let number = std::str::from_utf8(word)
        .ok()
        .and_then(|word| word.parse().ok());
    let entry = number.and_then(|num| Some((num, doc.xref_entry(num)?)));
    match entry {
        Some((
            num,
            XrefEntry::InUse {
                offset: at,
                generation,
            },
        )) if at == offset => {
            let object = doc.get_object(ObjRef::new(num, generation));
            match object.map_err(TrustError::from) {
                Err(error) if error.is_damage() => Ok(None),
                object => object.map(Some),
            }
        }
        _ => Ok(None),
    }
}

fn data_end(file: &[u8], offset: u64, dict: &Dict) -> Option<usize> {
    let len = usize::try_from(dict.get_int(b"Length")?).ok()?;
    let mut lexer = Lexer::new(file, usize::try_from(offset).ok()?);
    lexer.find(|(_, token)| *token == Token::Word(b"stream"))?;
    let start = lexer.at() + line_end(&file[lexer.at()..]);
    start.checked_add(len)
}

fn skip_dictionary(lexer: &mut Lexer<'_>) -> bool {
    let mut depth = 0usize;
    for (_, token) in lexer {
        match token {
            Token::DictStart => depth += 1,
            Token::DictEnd if depth <= 1 => return depth == 1,
            Token::DictEnd => depth -= 1,
            _ if depth == 0 => return false,
            _ => {}
        }
    }
    false
}
