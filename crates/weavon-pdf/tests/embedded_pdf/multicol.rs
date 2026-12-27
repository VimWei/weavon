use super::footnotes::{Page, native_with, note, read_pages};
use super::*;

fn render(css: &str, blocks: Vec<Block>) -> Vec<Page> {
    let document = doc(&[("pdf-css", meta_text(css))], blocks);
    let (pdf, ctx) = native_with(&document, &EmbeddedPdfOptions::default());
    assert!(ctx.diagnostics().is_empty(), "{:?}", codes(&ctx));
    check_structure(&pdf);
    check_pdfa2u_pdfua1(&pdf);
    read_pages(&pdf, 72.0)
}

fn section(style: &str, children: Vec<Block>) -> Block {
    Block::div(
        Attr::new("", vec!["toc".into()], vec![("style".into(), style.into())]),
        children,
    )
}

fn items(n: usize) -> Vec<Block> {
    (1..=n).map(|i| para(&format!("Item {i}."))).collect()
}

#[test]
fn fills_each_page_in_order_and_balances_the_last() {
    let pages = render(
        ".toc { column-count: 2; column-gap: 8mm }",
        vec![
            header(1, "start", "Index"),
            para("Intro"),
            section("", items(240)),
            para("After"),
        ],
    );
    assert!(pages.len() >= 3);
    let right = 72.0 + (468.0 + 8.0 * 72.0 / 25.4) / 2.0;
    let mut next = 1;
    for (index, page) in pages.iter().enumerate() {
        let mut columns = [Vec::new(), Vec::new()];
        for item in page.texts.iter().filter(|t| t.text.starts_with("Item")) {
            assert_eq!(item.text.replace(' ', ""), format!("Item{next}."));
            next += 1;
            let column = usize::from(item.x > 300.0);
            assert!((item.x - [72.0, right][column]).abs() < 0.05, "{item:?}");
            assert!(column == 1 || columns[1].is_empty());
            columns[column].push(item.y);
        }
        let [left, right] = columns;
        assert!(
            !right.is_empty(),
            "page {} has {} left and {} right",
            index + 1,
            left.len(),
            right.len()
        );
        assert!((left[0] - right[0]).abs() < 0.05);
        if index == 0 {
            assert!(left[0] < page.find("Intro").unwrap().y - 11.0);
        } else {
            assert!(left[0] > 700.0);
        }
        for col in [&left, &right] {
            assert!(col.windows(2).all(|pair| pair[0] - pair[1] >= 11.0));
            if index + 1 < pages.len() {
                assert!(*col.last().unwrap() < 100.0);
            }
        }
        assert!(left.len().abs_diff(right.len()) <= 1, "{left:?} {right:?}");
        if index + 1 == pages.len() {
            let after = page.find("After").unwrap();
            assert!((after.x - 72.0).abs() < 0.05);
            assert!(after.y < left.last().unwrap().min(*right.last().unwrap()) - 11.0);
        }
    }
    assert_eq!(next, 241);
}

#[test]
fn inline_columns_balance_or_fill_sequentially_and_restore_width() {
    for (fill, counts) in [("balance", [4, 4, 4]), ("auto", [12, 0, 0])] {
        let style = format!("columns: 3; gap: 1em; column-fill: {fill}");
        let pages = render(
            "",
            vec![
                para("Intro"),
                columns_div(&[("style", &style)], items(12)),
                para(
                    "This sentence needs the full page width to fit on the same line as the final word.",
                ),
            ],
        );
        assert_eq!(pages.len(), 1);
        let page = &pages[0];
        let mut seen = [0; 3];
        let mut low = f64::INFINITY;
        for item in page.texts.iter().filter(|t| t.text.starts_with("Item")) {
            let col = ((item.x - 72.0) / (479.0 / 3.0)).round() as usize;
            assert!((item.x - 72.0 - col as f64 * 479.0 / 3.0).abs() < 0.05);
            seen[col] += 1;
            low = low.min(item.y);
        }
        assert_eq!(seen, counts);
        let tail = page
            .texts
            .iter()
            .find(|t| t.text.starts_with("This"))
            .unwrap();
        assert!(tail.y < low - 11.0 && (tail.x - 72.0).abs() < 0.05);
        assert!(tail.text.ends_with("word."), "{:?}", page.texts);
    }
}

#[test]
fn toc_leaders_and_target_pages_stay_in_their_columns() {
    let pages = render(
        ".toc { columns: 2 } .toc a::after { content: leader('.') target-counter(attr(href), page) } h1 { break-before: page }",
        vec![
            section(
                "",
                vec![
                    Block::Para(vec![link("#a", "Alpha")]),
                    Block::Para(vec![link("#b", "Beta")]),
                ],
            ),
            header(1, "a", "First"),
            header(1, "b", "Second"),
        ],
    );
    assert_eq!(pages.len(), 3);
    let page = &pages[0];
    for (label, number, left) in [("Alpha", "2", 72.0), ("Beta", "3", 317.0)] {
        let entry = page.find(label).unwrap();
        let digit = page.find(number).unwrap();
        assert!(
            (entry.x - left).abs() < 0.1 && (digit.x - left - 216.88).abs() < 0.2,
            "{:?}",
            page.texts
        );
        assert!((entry.y - digit.y).abs() < 0.1);
        assert!(
            page.texts
                .iter()
                .any(|t| t.text.contains('.') && t.x > entry.x && t.x < digit.x)
        );
    }
}

#[test]
fn explicit_tracks_win_and_inner_flows_leave_notes_at_page_width() {
    let children = vec![
        column_div(&[], items(6)),
        column_div(&[], vec![para("Parallel")]),
    ];
    let pages = render(
        ".columns { columns: 3 }",
        vec![
            columns_div(&[], children),
            section(
                "columns:2",
                vec![
                    section("columns:3", items(2)),
                    Block::Para(vec![Inline::Str("Call".into()), note("Footnote")]),
                    para("End"),
                ],
            ),
            para("Tail"),
        ],
    );
    let page = &pages[0];
    let first = page
        .texts
        .iter()
        .find(|t| t.text.starts_with("Item"))
        .unwrap();
    assert!((page.find("Parallel").unwrap().y - first.y).abs() < 0.1);
    assert!(page.find("End").unwrap().x > 300.0);
    assert!((page.find("Tail").unwrap().x - 72.0).abs() < 0.1);
    assert!(
        page.notes()
            .iter()
            .any(|t| t.text == "Footnote" && t.x < 130.0)
    );
}

#[test]
fn a_long_auto_section_resumes_below_its_full_left_column() {
    let pages = render(
        "",
        vec![
            section("columns: 2; column-fill: auto", items(33)),
            para("Resume"),
        ],
    );
    let first = &pages[0];
    let entries: Vec<_> = first
        .texts
        .iter()
        .filter(|t| t.text.starts_with("Item"))
        .collect();
    assert_eq!(entries.len(), 33);
    assert!(entries[28].x < 100.0 && entries[29].x > 300.0);
    assert!(pages.len() == 2 && pages[1].find("Resume").unwrap().x < 100.0);
}

#[test]
fn counts_are_bounded_by_the_sheet_and_the_available_width() {
    let pages = render("body {columns: 3; column-gap: 12pt}", items(65));
    assert_eq!(pages.len(), 1);
    assert!(pages[0].texts.iter().any(|t| (t.x - 392.0).abs() < 0.05));
    let pages = render("", vec![section("columns: 99; gap: 1rem", items(12))]);
    let entries: Vec<_> = pages[0]
        .texts
        .iter()
        .filter(|t| t.text.starts_with("Item"))
        .collect();
    assert_eq!(entries.len(), 12);
    for (i, pair) in entries.as_chunks::<2>().0.iter().enumerate() {
        assert!((pair[0].x - 72.0 - i as f64 * 479.0 / 6.0).abs() < 0.05);
        assert!((pair[1].x - pair[0].x).abs() < 0.05);
    }
}

#[test]
fn a_section_honours_the_page_limit() {
    let document = doc(&[], vec![section("columns: 2", items(240))]);
    let options = EmbeddedPdfOptions {
        max_pages: 1,
        ..EmbeddedPdfOptions::default()
    };
    let err = write_embedded_pdf(&document, &options, &mut Context::pure()).unwrap_err();
    assert!(err.to_string().contains("more than 1 pages"), "{err}");
}

#[test]
fn a_rule_divides_the_gap_on_each_page() {
    let document = doc(
        &[],
        vec![section(
            "columns:2; column-gap: 18pt; column-rule: 2pt solid #3276af",
            items(80),
        )],
    );
    let (pdf, _) = native_with(&document, &EmbeddedPdfOptions::default());
    let streams = content_streams(&pdf);
    assert_eq!(streams.len(), 2);
    for stream in streams {
        let rects = page_space_rects(&stream);
        assert!(
            rects.iter().any(|[x, _, w, h]| (x - 305.0).abs() < 0.05
                && (w - 2.0).abs() < 0.05
                && *h > 100.0),
            "{rects:?}"
        );
    }
}

#[test]
fn a_narrow_page_reduces_the_count_and_caps_the_gap() {
    let pages = render(
        "@page { size: 240pt 400pt; margin: 72pt }",
        vec![section(
            "columns:6; gap:900px",
            vec![para("One"), para("Two")],
        )],
    );
    assert_eq!(pages.len(), 1);
    let left = pages[0].find("One").unwrap();
    let right = pages[0].find("Two").unwrap();
    assert!(
        (left.x - 72.0).abs() < 0.05
            && (right.x - 132.0).abs() < 0.05
            && (left.y - right.y).abs() < 0.05,
        "{left:?} {right:?}"
    );
}

#[test]
fn a_box_in_the_flow_reopens_and_a_nested_section_stacks() {
    let boxed = section(
        "border:1pt solid blue; padding:4pt",
        vec![section("columns: 3", items(40))],
    );
    let pages = render(
        "",
        vec![
            section("columns:2; column-fill:auto", vec![boxed]),
            para("After"),
        ],
    );
    let items: Vec<_> = pages[0]
        .texts
        .iter()
        .filter(|t| t.text.starts_with("Item"))
        .collect();
    assert_eq!(items.len(), 40);
    assert!(
        items
            .iter()
            .all(|t| (t.x - 76.0).abs() < 0.05 || (t.x - 321.0).abs() < 0.05)
    );
    assert!(items[39].x > 300.0);
    assert!(pages.last().unwrap().find("After").is_some());
}

#[test]
fn a_kept_pair_moves_to_the_next_column_together() {
    for pair in [
        vec![section(
            "break-inside:avoid",
            vec![para("First"), para("Second")],
        )],
        vec![
            section("break-after:avoid", vec![para("First")]),
            para("Second"),
        ],
    ] {
        let mut children = items(28);
        children.extend(pair);
        let pages = render("", vec![section("columns:2; column-fill:auto", children)]);
        let first = pages[0].find("First").unwrap();
        let second = pages[0].find("Second").unwrap();
        assert!(
            first.x > 300.0 && first.y > 700.0 && (first.x - second.x).abs() < 0.1,
            "{first:?} {second:?}"
        );
    }
}
