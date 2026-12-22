//! The contract of [`Splices`] against a reference model that looks at one
//! input byte at a time and does no offset arithmetic.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a broken fixture stops the test"
)]

use std::ops::Range;

use weavon_archive::xml::{Splice, SpliceError, Splices};

const INPUT: &[u8] = b"abcd";

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Output(Vec<u8>),
    OutOfBounds,
    Overlap,
}

fn overlaps(a: &Range<usize>, b: &Range<usize>) -> bool {
    let inside = |at: usize, range: &Range<usize>| range.clone().skip(1).any(|idx| idx == at);
    a.clone().any(|idx| b.contains(&idx))
        || (a.is_empty() && inside(a.start, b))
        || (b.is_empty() && inside(b.start, a))
}

fn model(edits: &[Splice]) -> Outcome {
    for (idx, edit) in edits.iter().enumerate() {
        if edit.range.start > edit.range.end || edit.range.end > INPUT.len() {
            return Outcome::OutOfBounds;
        }
        if edits[..idx]
            .iter()
            .any(|existing| overlaps(&existing.range, &edit.range))
        {
            return Outcome::Overlap;
        }
    }
    let mut out = Vec::new();
    for at in 0..=INPUT.len() {
        let starting = edits.iter().filter(|edit| edit.range.start == at);
        let (insertions, replacements): (Vec<_>, Vec<_>) =
            starting.partition(|edit| edit.range.is_empty());
        for edit in insertions.into_iter().chain(replacements) {
            out.extend_from_slice(&edit.bytes);
        }
        if !edits.iter().any(|edit| edit.range.contains(&at)) {
            out.extend(INPUT.get(at));
        }
    }
    Outcome::Output(out)
}

fn splices(edits: &[Splice]) -> Outcome {
    let mut splices = Splices::new(INPUT.len());
    for edit in edits {
        match splices.push(edit.clone()) {
            Ok(()) => {}
            Err(SpliceError::OutOfBounds { .. }) => return Outcome::OutOfBounds,
            Err(SpliceError::Overlap { .. }) => return Outcome::Overlap,
            Err(error) => panic!("{edits:?}: {error}"),
        }
    }
    Outcome::Output(splices.apply(INPUT).unwrap())
}

fn each_sequence(ranges: &[Range<usize>], len: usize, visit: &mut impl FnMut(&[Splice])) {
    fn extend(
        ranges: &[Range<usize>],
        len: usize,
        edits: &mut Vec<Splice>,
        visit: &mut impl FnMut(&[Splice]),
    ) {
        if edits.len() == len {
            return visit(edits);
        }
        for range in ranges {
            let place = edits.len().to_string();
            edits.push(Splice {
                range: range.clone(),
                bytes: place.into_bytes(),
            });
            extend(ranges, len, edits, visit);
            edits.pop();
        }
    }
    extend(ranges, len, &mut Vec::new(), visit);
}

fn ranges(points: &[usize]) -> Vec<Range<usize>> {
    points
        .iter()
        .flat_map(|&start| points.iter().map(move |&end| start..end))
        .collect()
}

fn valid_ranges() -> Vec<Range<usize>> {
    let mut valid = ranges(&[0, 1, 2, 3, 4]);
    valid.retain(|range| range.start <= range.end);
    valid
}

fn differences(run: impl Fn(&[Splice]) -> Outcome) -> usize {
    let mut count = 0;
    each_sequence(&valid_ranges(), 3, &mut |edits| {
        count += usize::from(run(edits) != model(edits));
    });
    count
}

#[test]
fn each_short_sequence_of_edits_gives_the_result_of_the_model() {
    for len in 0..=4 {
        each_sequence(&valid_ranges(), len, &mut |edits| {
            assert_eq!(splices(edits), model(edits), "{edits:?}");
        });
    }
}

#[test]
fn each_range_of_extreme_positions_gives_the_result_of_the_model() {
    let points = [0, 2, 4, 5, usize::MAX - 1, usize::MAX];
    for len in 1..=2 {
        each_sequence(&ranges(&points), len, &mut |edits| {
            assert_eq!(splices(edits), model(edits), "{edits:?}");
        });
    }
}

#[test]
fn the_model_finds_each_planted_fault() {
    assert_eq!(differences(splices), 0);

    let last_edit_first = |edits: &[Splice]| {
        let mut reversed = edits.to_vec();
        reversed.reverse();
        splices(&reversed)
    };
    let range_one_byte_short = |edits: &[Splice]| {
        let mut short = edits.to_vec();
        for edit in &mut short {
            edit.range.end = edit.range.end.max(edit.range.start + 1) - 1;
        }
        splices(&short)
    };
    let last_byte_lost = |edits: &[Splice]| match splices(edits) {
        Outcome::Output(mut out) => {
            out.pop();
            Outcome::Output(out)
        }
        rejected => rejected,
    };
    let overlap_ignored = |edits: &[Splice]| match splices(edits) {
        Outcome::Overlap => splices(&edits[..1]),
        other => other,
    };
    assert_ne!(differences(last_edit_first), 0);
    assert_ne!(differences(range_one_byte_short), 0);
    assert_ne!(differences(last_byte_lost), 0);
    assert_ne!(differences(overlap_ignored), 0);
}
