//! Proof harnesses for the Kani model checker. `cargo kani -p weavon-trust`
//! runs them. Each number is any value of its type, so the proofs hold for
//! each file and not only for small ones.

use super::{ByteRangeError, ContentsSpan, ValidByteRange, spec};

fn any_contents() -> ContentsSpan {
    let contents = ContentsSpan {
        start: kani::any(),
        end: kani::any(),
    };
    kani::assume(contents.start < contents.end);
    contents
}

fn assert_signs_all_but_contents(
    numbers: [i64; 4],
    file_len: u64,
    contents: ContentsSpan,
    range: ValidByteRange,
) {
    let end = range.signed_end();
    assert!(end <= file_len, "the signed bytes end in the file");
    assert!(
        contents.end < end,
        "signed bytes follow the /Contents value"
    );
    let at: u64 = kani::any();
    let in_contents = contents.start <= at && at < contents.end;
    assert_eq!(
        spec::signs(numbers, at),
        at < end && !in_contents,
        "the signature leaves out the /Contents value and nothing else"
    );
}

#[kani::proof]
fn an_accepted_range_signs_each_byte_other_than_contents() {
    let (numbers, file_len, contents) = (kani::any(), kani::any(), any_contents());
    if let Ok(range) = ValidByteRange::new(numbers, file_len, contents) {
        kani::cover!(true, "the check accepts a range");
        assert_signs_all_but_contents(numbers, file_len, contents, range);
    }
}

#[kani::proof]
fn the_check_accepts_exactly_the_valid_ranges() {
    let (numbers, file_len, contents) = (kani::any(), kani::any(), any_contents());
    let accepted = ValidByteRange::new(numbers, file_len, contents).is_ok();
    let span = contents.start..contents.end;
    assert_eq!(accepted, spec::is_valid(numbers, file_len, &span));
}

#[kani::proof]
fn the_numbers_survive_a_round_trip() {
    let (numbers, file_len, contents): ([i64; 4], u64, _) =
        (kani::any(), kani::any(), any_contents());
    if let Ok(range) = ValidByteRange::new(numbers, file_len, contents) {
        assert_eq!(range.numbers().map(|number| number as i64), numbers);
        let [head, tail] = range.ranges();
        assert_eq!(head.end - head.start + (tail.end - tail.start), {
            let [_, first_len, _, second_len] = range.numbers();
            first_len + second_len
        });
    }
}

#[kani::proof]
#[kani::should_panic]
fn planted_fault_no_gap_check() {
    let (numbers, file_len, contents): ([i64; 4], u64, _) =
        (kani::any(), kani::any(), any_contents());
    kani::assume(numbers[1] >= 0 && numbers[1] < numbers[2]);
    let gap = ContentsSpan {
        start: numbers[1] as u64,
        end: numbers[2] as u64,
    };
    if let Ok(range) = ValidByteRange::new(numbers, file_len, gap) {
        assert_signs_all_but_contents(numbers, file_len, contents, range);
    }
}

#[kani::proof]
#[kani::should_panic]
fn planted_fault_end_bound_off_by_one() {
    let (numbers, file_len, contents): ([i64; 4], u64, _) =
        (kani::any(), kani::any(), any_contents());
    kani::assume(file_len < u64::MAX);
    if let Ok(range) = ValidByteRange::new(numbers, file_len + 1, contents) {
        assert_signs_all_but_contents(numbers, file_len, contents, range);
    }
}

#[kani::proof]
#[kani::unwind(8)]
fn a_contents_span_is_one_hexadecimal_string() {
    let text: [u8; 6] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= text.len());
    let (start, text): (u64, &[u8]) = (kani::any(), &text[..len]);
    if let Some(span) = ContentsSpan::of_hex_string(start, text) {
        assert!(len >= 2 && len % 2 == 0);
        assert_eq!(span.end() - span.start(), len as u64);
        assert!(text[0] == b'<' && text[len - 1] == b'>');
        let at: usize = kani::any();
        kani::assume(at > 0 && at < len - 1);
        assert!(text[at].is_ascii_hexdigit());
    }
}

#[kani::proof]
fn a_negative_number_is_an_error() {
    let (numbers, file_len, contents): ([i64; 4], u64, _) =
        (kani::any(), kani::any(), any_contents());
    kani::assume(numbers.iter().any(|&number| number < 0));
    assert_eq!(
        ValidByteRange::new(numbers, file_len, contents),
        Err(ByteRangeError::Negative)
    );
}
