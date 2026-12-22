//! The input files of the tests, and the outline of the output for each one.

#![allow(dead_code, reason = "each test program uses a part of the fixtures")]

/// One input file with its outline.
pub(crate) struct Fixture {
    pub(crate) name: &'static str,
    pub(crate) input: &'static str,
    pub(crate) outline: &'static str,
}

macro_rules! fixture {
    ($name:literal) => {
        Fixture {
            name: $name,
            input: include_str!($name),
            outline: include_str!(concat!($name, ".txt")),
        }
    };
}

pub(crate) const FIXTURES: [Fixture; 6] = [
    fixture!("version-1.2.xlf"),
    fixture!("version-2.0.xlf"),
    fixture!("messages.po"),
    fixture!("template.pot"),
    fixture!("memory.tmx"),
    fixture!("languages.tmx"),
];

/// An XLIFF 1.2 file with `count` units of ten words.
pub(crate) fn large_xliff(count: usize) -> String {
    let units: String = (0..count)
        .map(|index| {
            format!(
                "<trans-unit id=\"{index}\"><source>Open the file number {index}</source>\
                 <target state=\"translated\">Die Datei Nummer {index} öffnen</target></trans-unit>\n"
            )
        })
        .collect();
    format!(
        "<xliff version=\"1.2\"><file original=\"a\" source-language=\"en\" target-language=\"de\"><body>\n{units}</body></file></xliff>"
    )
}

/// A PO file with `count` messages of ten words.
pub(crate) fn large_po(count: usize) -> String {
    let messages: String = (0..count)
        .map(|index| {
            format!(
                "\n#: src/file.c:{index}\nmsgid \"Open the file number {index}\"\nmsgstr \"Die Datei Nummer {index} öffnen\"\n"
            )
        })
        .collect();
    format!("msgid \"\"\nmsgstr \"Language: de\\n\"\n{messages}")
}

/// A TMX file with `count` units of ten words.
pub(crate) fn large_tmx(count: usize) -> String {
    let units: String = (0..count)
        .map(|index| {
            format!(
                "<tu><tuv xml:lang=\"en\"><seg>Open the file number {index}</seg></tuv>\
                 <tuv xml:lang=\"de\"><seg>Die Datei Nummer {index} öffnen</seg></tuv></tu>\n"
            )
        })
        .collect();
    format!("<tmx version=\"1.4\"><header srclang=\"en\"/><body>\n{units}</body></tmx>")
}

/// An XLIFF 1.2 file with a segment of `depth` elements in each other.
pub(crate) fn deep_segment(depth: usize) -> String {
    format!(
        "<xliff version=\"1.2\"><file><body><trans-unit id=\"1\"><source>{}x{}</source></trans-unit></body></file></xliff>",
        "<g id=\"1\" ctype=\"bold\">".repeat(depth),
        "</g>".repeat(depth)
    )
}

/// An XLIFF 1.2 file with `depth` groups in each other.
pub(crate) fn deep_groups(depth: usize) -> String {
    format!(
        "<xliff version=\"1.2\"><file><body>{}<trans-unit id=\"1\"><source>x</source></trans-unit>{}</body></file></xliff>",
        "<group resname=\"g\">".repeat(depth),
        "</group>".repeat(depth)
    )
}
