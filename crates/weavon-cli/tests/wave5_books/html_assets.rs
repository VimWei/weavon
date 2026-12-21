use super::{Work, run_in};

/// Regression: an HTML book that the user did not trust kept its image
/// links but left the images out of `dist`.
#[test]
fn an_html_book_copies_its_project_images_into_the_output_folder() {
    let work = Work::new("book-assets");
    work.write("outside.gif", b"GIF89a outside");
    work.write("book/img/pic.gif", b"GIF89a inside");
    work.write(
        "book/logo.svg",
        "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(work.path("outside.gif"), work.path("book/link.gif"))
        .expect("make a link");
    let link = if cfg!(unix) { " ![d](link.gif)" } else { "" };
    work.write(
        "book/ch01.md",
        format!(
            "---\nlang: \"en--GB\"\n---\n# One\n\n\
             ![a](img/pic.gif) ![b](logo.svg) ![c](../outside.gif){link}\n"
        ),
    );
    work.write(
        "book/weavon.yaml",
        "title: T\nchapters: [ch01.md]\ntargets: [html]\n",
    );
    let book = work.path("book");
    let built = run_in(&book, &["build"]);
    assert_eq!(built.code, 0, "{}", built.stderr);

    let read = |rel: &str| std::fs::read(book.join("dist").join(rel)).ok();
    assert_eq!(read("img/pic.gif").as_deref(), Some(&b"GIF89a inside"[..]));
    assert!(read("logo.svg").is_some());
    assert!(read("link.gif").is_none());
    assert!(!work.path("dist/outside.gif").exists());
    assert!(!work.path("book/outside.gif").exists());

    let html = std::fs::read_to_string(book.join("dist/index.html")).expect("read html");
    assert!(html.contains(r#"<html lang="en--GB""#), "{html}");
    assert!(
        html.contains("main svg,main img{max-width:100%;height:auto}"),
        "{html}"
    );
}
