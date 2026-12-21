use super::{Work, run_in};

const OUTSIDE_TITLE: &str = "Parentsecretmark";
const OUTSIDE_STYLE: &str = "OUTSIDE-CSL-MARKER";
const INSIDE_TITLE: &str = "Insidemark";

fn citation_work(name: &str) -> Work {
    let work = Work::new(name);
    work.write(
        "parent.bib",
        format!("@book{{leak, author={{Secret, Parent}}, title={{{{{OUTSIDE_TITLE}}}}}, year={{1999}}}}\n"),
    );
    work.write(
        "outside.csl",
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
             <style xmlns=\"http://purl.org/net/xbiblio/csl\" class=\"in-text\" version=\"1.0\">\
             <info><title>Outside</title><id>outside</id><updated>2020-01-01T00:00:00+00:00</updated></info>\
             <citation><layout><text value=\"{OUTSIDE_STYLE}\"/></layout></citation>\
             <bibliography><layout><text variable=\"title\"/></layout></bibliography></style>\n"
        ),
    );
    work.write(
        "proj/refs.bib",
        format!("@book{{inside, author={{Inside, Author}}, title={{{{{INSIDE_TITLE}}}}}, year={{2001}}}}\n"),
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink("../parent.bib", work.path("proj/link.bib")).expect("make a link");
    work
}

#[cfg(unix)]
fn markdown_escaped_path(path: &std::path::Path) -> String {
    format!("'{}'", path.display().to_string().replace('-', r"\-"))
}

fn build_folder(work: &Work, front_matter: &str, cite: &str, extra: &[&str]) -> (i32, String) {
    let _ = std::fs::remove_dir_all(work.path("out"));
    work.write(
        "proj/doc.md",
        format!("---\n{front_matter}---\n\nSee [@{cite}].\n"),
    );
    let fixed = [
        "build",
        "proj",
        "--output-dir",
        "out",
        "-t",
        "html",
        "--citeproc",
        "--no-cache",
    ];
    let run = run_in(&work.0, &[&fixed[..], extra].concat());
    let html = std::fs::read_to_string(work.path("out/doc.html")).unwrap_or_default();
    (run.code, format!("{html}\n{}", run.stderr))
}

#[test]
fn a_folder_build_reads_no_bibliography_or_style_outside_its_folders() {
    let work = citation_work("cite-outside");
    let mut refused = vec![
        ("bibliography: ../parent.bib\n".to_owned(), "leak"),
        (
            "bibliography: refs.bib\ncsl: ../outside.csl\n".to_owned(),
            "inside",
        ),
    ];
    #[cfg(unix)]
    {
        let parent = work.path("parent.bib");
        let style = work.path("outside.csl");
        refused.push(("bibliography: link.bib\n".to_owned(), "leak"));
        refused.push((
            format!("bibliography: {}\n", markdown_escaped_path(&parent)),
            "leak",
        ));
        let csl = markdown_escaped_path(&style);
        refused.push((format!("bibliography: refs.bib\ncsl: {csl}\n"), "inside"));
    }
    for extra in [&[][..], &["--sandbox"]] {
        for (front_matter, cite) in &refused {
            let (code, text) = build_folder(&work, front_matter, cite, extra);
            assert_ne!(code, 0, "{extra:?} {front_matter}: {text}");
            assert!(
                !text.contains(OUTSIDE_TITLE),
                "{extra:?} {front_matter}: {text}"
            );
            assert!(
                !text.contains(OUTSIDE_STYLE),
                "{extra:?} {front_matter}: {text}"
            );
        }
    }
    work.write("proj/weavon.yaml", "title: Project\n");
    let trust = run_in(&work.path("proj"), &["trust"]);
    assert_eq!(trust.code, 0, "{}", trust.stderr);
    for (front_matter, cite) in &refused {
        let (code, text) = build_folder(&work, front_matter, cite, &[]);
        assert_ne!(code, 0, "weavon.yaml {front_matter}: {text}");
        assert!(
            !text.contains(OUTSIDE_TITLE),
            "weavon.yaml {front_matter}: {text}"
        );
        assert!(
            !text.contains(OUTSIDE_STYLE),
            "weavon.yaml {front_matter}: {text}"
        );
    }
}

#[test]
fn a_folder_build_reads_the_bibliography_of_its_folder_and_of_an_option() {
    let work = citation_work("cite-allowed");
    let (code, text) = build_folder(&work, "bibliography: refs.bib\n", "inside", &[]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains(INSIDE_TITLE), "{text}");
    let options = ["--bibliography", "parent.bib", "--csl", "outside.csl"];
    let (code, text) = build_folder(&work, "", "leak", &options);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains(OUTSIDE_TITLE), "{text}");
    assert!(text.contains(OUTSIDE_STYLE), "{text}");
}

#[test]
fn a_book_reads_no_bibliography_or_style_outside_the_project() {
    let work = citation_work("cite-book");
    let proj = work.path("proj");
    work.write(
        "proj/weavon.yaml",
        "title: Book\nchapters: [doc.md]\ntargets: [html]\n",
    );
    let trust = run_in(&proj, &["trust"]);
    assert_eq!(trust.code, 0, "{}", trust.stderr);
    for (front_matter, cite) in [
        ("bibliography: ../parent.bib\n", "leak"),
        ("bibliography: refs.bib\ncsl: ../outside.csl\n", "inside"),
        ("bibliography: refs.bib\n", "inside"),
    ] {
        work.write(
            "proj/doc.md",
            format!("---\n{front_matter}---\n\nSee [@{cite}].\n"),
        );
        let run = run_in(&proj, &["build", "--force", "--no-cache"]);
        let html = std::fs::read_to_string(proj.join("dist/index.html")).unwrap_or_default();
        let _ = std::fs::remove_dir_all(proj.join("dist"));
        assert!(!html.contains(OUTSIDE_TITLE), "{front_matter}: {html}");
        assert!(!html.contains(OUTSIDE_STYLE), "{front_matter}: {html}");
        let inside = cite == "inside" && !front_matter.contains("csl");
        assert_eq!(run.code == 0, inside, "{front_matter}: {}", run.stderr);
        assert_eq!(
            html.contains(INSIDE_TITLE),
            inside,
            "{front_matter}: {html}"
        );
    }
}
