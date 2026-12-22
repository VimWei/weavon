//! What a caller of [`ArchiveOverlay`] can rely on. The copy opens with the
//! limits of the source, and each part that no edit names keeps its bytes.

#![allow(clippy::unwrap_used, reason = "a broken fixture stops the test")]

use std::io::Write as _;

use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};
use weavon_archive::zip::{
    Archive, ArchiveError, ArchiveLimits, ArchiveOverlay, ArchiveWriter, OverlayOutput,
};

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

const CASES: u64 = 2_000;
const PLANTED_CASES: u64 = 20;
const MIMETYPE: &str = "mimetype";
const NAMES: [&str; 6] = [
    MIMETYPE,
    "[Content_Types].xml",
    "_rels/.rels",
    "word/document.xml",
    "word/media/image1.png",
    "docProps/app.xml",
];
const LOCAL_HEADER_LEN: usize = 30;
const CENTRAL_OFFSET: std::ops::Range<usize> = 42..46;
const END_LEN: usize = 22;
const ZIP64_END_LEN: usize = 56 + 20 + END_LEN;

struct Rng(u64);

impl Rng {
    fn below(&mut self, bound: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((mixed ^ (mixed >> 31)) % bound as u64) as usize
    }

    fn one_in(&mut self, bound: usize) -> bool {
        self.below(bound) == 0
    }

    fn bytes(&mut self, max: usize) -> Vec<u8> {
        (0..self.below(max + 1))
            .map(|_| self.below(256) as u8)
            .collect()
    }
}

fn u16s(out: &mut Vec<u8>, values: &[u16]) {
    values
        .iter()
        .for_each(|value| out.extend_from_slice(&value.to_le_bytes()));
}

fn u32s(out: &mut Vec<u8>, values: &[u32]) {
    values
        .iter()
        .for_each(|value| out.extend_from_slice(&value.to_le_bytes()));
}

fn end_record(count: u16, directory: Option<(u32, u32)>) -> Vec<u8> {
    let (size, offset) = directory.unwrap_or_default();
    let mut out = b"PK\x05\x06".to_vec();
    u16s(&mut out, &[0, 0, count, count]);
    u32s(&mut out, &[size, offset]);
    u16s(&mut out, &[0]);
    out
}

fn zip64_end_record(count: u32) -> Vec<u8> {
    let mut out = b"PK\x06\x06".to_vec();
    u32s(&mut out, &[44, 0]);
    u16s(&mut out, &[45, 45]);
    u32s(&mut out, &[0, 0, count, 0, count, 0, 0, 0, 0, 0]);
    out
}

fn zip64_locator(record: usize) -> Vec<u8> {
    let mut out = b"PK\x06\x07".to_vec();
    u32s(&mut out, &[0, record as u32, 0, 1]);
    out
}

struct Part {
    name: &'static str,
    stored: bool,
    local: Vec<u8>,
    central_without_offset: Vec<u8>,
}

fn part(rng: &mut Rng, name: &'static str, precedes_end_record: bool, nested: &[u8]) -> Part {
    let mut stored = rng.one_in(2);
    let extra: &[u8] = if rng.one_in(3) {
        b"\x99\x99\x02\x00ab"
    } else {
        b""
    };
    let mut content = rng.bytes(40);
    let mut comment = Vec::new();
    match rng.below(5) {
        0 => content.extend(end_record(60_000, None)),
        1 => content.extend(&end_record(60_000, None)[..END_LEN - 2]),
        2 => content.extend(nested),
        3 if !precedes_end_record => {
            content.splice(0..0, zip64_end_record(60_000));
            comment = zip64_locator(LOCAL_HEADER_LEN + name.len() + extra.len());
            stored = true;
        }
        _ => {}
    }
    let data = if stored {
        content.clone()
    } else {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&content).unwrap();
        encoder.finish().unwrap()
    };
    let mut crc = Crc::new();
    crc.update(&content);
    let sizes = [crc.sum(), data.len() as u32, content.len() as u32];
    let descriptor = rng.one_in(3);
    let method = if stored { 0 } else { 8 };
    let common = [20, u16::from(descriptor) << 3, method, 0x6000, 0x5821];
    let names = [name.len() as u16, extra.len() as u16];

    let mut local = b"PK\x03\x04".to_vec();
    u16s(&mut local, &common);
    u32s(&mut local, if descriptor { &[0; 3] } else { &sizes });
    u16s(&mut local, &names);
    local.extend([name.as_bytes(), extra, &data].concat());
    if descriptor {
        if rng.one_in(2) {
            local.extend(b"PK\x07\x08");
        }
        u32s(&mut local, &sizes);
    }
    let mut central = b"PK\x01\x02\x14\x03".to_vec();
    u16s(&mut central, &common);
    u32s(&mut central, &sizes);
    u16s(&mut central, &names);
    u16s(&mut central, &[comment.len() as u16, 0, 0, 0, 0, 0, 0]);
    central.extend([name.as_bytes(), extra, &comment].concat());
    Part {
        name,
        stored,
        local,
        central_without_offset: central,
    }
}

fn parts(rng: &mut Rng, nested: &[u8]) -> Vec<Part> {
    let mut names = NAMES.to_vec();
    let count = rng.below(names.len() + 1);
    (0..count)
        .map(|idx| {
            let name = names.remove(rng.below(names.len()));
            part(rng, name, idx + 1 == count, nested)
        })
        .collect()
}

fn source(rng: &mut Rng, parts: &[Part]) -> Vec<u8> {
    let prefix = if parts.is_empty() || rng.one_in(2) {
        0
    } else {
        9
    };
    let mut out = vec![b'#'; prefix];
    let mut directory = Vec::new();
    for part in parts {
        let mut central = part.central_without_offset.clone();
        let offset = (out.len() - prefix) as u32;
        central[CENTRAL_OFFSET].copy_from_slice(&offset.to_le_bytes());
        directory.extend(central);
        out.extend(&part.local);
        out.resize(out.len() + rng.below(3), b'#');
    }
    let place = (directory.len() as u32, (out.len() - prefix) as u32);
    out.extend(directory);
    out.extend(end_record(parts.len() as u16, Some(place)));
    out
}

#[derive(Debug, Clone)]
enum Edit {
    Replace(&'static str, Vec<u8>),
    Add(&'static str, Vec<u8>),
    Remove(&'static str),
}

fn edits(rng: &mut Rng) -> Vec<Edit> {
    (0..rng.below(7))
        .map(|_| {
            let name = NAMES[rng.below(NAMES.len())];
            match rng.below(3) {
                0 => Edit::Replace(name, rng.bytes(60)),
                1 => Edit::Add(name, rng.bytes(60)),
                _ => Edit::Remove(name),
            }
        })
        .collect()
}

#[derive(Clone)]
enum State {
    Kept,
    New(Vec<u8>),
    Removed,
}

struct Model<'a> {
    source: Vec<(&'a Part, State)>,
    added: Vec<(&'static str, Vec<u8>)>,
}

impl<'a> Model<'a> {
    fn new(parts: &'a [Part]) -> Self {
        Self {
            source: parts.iter().map(|part| (part, State::Kept)).collect(),
            added: Vec::new(),
        }
    }

    fn try_apply(&mut self, edit: &Edit) -> bool {
        let (Edit::Replace(name, _) | Edit::Add(name, _) | Edit::Remove(name)) = edit;
        let source = self.source.iter().position(|(part, _)| part.name == *name);
        let present = source.filter(|&idx| !matches!(self.source[idx].1, State::Removed));
        let added = self.added.iter().position(|(added, _)| added == name);
        match (edit, present, added) {
            (Edit::Replace(_, bytes), Some(idx), _) => {
                self.source[idx].1 = State::New(bytes.clone())
            }
            (Edit::Replace(_, bytes), None, Some(idx)) => self.added[idx].1 = bytes.clone(),
            (Edit::Remove(_), Some(idx), _) => self.source[idx].1 = State::Removed,
            (Edit::Remove(_), None, Some(idx)) => drop(self.added.remove(idx)),
            (Edit::Add(_, bytes), None, None) => match source {
                Some(idx) if *name != MIMETYPE || (idx == 0 && self.source[0].0.stored) => {
                    self.source[idx].1 = State::New(bytes.clone());
                }
                _ => self.added.push((name, bytes.clone())),
            },
            _ => return false,
        }
        true
    }

    fn check(&self, output: &OverlayOutput, limits: ArchiveLimits) -> Result<(), String> {
        let (first, last): (Vec<_>, Vec<_>) =
            self.added.iter().partition(|(name, _)| *name == MIMETYPE);
        let named = |wanted: fn(&State) -> bool| -> Vec<&str> {
            let parts = self.source.iter().filter(|(_, state)| wanted(state));
            parts.map(|(part, _)| part.name).collect()
        };
        let added: Vec<&str> = first.iter().chain(&last).map(|(name, _)| *name).collect();
        if output.changed_parts != named(|state| matches!(state, State::New(_)))
            || output.removed_parts != named(|state| matches!(state, State::Removed))
            || output.added_parts != added
            || output.kept_count != named(|state| matches!(state, State::Kept)).len()
        {
            return Err("the lists of the parts differ".into());
        }

        let new = |(name, bytes): &&(&'static str, Vec<u8>)| {
            (*name, *name == MIMETYPE, None, State::New(bytes.clone()))
        };
        let expected: Vec<_> = first
            .iter()
            .map(new)
            .chain(
                self.source
                    .iter()
                    .filter(|(_, state)| !matches!(state, State::Removed))
                    .map(|(part, state)| (part.name, part.stored, Some(*part), state.clone())),
            )
            .chain(last.iter().map(new))
            .collect();

        let fail = |error: ArchiveError| error.to_string();
        let mut archive = Archive::open(&output.bytes, limits).map_err(fail)?;
        if archive.entry_names() != expected.iter().map(|entry| entry.0).collect::<Vec<_>>() {
            return Err(format!("the parts are {:?}", archive.entry_names()));
        }
        let (mut at, mut directory_len) = (0, 0);
        for (idx, (name, stored, part, state)) in expected.into_iter().enumerate() {
            let entry = archive.raw_entry(idx).map_err(fail)?;
            if entry.local_header_offset() != at as u64 {
                return Err(format!("{name} does not start at {at}"));
            }
            if (entry.method() == 0) != stored {
                return Err(format!("{name} has the method {}", entry.method()));
            }
            directory_len += entry.central_header().len();
            match (state, part) {
                (State::Kept, Some(part)) => {
                    let mut central = entry.central_header().to_vec();
                    central[CENTRAL_OFFSET].fill(0);
                    if !output.bytes[at..].starts_with(&part.local)
                        || central != part.central_without_offset
                    {
                        return Err(format!("{name} does not keep its bytes"));
                    }
                    at += part.local.len();
                }
                (State::New(bytes), _) => {
                    if archive.read_index(idx).map_err(fail)? != bytes {
                        return Err(format!("{name} does not have its new bytes"));
                    }
                    at += entry.local_header().len() + entry.data().len();
                }
                _ => return Err(format!("{name} is not a part")),
            }
        }
        match output.bytes.len() - at - directory_len {
            END_LEN | ZIP64_END_LEN => Ok(()),
            len => Err(format!("{len} bytes follow the central directory")),
        }
    }
}

struct Case {
    parts: Vec<Part>,
    source: Vec<u8>,
    edits: Vec<Edit>,
}

impl Case {
    fn new(seed: u64, nested: &[u8]) -> Self {
        let mut rng = Rng(seed);
        let parts = parts(&mut rng, nested);
        let source = source(&mut rng, &parts);
        let edits = edits(&mut rng);
        Self {
            parts,
            source,
            edits,
        }
    }

    fn write(&self, limits: ArchiveLimits) -> (Model<'_>, Result<OverlayOutput, ArchiveError>) {
        let mut model = Model::new(&self.parts);
        let mut overlay = ArchiveOverlay::open(&self.source, limits).unwrap();
        for edit in &self.edits {
            let result = match edit.clone() {
                Edit::Replace(name, bytes) => overlay.replace(name, bytes),
                Edit::Add(name, bytes) => overlay.add(name, bytes),
                Edit::Remove(name) => overlay.remove(name),
            };
            assert_eq!(
                result.is_ok(),
                model.try_apply(edit),
                "{edit:?}: {result:?}"
            );
        }
        (model, overlay.write())
    }
}

#[test]
fn random_edits_give_the_package_of_the_model() {
    let nested = package(257, &[]);
    let (mut fits, mut too_many) = (0, 0);
    for seed in 0..CASES {
        let case = Case::new(seed, &nested);
        let (model, output) = case.write(LIMITS);
        let output = output.unwrap();
        if let Err(fault) = model.check(&output, LIMITS) {
            panic!("seed {seed}, {:?}: {fault}", case.edits);
        }

        let tight = ArchiveLimits {
            max_entries: case.parts.len(),
            ..LIMITS
        };
        match case.write(tight) {
            (model, Ok(output)) => {
                assert_eq!(model.check(&output, tight), Ok(()), "seed {seed}");
                fits += 1;
            }
            (_, Err(ArchiveError::TooManyEntries { count, limit })) => {
                let written = Archive::open(&output.bytes, LIMITS).unwrap().len();
                assert_eq!((count, limit), (written, tight.max_entries));
                assert!(count > limit, "seed {seed}");
                too_many += 1;
            }
            (_, Err(error)) => panic!("seed {seed}: {error}"),
        }
    }
    assert!(fits > 0 && too_many > 0);
}

#[test]
fn the_model_finds_each_planted_fault() {
    let nested = package(257, &[]);
    let (mut kept_bytes, mut edited) = (0, 0);
    for seed in 0..PLANTED_CASES {
        let case = Case::new(seed, &nested);
        let (model, output) = case.write(LIMITS);
        let output = output.unwrap();
        assert_eq!(model.check(&output, LIMITS), Ok(()));
        let finds = |fault: &str, plant: &dyn Fn(&mut OverlayOutput)| {
            let mut faulty = output.clone();
            plant(&mut faulty);
            assert!(
                model.check(&faulty, LIMITS).is_err(),
                "seed {seed}: the model does not find {fault}"
            );
        };
        finds("a wrong count of kept parts", &|output| {
            output.kept_count += 1;
        });
        finds("a byte in front of the package", &|output| {
            output.bytes.insert(0, b'#');
        });
        finds("a byte after the package", &|output| {
            output.bytes.push(b'#');
        });
        finds("a lost end record", &|output| {
            output.bytes.truncate(output.bytes.len() - END_LEN);
        });

        if model.source.len() != output.kept_count || !output.added_parts.is_empty() {
            let copy = ArchiveOverlay::open(&case.source, LIMITS).unwrap();
            let copy = copy.write().unwrap().bytes;
            finds("a copy with no edit", &|output| {
                output.bytes.clone_from(&copy)
            });
            edited += 1;
        }

        let written = Archive::open(&output.bytes, LIMITS).unwrap();
        for entry in written.raw_entries() {
            let entry = entry.unwrap();
            let name = std::str::from_utf8(entry.name()).unwrap();
            let is_kept =
                |(part, state): &(&Part, State)| part.name == name && matches!(state, State::Kept);
            let Some((part, _)) = model.source.iter().find(|part| is_kept(part)) else {
                continue;
            };
            let start = entry.local_header_offset() as usize;
            for at in start..start + part.local.len().min(100) {
                finds("a changed byte of a kept part", &|output| {
                    output.bytes[at] ^= 1;
                });
                kept_bytes += 1;
            }
        }
    }
    assert!(kept_bytes > 1_000 && edited > 10);
}
