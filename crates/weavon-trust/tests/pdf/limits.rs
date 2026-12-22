use super::common::*;
use weavon_trust::{
    CheckLimits, CheckOptions, FindingKind, SignatureKind, TrustError, Verdict, check_signatures,
};

fn limit(file: &[u8], limits: CheckLimits) -> &'static str {
    let options = CheckOptions {
        limits,
        ..CheckOptions::default()
    };
    match check_signatures(file, &options) {
        Err(TrustError::Limit(name)) => name,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_file_that_passes_a_limit_is_an_error() {
    let one = sign(&Base::contract().build());
    let two = sign_as(&one, "second", SignatureKind::Approval);
    let limits = CheckLimits::default;
    let revisions = CheckLimits {
        max_revisions: 2,
        ..limits()
    };
    assert_eq!(limit(&two, revisions), "max_revisions");
    let signatures = CheckLimits {
        max_signatures: 1,
        ..limits()
    };
    assert_eq!(limit(&two, signatures), "max_signatures");
    let values = CheckLimits {
        max_values: 10,
        ..limits()
    };
    assert_eq!(limit(&two, values), "max_values");
}

#[test]
fn a_large_declared_size_adds_no_work() {
    let signed = sign(&Base::contract().build());
    let trailer = format!("/Size 4294967295/Root 1 0 R/Prev {}", newest_xref(&signed));
    let note = "<</Type/Annot/Subtype/Text/Rect[540 600 560 620]/Contents(Read this)/F 4>>";
    let updated = raw_update(&signed, &[(NOTE, note)], &trailer);
    assert_eq!(check(&updated)[0].verdict(), Verdict::Valid);
}

#[test]
fn many_fields_can_not_multiply_a_long_name() {
    let kids: Vec<String> = (100..1100).map(|num| format!("{num} 0 R")).collect();
    let name = "n".repeat(1 << 18);
    let with_kids = |entries: &str| {
        let mut base = Base::form();
        base.set(
            RADIO_FIELD,
            &format!("<</FT/Btn/T({name})/V/Off/Kids[{}]>>", kids.join(" ")),
        );
        for num in 100..1100 {
            base.set(num, &format!("<</Parent 16 0 R{entries}>>"));
        }
        base.build()
    };
    assert_eq!(check(&with_kids("")).len(), 0);
    let named = with_kids("/T(a)");
    assert_eq!(limit(&named, CheckLimits::default()), "max_values");
}

#[test]
fn nested_forms_can_not_multiply_the_work() {
    let signed = sign(&Base::contract().build());
    let nested = update(&signed, |u| {
        let mut inner = u.add_stream(&look(250, 26), "0 0 1 1 re f");
        for _ in 0..7 {
            let entries = format!(
                "<</Type/XObject/Subtype/Form/BBox[0 0 250 26]/Resources<</XObject<</X {inner}>>>>>>"
            );
            inner = u.add_stream(&entries, &"/X Do ".repeat(100));
        }
        u.annotate(
            PAGE_1,
            &format!("<</Type/Annot/Subtype/Stamp/Rect[70 90 320 116]/AP<</N {inner}>>>>"),
        );
    });
    let limits = CheckLimits {
        max_values: 1 << 20,
        ..CheckLimits::default()
    };
    assert_eq!(limit(&nested, limits), "max_values");
}

#[test]
fn a_deep_stack_of_graphics_states_counts_as_opaque() {
    let signed = sign(&Base::contract().build());
    let deep = update(&signed, |u| {
        let look = u.add_stream(&look(250, 26), &"q ".repeat(1 << 20));
        u.annotate(
            PAGE_1,
            &format!("<</Type/Annot/Subtype/Stamp/Rect[70 690 320 716]/AP<</N {look}>>>>"),
        );
    });
    let findings = &check(&deep)[0].findings;
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].kind, FindingKind::Overlay);
}
