use std::ops::Range;

/// What `/ByteRange` promises about one byte of the file, written with no
/// use of [`super::ValidByteRange`].
pub(super) fn signs(numbers: [i64; 4], at: u64) -> bool {
    let at = i128::from(at);
    let holds = |offset: i64, len: i64| {
        let start = i128::from(offset);
        start <= at && at < start + i128::from(len)
    };
    holds(numbers[0], numbers[1]) || holds(numbers[2], numbers[3])
}

/// The definition of a valid `/ByteRange`. The ranges are not empty, they
/// are in order, they stay in the file, and `contents` is the only part
/// that they leave out.
pub(super) fn is_valid(numbers: [i64; 4], file_len: u64, contents: &Range<u64>) -> bool {
    let [first, first_len, second, second_len] = numbers.map(i128::from);
    first == 0
        && first_len > 0
        && second_len > 0
        && first + first_len == i128::from(contents.start)
        && second == i128::from(contents.end)
        && second + second_len <= i128::from(file_len)
}
