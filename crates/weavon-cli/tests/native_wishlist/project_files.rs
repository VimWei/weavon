use super::*;

#[test]
fn weavon_yaml_profiles_and_print_config() {
    let work = Work::new("config");
    // A project file above the folder with `.git` does not count.
    std::fs::create_dir_all(work.path("repo/.git")).expect("repo");
    work.write("weavon.yaml", "to: latex\n");
    work.write(
        "repo/weavon.yaml",
        "to: plain\nprofiles:\n  web:\n    to: html\n",
    );
    work.write("repo/deep/x/doc.md", "# Hi\n");
    work.write("other/.git/HEAD", "");
    work.write("other/doc.md", "# Hi\n");
    let run = work.run(&["repo/deep/x/doc.md"], "");
    assert_eq!(run.stdout, "Hi\n");
    let run = work.run(&["repo/deep/x/doc.md", "--profile", "web"], "");
    assert_eq!(run.stdout, "<h1 id=\"hi\">Hi</h1>\n");
    let run = work.run(
        &["repo/deep/x/doc.md", "--profile=web", "-t", "markdown"],
        "",
    );
    assert_eq!(run.stdout, "# Hi\n");
    let run = work.run(&["repo/deep/x/doc.md", "--no-config"], "");
    assert_eq!(run.stdout, "<h1 id=\"hi\">Hi</h1>\n");
    let run = work.run(&["other/doc.md"], "");
    assert_eq!(run.stdout, "<h1 id=\"hi\">Hi</h1>\n");
    let run = work.run(&["repo/deep/x/doc.md", "--profile", "wbe"], "");
    assert_eq!(run.code, 6);
    assert!(run.stderr.contains("Did you mean 'web'?"), "{}", run.stderr);
    let run = work.run(
        &[
            "repo/deep/x/doc.md",
            "--profile=web",
            "--print-config",
            "-s",
        ],
        "",
    );
    assert_eq!(run.code, 0);
    assert!(run.stdout.contains("# profiles: web\n"), "{}", run.stdout);
    assert!(
        run.stdout.contains("to: html  # profile web in "),
        "{}",
        run.stdout
    );
    assert!(run.stdout.contains("standalone: true  # command line\n"));
    assert!(run.stdout.contains("compat: native"));
    let run = work.run_with(&["--print-config"], "", |c| {
        c.env("WEAVON_COMPAT", "pandoc-3.14");
    });
    assert_eq!(run.code, 6);
}

#[cfg(unix)]
#[test]
fn an_untrusted_project_file_cannot_run_filters_or_write_files() {
    let work = Work::new("trust-filters");
    write_marking_filter(&work, "f.sh");
    let victim = format!("victim-{}.txt", std::process::id());
    work.write(
        "weavon.yaml",
        &format!("filters: [./f.sh]\noutput-file: ../{victim}\nto: plain\n"),
    );
    work.write("README.md", "# Hi\n");
    let outside = work.path("..").join(&victim);
    let run = work.run(&["README.md"], "");
    assert_eq!(
        (run.code, run.stdout.as_str()),
        (0, "Hi\n"),
        "{}",
        run.stderr
    );
    assert!(!work.path("PWNED").exists(), "the filter ran");
    assert!(!outside.exists(), "the output file was written");
    for key in ["filters", "output-file"] {
        let warning = format!("weavon.yaml: '{key}' needs trust and was skipped");
        assert!(run.stderr.contains(&warning), "{}", run.stderr);
    }
    // `--sandbox` skips the project file completely.
    let run = work.run(&["--sandbox", "README.md"], "");
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (0, "<h1 id=\"hi\">Hi</h1>\n", "")
    );
    assert!(
        !work.path("PWNED").exists(),
        "the filter ran with --sandbox"
    );
    assert!(!outside.exists());
    let trust = work.run(&["trust"], "");
    assert_eq!(trust.code, 0, "{}", trust.stderr);
    let run = work.run(&["README.md"], "");
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert!(
        work.path("PWNED").exists(),
        "the trusted filter did not run"
    );
    let _ = std::fs::remove_file(&outside);
}

#[test]
fn an_untrusted_project_file_turns_on_includes_only_inside_its_folder() {
    let work = Work::new("trust-include");
    work.write(
        "proj/weavon.yaml",
        "from: markdown+x_include+smart\nto: plain\n",
    );
    work.write("proj/part.txt", "INSIDE-LINE\n");
    work.write("secret.txt", "SECRET-LINE\n");
    work.write("proj/doc.md", "Text...\n\n!include part.txt\n");
    let run = work.run(&["proj/doc.md"], "");
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert!(run.stdout.contains("INSIDE-LINE"), "{}", run.stdout);
    assert!(run.stdout.contains("Text…"), "{}", run.stdout);
    assert!(!run.stderr.contains("needs trust"), "{}", run.stderr);
    work.write("proj/doc.md", "Text...\n\n!include ../secret.txt\n");
    let run = work.run(&["proj/doc.md"], "");
    assert!(!run.stdout.contains("SECRET-LINE"), "{}", run.stdout);
}

#[test]
fn trusted_config_paths_start_at_the_folder_of_the_file() {
    let work = Work::new("trust-paths");
    work.write("docs/weavon.yaml", "filters: [upper.lua]\nto: plain\n");
    work.write(
        "docs/upper.lua",
        "function Str(el) return pandoc.Str(el.text:upper()) end\n",
    );
    work.write("docs/a.md", "word\n");
    for args in [
        &["--config", "docs/weavon.yaml", "docs/a.md"][..],
        &["--config=docs/weavon.yaml", "docs/a.md"],
    ] {
        let run = work.run(args, "");
        assert_eq!(
            (run.code, run.stdout.as_str()),
            (0, "WORD\n"),
            "{args:?}: {}",
            run.stderr
        );
    }
    // Without trust, the Lua filter is skipped.
    let run = work.run(&["docs/a.md"], "");
    assert_eq!(run.stdout, "word\n");
    let trust = work.run(&["trust", "docs/weavon.yaml"], "");
    assert_eq!(trust.code, 0, "{}", trust.stderr);
    let run = work.run(&["docs/a.md"], "");
    assert_eq!(
        (run.code, run.stdout.as_str()),
        (0, "WORD\n"),
        "{}",
        run.stderr
    );
    for run in compat_runs(&work, &["--config", "docs/weavon.yaml"], "") {
        assert_eq!(run.code, 6);
        assert!(
            run.stderr.starts_with("Unknown option --config."),
            "{}",
            run.stderr
        );
    }
    // `compat` in the file is an error.
    work.write("c/weavon.yaml", "compat: pandoc-3.14\n");
    work.write("c/a.md", "x\n");
    let run = work.run(&["c/a.md"], "");
    assert_eq!(run.code, 6);
    assert!(
        run.stderr.contains("`compat` is not permitted"),
        "{}",
        run.stderr
    );
}

#[test]
fn includes_stay_in_the_root_folder() {
    let work = Work::new("include-root");
    work.write("secret.txt", "SECRET-LINE\n");
    work.write("docs/abs.md", "");
    let absolute = work.path("secret.txt");
    work.write(
        "docs/abs.md",
        &format!("!include {} code=\n", absolute.display()),
    );
    work.write("docs/rel.md", "!include ../secret.txt\n");
    for doc in ["docs/abs.md", "docs/rel.md"] {
        let run = work.run(&["-f", "markdown+x_include", "-t", "plain", doc], "");
        assert_eq!(run.code, 4, "{doc}: {}", run.stderr);
        assert!(!run.stdout.contains("SECRET-LINE"));
        assert!(
            run.stderr.contains("E_INCLUDE_OUTSIDE_ROOT"),
            "{}",
            run.stderr
        );
        assert_eq!(
            run.stderr.matches("is outside the include root").count(),
            1,
            "{}",
            run.stderr
        );
    }
    for extra in [&["--allow-include-outside"][..], &["--include-root", "."]] {
        let mut args = vec!["-f", "markdown+x_include", "-t", "plain", "docs/rel.md"];
        args.extend_from_slice(extra);
        let run = work.run(&args, "");
        assert_eq!(
            (run.code, run.stdout.as_str()),
            (0, "SECRET-LINE\n"),
            "{}",
            run.stderr
        );
    }
    let mut files = String::new();
    for n in 0..10 {
        let text = if n == 9 {
            "Leaf.\n".to_owned()
        } else {
            format!("!include f{}.md\n\n", n + 1).repeat(4)
        };
        work.write(&format!("bomb/f{n}.md"), &text);
        files.push_str(&format!("f{n}.md "));
    }
    let started = std::time::Instant::now();
    let run = work.run(
        &["-f", "markdown+x_include", "-t", "plain", "bomb/f0.md"],
        "",
    );
    assert_eq!(run.code, 4, "{}", run.stderr);
    assert!(run.stderr.contains("E_INCLUDE_BUDGET"), "{}", run.stderr);
    if std::env::var_os("WEAVON_TIMING").is_some() {
        assert!(
            started.elapsed() < std::time::Duration::from_secs(20),
            "{files}"
        );
    }
}

#[test]
fn an_untrusted_project_file_cannot_add_raw_head_or_body_text() {
    let work = Work::new("trust-raw-template");
    work.write("head.html", "<meta name=\"from-head-file\">\n");
    work.write(
        "weavon.yaml",
        "to: html\nstandalone: true\ninclude-in-header: head.html\n\
         variables:\n  header-includes: \"<script>alert(1)</script>\"\n  include-after: \"<script>after</script>\"\n\
         metadata:\n  include-before: \"<script>before</script>\"\n  lang: en\n",
    );
    work.write("doc.md", "# Hi\n");
    let run = work.run(&["doc.md"], "");
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert!(!run.stdout.contains("<script>"), "{}", run.stdout);
    assert!(!run.stdout.contains("from-head-file"), "{}", run.stdout);
    assert!(!run.stdout.contains("before"), "{}", run.stdout);
    for key in ["include-in-header", "metadata", "variables"] {
        let warning = format!("weavon.yaml: '{key}' needs trust and was skipped");
        assert!(run.stderr.contains(&warning), "{}", run.stderr);
    }
    let trust = work.run(&["trust"], "");
    assert_eq!(trust.code, 0, "{}", trust.stderr);
    let run = work.run(&["doc.md"], "");
    assert_eq!(run.code, 0, "{}", run.stderr);
    for text in [
        "<script>alert(1)</script>",
        "<script>after</script>",
        "from-head-file",
        "lang=\"en\"",
    ] {
        assert!(run.stdout.contains(text), "{text}: {}", run.stdout);
    }
}

#[test]
fn project_epub_profile_embeds_the_cover_and_fonts_and_prints_their_origins() {
    use weavon_archive::zip::{Archive, ArchiveLimits};

    let work = Work::new("project-epub");
    work.write(
        "book/weavon.yaml",
        "profiles:\n  epub:\n    to: epub3\n    epub-cover-image: cover.png\n    epub-fonts: [face.ttf]\n",
    );
    work.write("book/face.ttf", "font bytes");
    work.write("ch01.md", "# First\n");
    work.write("ch02.md", "# Second\n");
    let cover = include_bytes!("../../../../conformance/fixtures/pandoc-changes/cover.png");
    std::fs::write(work.path("book/cover.png"), cover).expect("write cover");
    let args = ["--config", "book/weavon.yaml", "--profile", "epub"];
    let run = work.run(
        &[&args[..], &["ch01.md", "ch02.md", "-o", "out.epub"]].concat(),
        "",
    );
    assert_eq!(run.code, 0, "{}", run.stderr);
    let bytes = work.read("out.epub");
    let mut epub = Archive::open(&bytes, ArchiveLimits::default()).expect("read EPUB");
    assert_eq!(
        epub.read("EPUB/media/file0.png").expect("cover"),
        Some(cover.to_vec())
    );
    assert_eq!(
        epub.read("EPUB/fonts/face.ttf").expect("font"),
        Some(b"font bytes".to_vec())
    );
    let printed = work.run(&[&args[..], &["--print-config"]].concat(), "");
    assert_eq!(printed.code, 0, "{}", printed.stderr);
    for line in [
        "epub-cover-image: book/cover.png  # profile epub",
        "epub-fonts:  # profile epub",
        "  - book/face.ttf",
    ] {
        assert!(
            printed.stdout.contains(line),
            "missing {line} in {}",
            printed.stdout
        );
    }
}

#[test]
fn project_inputs_supply_chapters_unless_the_command_names_files() {
    let work = Work::new("project-inputs");
    work.write("book/ch01.md", "First\n");
    work.write("book/ch02.md", "Second\n");
    work.write("other.md", "Other\n");
    work.write("book/weavon.yaml", "input-files: [ch01.md, ch02.md]\nchapters: [ch01.md, ch02.md]\nprofiles:\n  text:\n    to: plain\n  single:\n    input-file: ch02.md\n    to: plain\n");
    let args = ["--config", "book/weavon.yaml", "--profile", "text"];
    let run = work.run(&args, "");
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert_eq!(run.stdout, "First\n\nSecond\n");
    assert_eq!(run.stderr, "");
    let printed = work.run(&[&args[..], &["--print-config"]].concat(), "");
    assert!(
        printed
            .stdout
            .contains("input-files:  # book/weavon.yaml\n  - book/ch01.md\n  - book/ch02.md"),
        "{}",
        printed.stdout
    );
    let run = work.run(&["--config", "book/weavon.yaml", "--profile", "single"], "");
    assert_eq!(run.stdout, "Second\n");
    let run = work.run(&[&args[..], &["other.md"]].concat(), "");
    assert_eq!((run.stdout.as_str(), run.stderr.as_str()), ("Other\n", ""));
}

#[test]
fn project_chapters_warn_only_when_conversion_would_read_implicit_stdin() {
    let work = Work::new("project-chapters");
    work.write(
        "weavon.yaml",
        "chapters: [ch.md]\nprofiles:\n  text:\n    to: plain\n",
    );
    work.write("ch.md", "Chapter\n");
    work.write("defaults.yaml", "input-files: [ch.md]\n");
    for args in [&[][..], &["--profile", "text"]] {
        let run = work.run(args, "");
        assert_eq!(run.code, 0, "{}", run.stderr);
        for hint in ["chapters", "weavon build", "input-files"] {
            assert!(
                run.stderr.contains(hint),
                "missing {hint} in {:?}",
                run.stderr
            );
        }
    }
    for more in [
        &["ch.md"][..],
        &["-"],
        &["-d", "defaults.yaml"],
        &["--print-config"],
    ] {
        let run = work.run(&[&["--profile", "text"][..], more].concat(), "");
        assert_eq!(run.code, 0, "{}", run.stderr);
        assert_eq!(run.stderr, "");
    }
}

#[test]
fn project_paths_need_trust_and_defaults_only_keys_warn() {
    let work = Work::new("project-trust");
    work.write("weavon.yaml", "input-file: private.md\nepub-cover-image: cover.png\nepub-embed-font: face.ttf\nprofiles:\n  text:\n    to: plain\n    toc-depth: 2\n");
    work.write("private.md", "Private\n");
    let run = work.run(&["--profile", "text"], "Public\n");
    assert_eq!(run.stdout, "Public\n");
    for key in ["input-files", "epub-cover-image", "epub-fonts"] {
        assert!(
            run.stderr
                .contains(&format!("'{key}' needs trust and was skipped")),
            "{}",
            run.stderr
        );
    }
    assert!(
        run.stderr
            .contains("`toc-depth` has no effect in weavon.yaml"),
        "{}",
        run.stderr
    );
    assert!(run.stderr.contains("-d"), "{}", run.stderr);
    let run = work.run(
        &["--sandbox", "--config", "weavon.yaml", "-t", "plain"],
        "Public\n",
    );
    assert_eq!((run.stdout.as_str(), run.stderr.as_str()), ("Public\n", ""));
}

#[test]
fn project_epub_assets_apply_to_book_targets_and_stay_inside_the_project() {
    use weavon_archive::zip::{Archive, ArchiveLimits};

    let work = Work::new("project-book-epub");
    work.write(
        "weavon.yaml",
        "chapters: [ch.md]\ntargets: [epub]\nepub-embed-font: face.ttf\n",
    );
    work.write("ch.md", "# First\n");
    work.write("face.ttf", "font bytes");
    let run = work.run(&["build", "--config", "weavon.yaml"], "");
    assert_eq!(run.code, 0, "{}", run.stderr);
    let bytes = work.read("dist/ch.epub");
    let mut epub = Archive::open(&bytes, ArchiveLimits::default()).expect("read EPUB");
    assert_eq!(
        epub.read("EPUB/fonts/face.ttf").expect("font"),
        Some(b"font bytes".to_vec())
    );
    work.write(
        "weavon.yaml",
        "chapters: [ch.md]\ntargets: [epub]\nepub-cover-image: ../cover.png\n",
    );
    let run = work.run(&["build", "--config", "weavon.yaml"], "");
    assert_ne!(run.code, 0);
    assert!(run.stderr.contains("epub-cover-image"), "{}", run.stderr);
}
