use super::common::*;
use weavon_trust::FindingKind as Kind;

const OVER_TEXT: &str = "/Rect[70 690 320 716]";
const EMPTY: &str = "/Rect[70 90 320 116]";

fn findings(file: &[u8]) -> Vec<Kind> {
    let reports = check(file);
    let found = reports[0].findings.iter().map(|finding| finding.kind);
    found.collect()
}

fn with_annotation(annotation: &str) -> Vec<Kind> {
    findings(&update(&sign(&Base::contract().build()), |u| {
        u.annotate(PAGE_1, &format!("<</Type/Annot/F 4{annotation}>>"));
    }))
}

fn with_stamps(count: usize, place: &str, content: &str) -> Vec<Kind> {
    let mut file = sign(&Base::contract().build());
    for _ in 0..count {
        file = update(&file, |u| {
            let resources = "/Resources<</Font<</F1 5 0 R/F2<</Type/Font/Subtype/Type1\
                 /BaseFont/ZapfDingbats>>>>/XObject<</I 8 0 R>>/ExtGState<</Mark<</BM/Multiply>>\
                 /Half<</ca 0.5>>/Full<</ca 1>>>>>>";
            let entries = format!("<</Type/XObject/Subtype/Form/BBox[0 0 250 26]{resources}>>");
            let look = u.add_stream(&entries, content);
            u.annotate(
                PAGE_1,
                &format!("<</Type/Annot/Subtype/Stamp/F 4{place}/AP<</N {look}>>>>"),
            );
        });
    }
    findings(&file)
}

#[test]
fn a_new_annotation_has_a_type_of_the_standard() {
    let annotation = |entries: &str| with_annotation(&format!("{entries}{EMPTY}"));
    assert_eq!(annotation("/Subtype/Square"), []);
    assert_eq!(annotation("/Subtype/Sticker"), [Kind::AnnotationType]);
    assert_eq!(annotation("/Subtype/"), [Kind::AnnotationType]);
    assert_eq!(annotation(""), [Kind::AnnotationType]);
}

#[test]
fn a_look_hides_text_only_when_the_text_does_not_show_through() {
    let over_text = |content: &str| with_stamps(1, OVER_TEXT, content);
    for content in [
        "",
        "/Mark gs 1 1 0 rg 0 0 250 26 re f",
        "/Mark gs 0 0 1 rg 0 0 250 26 re f",
        "/Half gs 1 g 0 0 250 26 re f",
        "1 0 0 RG 0 2 m 250 2 l S",
        "q 1 0 0 rg 0 0 250 2 re f Q",
    ] {
        assert_eq!(over_text(content), [], "{content}");
    }
    for content in [
        "1 g 0 0 250 26 re f",
        "/Mark gs 0 g 0 0 250 26 re f",
        "/Half gs /Full gs 1 g 0 0 250 26 re f",
        "/Half gs 1 g 0 0 250 26 re f 0 0 250 26 re f",
        "1 G 0 2 m 250 2 l S",
        "1 G 26 w 0 13 m 250 13 l S",
        "250 0 0 26 0 0 cm /I Do",
        "BT /F1 14 Tf 2 10 Td (000) Tj ET",
        "1 G 0 0 m 250 0 l 0 4 m 250 4 l 0 8 m 250 8 l S",
        "/Unknown Do",
    ] {
        assert_eq!(over_text(content), [Kind::Overlay], "{content}");
        assert_eq!(with_stamps(1, EMPTY, content), [], "{content}");
    }
}

#[test]
fn see_through_layers_hide_text_together() {
    let layer = "/Half gs 1 g 0 0 250 26 re f";
    assert_eq!(with_stamps(1, OVER_TEXT, layer), []);
    assert_eq!(with_stamps(2, OVER_TEXT, layer), [Kind::Overlay; 2]);
    assert_eq!(with_stamps(2, EMPTY, layer), []);
}

#[test]
fn a_reader_draws_some_annotations_that_have_no_look() {
    let annotation = |entries: &str| with_annotation(&format!("/Subtype{entries}"));
    for entries in [
        format!("/Text{OVER_TEXT}"),
        format!("/Link/Border[0 0 1]{OVER_TEXT}"),
        format!("/Ink/InkList[[70 700 320 700]]/C[1 0 0]/BS<</W 2>>{OVER_TEXT}"),
    ] {
        assert_eq!(annotation(&entries), [], "{entries}");
    }
    for entries in [
        format!("/FreeText/DA(/F1 14 Tf){OVER_TEXT}"),
        format!("/Link/Border[0 0 30]{OVER_TEXT}"),
        format!("/Ink/InkList[[70 700 320 700]]/C[0 0 1]/BS<</W 20>>{OVER_TEXT}"),
        format!("/Ink/InkList[[70 700 320 700]]/C[1]{OVER_TEXT}"),
        format!("/Ink/InkList[[70 703 320 703]]/BS<</W 20>>{EMPTY}"),
        format!("/Circle/IC[1]/AP<<>>{OVER_TEXT}"),
    ] {
        assert_eq!(annotation(&entries), [Kind::Overlay], "{entries}");
    }
}

#[test]
fn the_icon_of_a_note_can_have_a_look_that_hides_text() {
    let file = update(&sign(&Base::contract().build()), |u| {
        let look = u.add_stream(&look(24, 24), "1 g 0 0 24 24 re f");
        let note = format!("<</Type/Annot/Subtype/Text/Rect[72 694 96 718]/AP<</N {look}>>>>");
        u.annotate(PAGE_1, &note);
    });
    assert_eq!(findings(&file), [Kind::Overlay]);
}

#[test]
fn the_window_of_a_note_can_move_but_not_become_something_else() {
    let mut base = Base::contract();
    base.set(
        PAGE_1,
        "<</Type/Page/Parent 2 0 R/Contents 6 0 R/Annots[12 0 R 28 0 R]>>",
    );
    base.set(
        28,
        "<</Type/Annot/Subtype/Popup/Rect[70 690 320 716]/Parent 12 0 R/S/GoTo>>",
    );
    base.add(CATALOG, "/OpenAction 28 0 R");
    let signed = sign(&base.build());
    let change = |entries: &str| findings(&update(&signed, |u| u.edit(28, entries)));
    assert_eq!(
        change("<</Subtype/Stamp>>"),
        [Kind::CatalogEntry, Kind::Overlay]
    );
    assert_eq!(change("<</S/JavaScript>>"), [Kind::CatalogEntry]);

    let mut base = Base::contract();
    base.set(
        PAGE_1,
        "<</Type/Page/Parent 2 0 R/Contents 6 0 R/Annots[12 0 R 28 0 R]>>",
    );
    base.set(
        28,
        "<</Type/Annot/Subtype/Popup/Rect[70 690 320 716]/Parent 12 0 R>>",
    );
    let signed = sign(&base.build());
    let change = |entries: &str| findings(&update(&signed, |u| u.edit(28, entries)));
    assert_eq!(change("<</Rect[70 90 320 116]/Open true>>"), []);
    assert_eq!(change("<</Subtype/Stamp>>"), [Kind::Overlay]);
}

fn with_white_stamp(base: &Base, place: &str) -> Vec<Kind> {
    findings(&update(&sign(&base.build()), |u| {
        let look = u.add_stream(&look(250, 26), "1 g 0 0 250 26 re f");
        let stamp = format!("<</Type/Annot/Subtype/Stamp{place}/AP<</N {look}>>>>");
        u.annotate(PAGE_1, &stamp);
    }))
}

#[test]
fn a_signed_value_is_content_that_a_new_annotation_can_hide() {
    let over_field = "/Rect[72 400 272 420]";
    let mut base = Base::form();
    assert_eq!(with_white_stamp(&base, over_field), []);
    base.add(NAME_FIELD, "/V(Ann)/AP<</N 23 0 R>>");
    let look = look(200, 20);
    let text = "BT /F1 12 Tf 2 5 Td (Ann) Tj ET";
    base.stream(23, &look[2..look.len() - 2], text);
    assert_eq!(with_white_stamp(&base, over_field), [Kind::Overlay]);
    assert_eq!(with_white_stamp(&base, "/Rect[72 480 272 500]"), []);
}

#[test]
fn a_drawing_is_content_that_a_new_annotation_can_hide() {
    let wave = "0 0 m 9 9 9 -9 20 0 c 29 9 29 -9 40 0 c 49 9 49 -9 60 0 c 69 9 69 -9 80 0 c \
                89 9 89 -9 100 0 c S";
    let image = "BI /W 1 /H 1 /BPC 8 /CS /G ID x EI";
    let round = "60 80 m 340 80 l 350 80 350 80 350 90 c 350 130 l 350 140 350 140 340 140 c \
                 60 140 l 50 140 50 140 50 130 c 50 90 l 50 80 50 80 60 80 c f";
    let below = |content: &str| {
        let mut base = Base::contract();
        base.stream(CONTENT_1, "", content);
        with_white_stamp(&base, EMPTY)
    };
    assert_eq!(
        below(&format!("1 0 0 1 100 100 cm {wave}")),
        [Kind::Overlay]
    );
    assert_eq!(
        below(&format!(
            "q 5 0 0 5 9 9 cm {image} Q 1 0 0 1 100 100 cm {wave}"
        )),
        [Kind::Overlay]
    );
    assert_eq!(below(&format!("1 0 0 1 100 300 cm {wave}")), []);
    assert_eq!(below(round), []);
}

fn with_value(signed_look: Option<&str>, content: &str) -> Vec<Kind> {
    with_value_in(signed_look, &look(250, 26), content)
}

fn with_value_in(signed_look: Option<&str>, new_look: &str, content: &str) -> Vec<Kind> {
    let mut base = Base::form();
    base.set(
        NAME_FIELD,
        "<</Type/Annot/Subtype/Widget/FT/Tx/T(name)/Rect[70 650 320 676]/F 4>>",
    );
    if let Some(content) = signed_look {
        base.add(NAME_FIELD, "/AP<</N 23 0 R>>");
        let look = look(250, 26);
        base.stream(23, &look[2..look.len() - 2], content);
    }
    findings(&update(&sign(&base.build()), |u| {
        let look = u.add_stream(new_look, content);
        u.edit(NAME_FIELD, &format!("<</V(Bob)/AP<</N {look}>>>>"));
    }))
}

#[test]
fn a_font_with_other_characters_hides_the_text_below_its_field() {
    let with_font = |encoding: &str, text: &str| {
        let font = format!("<</Type/Font/Subtype/TrueType/BaseFont/Arial/Encoding<<{encoding}>>>>");
        let look = look(250, 26).replace("5 0 R", &font);
        with_value_in(
            None,
            &look,
            &format!("BT /F1 12 Tf 0 g 2 8 Td {text} Tj ET"),
        )
    };
    let common = "/Differences[24/breve 39/quotesingle 66/B 96/grave 128/bullet 233/eacute]";
    for (encoding, text) in [
        ("/BaseEncoding/WinAnsiEncoding", "(Bob)"),
        (common, "(Bob)"),
        (common, "<42E96F62>"),
        ("/Differences[9223372036854775807/A/B]", "(Bob)"),
    ] {
        assert_eq!(with_font(encoding, text), [], "{encoding} {text}");
    }
    for (encoding, text) in [
        ("/Differences[111/filledbox]", "(Bob)"),
        ("/Differences[65/A/H18533]", "(Bob)"),
        ("/Differences[255/B/ydieresis 200/filledbox]", "<42C86F62>"),
    ] {
        let found = with_font(encoding, text);
        assert_eq!(found, [Kind::Overlay], "{encoding} {text}");
    }
}

#[test]
fn a_value_hides_the_text_below_its_field_only_with_a_new_background() {
    let value = "BT /F1 12 Tf 0 g 2 8 Td (Bob) Tj ET";
    let background = "1 g 0 0 250 26 re f";
    let both = format!("{background} {value}");
    assert_eq!(with_value(None, value), []);
    assert_eq!(with_value(None, &both), [Kind::Overlay]);
    assert_eq!(with_value(Some(background), &both), []);
    for signed_look in [
        "1 g 0 0 100 26 re f",
        "0 0 1 1 re W n 1 g 0 0 250 26 re f",
        "/Mark gs 1 g 0 0 250 26 re f",
        "/OC /L BDC 1 g 0 0 250 26 re f EMC",
    ] {
        let found = with_value(Some(signed_look), &both);
        assert_eq!(found, [Kind::Overlay], "{signed_look}");
    }
    for unusual_text in [
        "BT /F1 12 Tf 1 g 2 8 Td (Bob) Tj ET",
        "BT /F1 60 Tf 0 g 2 8 Td (Bob) Tj ET",
        "BT /F1 6 Tf 9 0 0 9 2 8 Tm (Bob) Tj ET",
        "BT /F1 12 Tf 2 Tr 9 w 2 8 Td (Bob) Tj ET",
    ] {
        let found = with_value(None, unusual_text);
        assert_eq!(found, [Kind::Overlay], "{unusual_text}");
    }
}

#[test]
fn a_field_shows_its_new_value() {
    let mut base = Base::form();
    base.add(NAME_FIELD, "/V(Ann)/AP<</N 23 0 R>>");
    let look = look(200, 20);
    let text = "BT /F1 12 Tf 2 5 Td (Ann) Tj ET";
    base.stream(23, &look[2..look.len() - 2], text);
    let signed = sign(&base.build());
    let change = |reader_draws: bool| {
        findings(&update(&signed, |u| {
            u.edit(NAME_FIELD, "<</V(Bob)>>");
            if reader_draws {
                u.edit(ACRO_FORM, "<</NeedAppearances true>>");
            }
        }))
    };
    assert_eq!(change(false), [Kind::FieldAppearance]);
    assert_eq!(change(true), []);
}
