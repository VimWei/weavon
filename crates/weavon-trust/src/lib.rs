//! Signatures of PDF files.
#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::disallowed_methods))]

mod byte_range;

pub use byte_range::{ByteRangeError, ContentsSpan, ValidByteRange};
