//! Compares the table readers with `ttf-parser`, an independent parser, on
//! the fonts of the system and on the test fonts of the repository.
//!
//! The variable `WEAVON_TEST_FONTS` can name one more folder with fonts.
#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a failed step stops the test with a panic"
)]

use std::path::{Path, PathBuf};

use weavon_font::{
    EmbeddingPermission, Face, FontLimits, GlyphId, MathCorner, MathStretch, MathTable,
    VariationSetting,
};

/// The folders that hold the fonts of macOS, Linux and Windows, and the test
/// fonts of the repository.
const FONT_FOLDERS: [&str; 6] = [
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../conformance/fixtures/fonts"
    ),
    "/System/Library/Fonts",
    "/Library/Fonts",
    "/usr/share/fonts",
    "/usr/local/share/fonts",
    "C:\\Windows\\Fonts",
];

fn font_files(folder: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            font_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "ttf" | "otf" | "ttc" | "otc"
            )
        }) {
            out.push(path);
        }
    }
}

/// Calls `check` for each face that both parsers accept. Returns the number
/// of faces for which `check` returned true.
fn for_each_face(check: impl Fn(&str, &Face<'_>, &ttf_parser::Face<'_>) -> bool) -> usize {
    let mut files = Vec::new();
    for folder in FONT_FOLDERS {
        font_files(Path::new(folder), &mut files);
    }
    if let Some(folder) = std::env::var_os("WEAVON_TEST_FONTS") {
        font_files(Path::new(&folder), &mut files);
    }
    files.sort();
    let mut checked = 0;
    for path in files {
        let Ok(data) = std::fs::read(&path) else {
            continue;
        };
        for index in 0..ttf_parser::fonts_in_collection(&data).unwrap_or(1) {
            let (Ok(ours), Ok(theirs)) = (
                Face::parse_index(&data, index as usize, &FontLimits::default()),
                ttf_parser::Face::parse(&data, index),
            ) else {
                continue;
            };
            let name = format!("{} face {index}", path.display());
            checked += usize::from(check(&name, &ours, &theirs));
        }
    }
    checked
}

#[test]
fn embedding_rights_match_the_other_parser() {
    let checked = for_each_face(|name, ours, theirs| {
        let rights = ours.embedding_rights();
        let permission = match theirs.permissions() {
            Some(ttf_parser::Permissions::Installable) => EmbeddingPermission::Installable,
            Some(ttf_parser::Permissions::Restricted) => EmbeddingPermission::Restricted,
            Some(ttf_parser::Permissions::PreviewAndPrint) => EmbeddingPermission::PreviewAndPrint,
            Some(ttf_parser::Permissions::Editable) => EmbeddingPermission::Editable,
            // `ttf-parser` gives no permission when more than one bit is set.
            None => return false,
        };
        assert_eq!(rights.permission, permission, "{name}");
        true
    });
    println!("{checked} faces with one embedding permission");
    assert!(checked >= 4, "only {checked} faces");
}

/// Compares all constants, in the order of the table.
fn check_math_constants(name: &str, ours: &MathTable<'_>, theirs: &ttf_parser::math::Table<'_>) {
    let (Some(o), Some(t)) = (ours.constants(), theirs.constants) else {
        assert!(ours.constants().is_none() && theirs.constants.is_none());
        return;
    };
    macro_rules! same {
        (plain: $($plain:ident)*; value: $($value:ident)*;) => {
            $(assert_eq!(o.$plain, t.$plain(), "{name} {}", stringify!($plain));)*
            $(assert_eq!(o.$value, t.$value().value, "{name} {}", stringify!($value));)*
        };
    }
    same! {
        plain:
            script_percent_scale_down
            script_script_percent_scale_down
            delimited_sub_formula_min_height
            display_operator_min_height
            radical_degree_bottom_raise_percent;
        value:
            math_leading
            axis_height
            accent_base_height
            flattened_accent_base_height
            subscript_shift_down
            subscript_top_max
            subscript_baseline_drop_min
            superscript_shift_up
            superscript_shift_up_cramped
            superscript_bottom_min
            superscript_baseline_drop_max
            sub_superscript_gap_min
            superscript_bottom_max_with_subscript
            space_after_script
            upper_limit_gap_min
            upper_limit_baseline_rise_min
            lower_limit_gap_min
            lower_limit_baseline_drop_min
            stack_top_shift_up
            stack_top_display_style_shift_up
            stack_bottom_shift_down
            stack_bottom_display_style_shift_down
            stack_gap_min
            stack_display_style_gap_min
            stretch_stack_top_shift_up
            stretch_stack_bottom_shift_down
            stretch_stack_gap_above_min
            stretch_stack_gap_below_min
            fraction_numerator_shift_up
            fraction_numerator_display_style_shift_up
            fraction_denominator_shift_down
            fraction_denominator_display_style_shift_down
            fraction_numerator_gap_min
            fraction_num_display_style_gap_min
            fraction_rule_thickness
            fraction_denominator_gap_min
            fraction_denom_display_style_gap_min
            skewed_fraction_horizontal_gap
            skewed_fraction_vertical_gap
            overbar_vertical_gap
            overbar_rule_thickness
            overbar_extra_ascender
            underbar_vertical_gap
            underbar_rule_thickness
            underbar_extra_descender
            radical_vertical_gap
            radical_display_style_vertical_gap
            radical_rule_thickness
            radical_extra_ascender
            radical_kern_before_degree
            radical_kern_after_degree;
    }
}

fn check_math_glyph(
    name: &str,
    g: u16,
    ours: &MathTable<'_>,
    theirs: &ttf_parser::math::Table<'_>,
) {
    let glyph = GlyphId(g);
    let other = ttf_parser::GlyphId(g);
    let info = theirs.glyph_info;
    assert_eq!(
        ours.italics_correction(glyph),
        info.and_then(|i| i.italic_corrections?.get(other))
            .map(|v| v.value),
        "{name} glyph {g} italics correction"
    );
    assert_eq!(
        ours.top_accent_attachment(glyph),
        info.and_then(|i| i.top_accent_attachments?.get(other))
            .map(|v| v.value),
        "{name} glyph {g} top accent"
    );
    assert_eq!(
        ours.is_extended_shape(glyph),
        info.and_then(|i| i.extended_shapes)
            .is_some_and(|c| c.get(other).is_some()),
        "{name} glyph {g} extended shape"
    );
    let kerns = || info?.kern_infos?.get(other);
    for (corner, kern) in [
        (MathCorner::TopRight, kerns().and_then(|k| k.top_right)),
        (MathCorner::TopLeft, kerns().and_then(|k| k.top_left)),
        (
            MathCorner::BottomRight,
            kerns().and_then(|k| k.bottom_right),
        ),
        (MathCorner::BottomLeft, kerns().and_then(|k| k.bottom_left)),
    ] {
        let mine = ours.kern(glyph, corner);
        assert_eq!(
            mine.is_some(),
            kern.is_some(),
            "{name} glyph {g} {corner:?}"
        );
        let (Some(mine), Some(kern)) = (mine, kern) else {
            continue;
        };
        for i in 0..kern.count() {
            let height = i32::from(kern.height(i).expect("height").value);
            let below = kern.kern(i).expect("kern").value;
            let above = kern.kern(i + 1).expect("kern").value;
            assert_eq!(
                mine.value_at(height - 1),
                below,
                "{name} glyph {g} {corner:?}"
            );
            assert_eq!(mine.value_at(height), above, "{name} glyph {g} {corner:?}");
        }
    }
    for (stretch, constructions) in [
        (
            MathStretch::Vertical,
            theirs.variants.map(|v| v.vertical_constructions),
        ),
        (
            MathStretch::Horizontal,
            theirs.variants.map(|v| v.horizontal_constructions),
        ),
    ] {
        let mine = ours.construction(glyph, stretch);
        let other = constructions.and_then(|c| c.get(other));
        let mine = mine.map(|c| {
            let variants: Vec<_> = c.variants().map(|v| (v.glyph.0, v.advance)).collect();
            let assembly = c.assembly().map(|a| {
                let parts: Vec<_> = a
                    .parts()
                    .map(|p| {
                        (
                            p.glyph.0,
                            p.start_connector,
                            p.end_connector,
                            p.full_advance,
                            p.is_extender,
                        )
                    })
                    .collect();
                (a.italics_correction(), parts)
            });
            (variants, assembly)
        });
        let other = other.map(|c| {
            let variants: Vec<_> = c
                .variants
                .into_iter()
                .map(|v| (v.variant_glyph.0, v.advance_measurement))
                .collect();
            let assembly = c.assembly.map(|a| {
                let parts: Vec<_> = a
                    .parts
                    .into_iter()
                    .map(|p| {
                        (
                            p.glyph_id.0,
                            p.start_connector_length,
                            p.end_connector_length,
                            p.full_advance,
                            p.part_flags.extender(),
                        )
                    })
                    .collect();
                (a.italics_correction.value, parts)
            });
            (variants, assembly)
        });
        assert_eq!(mine, other, "{name} glyph {g} {stretch:?}");
    }
}

#[test]
fn math_table_matches_the_other_parser() {
    let checked = for_each_face(|name, ours, theirs| {
        let math = ours.math().expect("MATH");
        assert_eq!(math.is_some(), theirs.tables().math.is_some(), "{name}");
        let (Some(math), Some(other)) = (math, theirs.tables().math) else {
            return false;
        };
        check_math_constants(name, &math, &other);
        assert_eq!(
            math.min_connector_overlap(),
            other.variants.map_or(0, |v| v.min_connector_overlap),
            "{name}"
        );
        for g in 0..ours.num_glyphs() {
            check_math_glyph(name, g, &math, &other);
        }
        true
    });
    if cfg!(target_os = "macos") {
        assert!(checked >= 1, "macOS has STIX Two Math");
    }
    println!("{checked} faces with a MATH table");
}

#[test]
fn variations_match_the_other_parser() {
    let checked = for_each_face(|name, ours, theirs| {
        let variations = ours.variations().expect("variations");
        assert_eq!(variations.is_some(), theirs.is_variable(), "{name}");
        let Some(variations) = variations else {
            return false;
        };
        // `ttf-parser` 0.25.1 does not read the hidden flag from bit 0, so the
        // comparison leaves the flag out.
        let mine: Vec<_> = variations
            .axes()
            .map(|a| {
                let range = [a.min, a.default, a.max].map(|v| v as f32);
                (a.tag, range, a.name_id)
            })
            .collect();
        let other: Vec<_> = theirs
            .variation_axes()
            .into_iter()
            .map(|a| {
                let range = [a.min_value, a.def_value, a.max_value];
                (a.tag.to_bytes(), range, a.name_id)
            })
            .collect();
        assert_eq!(mine, other, "{name}");
        for axis in variations.axes() {
            for step in 0..=20 {
                let share = f64::from(step) / 20.0;
                let value = (axis.min + (axis.max - axis.min) * share).round();
                let mut moved = theirs.clone();
                moved.set_variation(ttf_parser::Tag::from_bytes(&axis.tag), value as f32);
                let position = variations.normalize(&[VariationSetting {
                    tag: axis.tag,
                    value,
                }]);
                let other = moved.variation_coordinates();
                assert_eq!(position.len(), other.len(), "{name}");
                // `ttf-parser` drops the fraction of the position before it
                // applies `avar`. This crate rounds as the specification
                // tells, so the last digits can differ.
                for (mine, other) in position.iter().zip(other) {
                    assert!(
                        mine.0.abs_diff(other.get()) <= 3,
                        "{name} axis {:?} at {value}: {} and {}",
                        axis.tag,
                        mine.0,
                        other.get()
                    );
                }
            }
        }
        true
    });
    println!("{checked} variable faces");
    assert!(checked >= 1, "the repository has a variable font");
}
