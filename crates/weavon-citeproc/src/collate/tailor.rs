//! The sort orders of single languages: changes to the root table.
//!
//! `tools/collation_rules.txt` holds the rules, and
//! `tools/collation_tailorings.py` compiles them to `tailorings.tsv`.

use std::sync::OnceLock;

use super::packed::Tailorings;
use super::{Element, Node, Table, child_key, root_table};
use weavon_ast::slicing::SliceExt as _;

/// The number of the tailoring in the packed data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tailoring(usize);

const COUNT: usize = include!(concat!(env!("OUT_DIR"), "/tailoring-count.rs"));

fn data() -> Option<Tailorings<'static>> {
    static DATA: OnceLock<Vec<u8>> = OnceLock::new();
    Tailorings::read(DATA.get_or_init(|| {
        let packed = include_bytes!(concat!(env!("OUT_DIR"), "/tailorings.lzma"));
        weavon_data::lzma_decompress_prefix(packed, usize::MAX).unwrap_or_default()
    }))
}

impl Tailoring {
    /// The tailoring of a language, for example `es`. `collation` is the
    /// keyword `co` of the tag: `trad` in `es-u-co-trad`. An unknown value of
    /// the keyword gives the tailoring of the language alone.
    pub(super) fn find(
        language: &str,
        region: Option<&str>,
        collation: Option<&str>,
    ) -> Option<Self> {
        let tags = data()?.tags;
        let find = |wanted: &str| {
            tags.lines()
                .position(|line| line.split(' ').any(|tag| tag == wanted))
                .map(Self)
        };
        collation
            .and_then(|value| {
                region
                    .and_then(|region| find(&format!("{language}-{region}-u-co-{value}")))
                    .or_else(|| find(&format!("{language}-u-co-{value}")))
            })
            .or_else(|| find(language))
    }

    pub(super) fn table(self) -> &'static Table {
        static TABLES: [OnceLock<Table>; COUNT] = [const { OnceLock::new() }; COUNT];
        let Some(cached) = TABLES.get(self.0) else {
            return root_table();
        };
        cached.get_or_init(|| {
            let mut table = root_table().clone();
            if let Some(data) = data() {
                #[cfg(feature = "cjk-collations")]
                if let Some(order) = data.tags.lines().nth(self.0).and_then(han::order) {
                    table.push_han_order(&order);
                }
                let _ = data.apply(self.0, &mut table);
            }
            table
        })
    }
}

impl Table {
    /// Sets the weights of a lower case sequence and of its upper case forms.
    pub(super) fn tailor(&mut self, sequence: &[u32], elements: &[Element]) {
        self.set(sequence, elements.iter().copied());
        let upper = |cps: &[u32]| -> Vec<u32> {
            cps.iter()
                .filter_map(|&cp| char::from_u32(cp))
                .flat_map(char::to_uppercase)
                .map(u32::from)
                .collect()
        };
        let all = upper(sequence);
        let mut first = upper(sequence.get(..1).unwrap_or_default());
        first.extend(sequence.get(1..).unwrap_or_default());
        for cased in [all, first] {
            if cased != sequence {
                let elements = elements.iter().map(|e| Element {
                    l3: if e.l3 == 2 { 8 } else { e.l3 },
                    ..*e
                });
                self.set(&cased, elements);
            }
        }
    }

    fn set(&mut self, sequence: &[u32], elements: impl Iterator<Item = Element>) {
        let start = self.elements.len();
        self.elements.extend(elements);
        let count = self.elements.len() - start;
        let mut node = 0;
        for &cp in sequence {
            let key = child_key(node, cp);
            node = match self.children.binary_search_by_key(&key, |&(k, _)| k) {
                Ok(index) => self.children.at(index).1,
                Err(index) => {
                    let child = self.nodes.len() as u32;
                    self.nodes.push(Node::default());
                    self.children.insert(index, (key, child));
                    child
                }
            };
        }
        if let Some(node) = self.nodes.get_mut(node as usize) {
            node.value = Some((start as u32, count as u32));
        }
    }
}

#[cfg(feature = "cjk-collations")]
mod han {
    use weavon_ast::SortCold as _;

    use super::super::{Element, Node, Table, child_key};

    /// The first primary weight of the listed characters.
    const FIRST: u16 = 0xFB20;
    const _: () = assert!((FIRST as u32) + 1 < super::super::implicit::FIRST_IDEOGRAPH);

    /// The characters of the order that a line of tags names.
    pub(super) fn order(tags: &str) -> Option<String> {
        let packed: &[u8] = match tags.strip_prefix("zh-u-co-")? {
            "big5han" => include_bytes!(concat!(env!("OUT_DIR"), "/big5han.lzma")),
            "gb2312" => include_bytes!(concat!(env!("OUT_DIR"), "/gb2312.lzma")),
            "pinyin" => include_bytes!(concat!(env!("OUT_DIR"), "/pinyin.lzma")),
            "stroke" => include_bytes!(concat!(env!("OUT_DIR"), "/stroke.lzma")),
            "zhuyin" => include_bytes!(concat!(env!("OUT_DIR"), "/zhuyin.lzma")),
            _ => return None,
        };
        String::from_utf8(weavon_data::lzma_decompress_prefix(packed, usize::MAX)?).ok()
    }

    impl Table {
        /// Sorts the characters in their given order, before all other ideographs.
        pub(super) fn push_han_order(&mut self, characters: &str) {
            let mut added = Vec::new();
            for (rank, c) in (0u16..).zip(characters.chars()) {
                let value = Some((self.elements.len() as u32, 2));
                self.elements.extend([
                    Element::from_weights(FIRST + (rank >> 15), 0x20, 2),
                    Element::from_weights(rank | 0x8000, 0, 0),
                ]);
                if let Some(node) = self.get_child(0, u32::from(c)) {
                    if let Some(node) = self.nodes.get_mut(node as usize) {
                        node.value = value;
                    }
                } else {
                    let child = self.nodes.len() as u32;
                    self.nodes.push(Node { value });
                    added.push((child_key(0, u32::from(c)), child));
                }
            }
            self.children.extend(added);
            self.children.sort_cold_by_key(|&(key, _)| key);
        }
    }
}
