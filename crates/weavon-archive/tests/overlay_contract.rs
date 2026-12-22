//! What a caller of [`ArchiveOverlay`] can rely on. The copy opens with the
//! limits of the source, and each part that no edit names keeps its bytes.

#![allow(clippy::unwrap_used, reason = "a broken fixture stops the test")]

use weavon_archive::zip::{Archive, ArchiveError, ArchiveLimits, ArchiveOverlay, ArchiveWriter};

const LIMITS: ArchiveLimits = ArchiveLimits {
    max_input: 64 << 20,
    max_entries: 256,
    max_total: 2 << 20,
    max_entry: 512 << 10,
    max_ratio: Some(1_000),
};

const FUZZ_INPUT: &[u8] = include_bytes!("../fuzz/seeds/zip_overlay/end-record-in-part.bin");

fn package(parts: usize, nested: &[u8]) -> Vec<u8> {
    let mut writer = ArchiveWriter::new();
    for idx in 0..parts {
        writer.write_stored(&format!("{idx}.xml"), b"<a/>").unwrap();
    }
    if !nested.is_empty() {
        writer.write_stored("nested.zip", nested).unwrap();
    }
    writer.finish().unwrap()
}

#[test]
fn the_copy_of_a_package_with_an_end_record_signature_in_a_part_opens() {
    let (_mode, source) = FUZZ_INPUT.split_first().unwrap();
    let mut overlay = ArchiveOverlay::open(source, LIMITS).unwrap();
    overlay
        .add("word/document.xml", b"<document/>".to_vec())
        .unwrap();
    let output = overlay.write().unwrap();
    assert_eq!(output.kept_count, 1);

    let before = Archive::open(source, LIMITS).unwrap().raw_entry(0).unwrap();
    let mut written = Archive::open(&output.bytes, LIMITS).unwrap();
    let after = written.raw_entry(0).unwrap();
    assert_eq!(after.name(), b"_rels/.rels");
    assert_eq!(after.local_header(), before.local_header());
    assert_eq!(after.data(), before.data());
    assert_eq!(
        written.read("word/document.xml").unwrap().as_deref(),
        Some(&b"<document/>"[..])
    );
}

#[test]
fn the_entry_limit_applies_to_the_package_and_not_to_a_nested_archive() {
    let large = package(300, &[]);
    let source = package(1, &large);
    let mut archive = Archive::open(&source, LIMITS).unwrap();
    assert_eq!(archive.entry_names(), ["0.xml", "nested.zip"]);
    assert_eq!(archive.read("nested.zip").unwrap(), Some(large));

    let small = package(1, &[]);
    assert_eq!(
        Archive::open(&package(300, &small), LIMITS).err(),
        Some(ArchiveError::TooManyEntries {
            count: 301,
            limit: 256
        })
    );
}
