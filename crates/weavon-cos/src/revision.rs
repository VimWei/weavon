//! The bytes of a revision and of a value, for a caller that checks what a
//! signature covers (ISO 32000-1, 7.5.6 and 12.8.1).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

use crate::cursor::{Cursor, find_forward};
use crate::doc::CosDoc;
use crate::error::{CosError, Result, skip_damage};
use crate::limits::CosLimits;
use crate::object::ObjRef;
use crate::parser::{Parsed, entry_span, parse_indirect};
use crate::stream;
use crate::syntax::{ParsePolicy, Token};
use crate::xref::{self, Revision, XrefEntry, XrefKind};

/// A part of the file that a strict writer does not make, or that adds to
/// an earlier revision.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Anomaly {
    /// The bytes of the part.
    pub span: Range<u64>,
    /// What the part is.
    pub kind: AnomalyKind,
}

/// The kinds of [`Anomaly`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum AnomalyKind {
    /// An incremental update after an earlier revision.
    Update,
    /// A comment in an object or in a trailer.
    Comment,
    /// An entry whose key an earlier entry of the same dictionary has.
    DuplicateKey,
    /// An object or a trailer whose syntax breaks before its end, for
    /// example an array without its closing bracket or an object without
    /// `endobj`.
    Broken,
    /// Bytes other than white space after the end of the newest revision.
    TrailingBytes,
}

impl CosDoc<'_> {
    /// Returns the offset after the `%%EOF` of `revision`, or `None` when no
    /// `startxref` names its section. The older section of a linearized file
    /// has no such `startxref`. An end-of-line marker can follow the offset.
    ///
    /// When more than one `startxref` names the section, the first one ends
    /// the revision, so that later bytes never count as a part of it.
    ///
    /// # Errors
    ///
    /// The errors of the source.
    pub fn revision_end(&self, revision: &Revision) -> Result<Option<u64>> {
        let after = xref::section_end(self.source(), revision.xref, self.limits())?;
        let (Some(section), Some(after)) = (revision.xref.offset(), after) else {
            return Ok(None);
        };
        let mut found = None;
        self.each_end(after, |_, named, end| {
            found = (named == section).then_some(end);
            found.is_some()
        })?;
        Ok(found)
    }

    fn each_end(&self, from: u64, mut stop: impl FnMut(u64, u64, u64) -> bool) -> Result<()> {
        find_forward(self.source(), from, b"startxref", self.limits(), |at| {
            let mut cur = Cursor::new(self.source(), at + 9, self.limits());
            cur.skip_white()?;
            if !cur.peek()?.is_some_and(|byte| byte.is_ascii_digit()) {
                return Ok(false);
            }
            let Some(Some(Token::Int(section))) = skip_damage(cur.next_token())? else {
                return Ok(false);
            };
            cur.skip_white()?;
            for &byte in b"%%EOF" {
                if cur.peek()? != Some(byte) {
                    return Ok(false);
                }
                cur.advance();
            }
            Ok(u64::try_from(section).is_ok_and(|section| stop(at, section, cur.pos())))
        })?;
        Ok(())
    }

    /// Returns the entries that the cross-reference section of `revision`
    /// sets. A revision that the repair scan made has no entries.
    ///
    /// # Errors
    ///
    /// The errors of [`CosDoc::open`] for the section.
    pub fn revision_entries(&self, revision: &Revision) -> Result<BTreeMap<u32, XrefEntry>> {
        let entries = xref::entries_of(self.source(), revision, self.limits())?;
        Ok(entries.into_iter().rev().collect())
    }

    /// Returns the raw bytes of the value of `key` in the dictionary or
    /// stream dictionary `r`. For the `/Contents` of a signature, the span
    /// starts at `<` and ends after `>`, so it is the gap that
    /// `/ByteRange` leaves. A repeated key gives its last value, as
    /// [`Dict::get`](crate::Dict::get) does.
    ///
    /// The result is `None` when the object is not a dictionary, has no such
    /// key, is not in use, or is in an object stream.
    ///
    /// # Errors
    ///
    /// The errors of [`CosDoc::get_object`].
    pub fn value_span(&self, r: ObjRef, key: &[u8]) -> Result<Option<Range<u64>>> {
        let Some(XrefEntry::InUse { offset, generation }) = self.xref_entry(r.num) else {
            return Ok(None);
        };
        if generation != r.generation && self.limits().policy == ParsePolicy::Strict {
            return Ok(None);
        }
        let mut cur = Cursor::new(self.source(), offset, self.limits());
        entry_span(&mut cur, r, key)
    }

    /// Lists the anomalies of the file in the order of their offsets. The
    /// list covers the objects at a file offset and the trailers of each
    /// revision. It does not cover the objects in an object stream, or the
    /// bytes between two objects. Objects of a damaged file can overlap, so
    /// set [`CosLimits::deadline`] for an untrusted file.
    ///
    /// # Errors
    ///
    /// [`CosError::Limit`](crate::CosError::Limit) for more than [`CosLimits::max_entries`]
    /// anomalies, and the errors of the source.
    pub fn anomalies(&self) -> Result<Vec<Anomaly>> {
        let limits = CosLimits {
            policy: ParsePolicy::Repair,
            ..self.limits().clone()
        };
        let mut offsets: BTreeSet<u64> = self.index().values().filter_map(in_use).collect();
        let mut sections = HashMap::new();
        for revision in self.revisions() {
            let after = xref::section_end(self.source(), revision.xref, &limits)?;
            sections.extend(revision.xref.offset().zip(after));
            offsets.extend(revision.xref.stream_offset());
        }
        let mut ends = HashMap::new();
        self.each_end(0, |at, section, end| {
            if sections.get(&section).is_some_and(|&after| after <= at) {
                ends.entry(section).or_insert(end);
            }
            false
        })?;
        let mut found = self.updates(&ends);
        self.trailing_bytes(&ends, &mut found)?;
        for revision in self.revisions() {
            offsets.extend(self.revision_entries(revision)?.values().filter_map(in_use));
            let (XrefKind::Table { offset } | XrefKind::Hybrid { offset, .. }) = revision.xref
            else {
                continue;
            };
            let mut cur = Cursor::recording(self.source(), offset, &limits, found);
            let read = cur
                .next_token()
                .and_then(|_| xref::read_table(&mut cur, offset));
            found = finish(cur, offset, read)?;
        }
        for offset in offsets {
            limits.check()?;
            let mut cur = Cursor::recording(self.source(), offset, &limits, found);
            let read = parse_indirect(&mut cur).and_then(|(_, parsed)| match parsed {
                Parsed::Object(_) if cur.next_token()? == Some(Token::Keyword(b"endobj")) => Ok(()),
                Parsed::Object(_) => Err(CosError::malformed(offset, "an object has no endobj")),
                Parsed::Stream { dict, data_offset } => {
                    let len = dict.get_int(b"Length");
                    stream::extent(self.source(), data_offset, len, &limits).map(drop)
                }
            });
            found = finish(cur, offset, read)?;
        }
        found.sort_by_key(|anomaly| (anomaly.span.start, anomaly.span.end, anomaly.kind));
        Ok(found)
    }

    fn updates(&self, ends: &HashMap<u64, u64>) -> Vec<Anomaly> {
        let sections: Vec<u64> = self
            .revisions()
            .iter()
            .filter_map(|revision| revision.xref.offset())
            .collect();
        sections
            .windows(2)
            // The newest section of a linearized file is near its start, so
            // the older section after it is not an earlier revision.
            .filter(|pair| pair[0] > pair[1])
            .map(|pair| {
                let (newer, older) = (pair[0], pair[1]);
                let start = ends.get(&older).filter(|&&end| end <= newer);
                let end = ends.get(&newer).copied();
                Anomaly {
                    span: *start.unwrap_or(&older)..end.unwrap_or(self.source().len()),
                    kind: AnomalyKind::Update,
                }
            })
            .collect()
    }

    fn trailing_bytes(&self, ends: &HashMap<u64, u64>, found: &mut Vec<Anomaly>) -> Result<()> {
        let newest = self.revisions()[0].xref.offset();
        let end = match newest.and_then(|section| ends.get(&section)) {
            Some(&end) => end,
            None => match skip_damage(xref::read_footer(self.source(), self.limits()))? {
                Some(footer) if !footer.ends_with_eof => footer.end,
                _ => return Ok(()),
            },
        };
        let mut cur = Cursor::new(self.source(), end, self.limits());
        cur.skip_white()?;
        if cur.peek()?.is_some() {
            found.push(Anomaly {
                span: cur.pos()..self.source().len(),
                kind: AnomalyKind::TrailingBytes,
            });
        }
        Ok(())
    }
}

fn in_use(entry: &XrefEntry) -> Option<u64> {
    match *entry {
        XrefEntry::InUse { offset, .. } => Some(offset),
        _ => None,
    }
}

fn finish<T>(mut cur: Cursor<'_>, start: u64, read: Result<T>) -> Result<Vec<Anomaly>> {
    if skip_damage(read)?.is_none() {
        cur.note(AnomalyKind::Broken, start)?;
    }
    Ok(cur.into_notes())
}
