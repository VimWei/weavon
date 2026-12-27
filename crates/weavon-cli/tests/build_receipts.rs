//! Folder builds keep the same files and diagnostics across edits and retries.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

struct Work(PathBuf);

impl Work {
    fn new() -> std::io::Result<Self> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "weavon-receipts-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root)?;
        fs::create_dir(root.join("docs"))?;
        Ok(Self(root))
    }

    fn write(&self, file: &str, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
        fs::write(self.0.join(file), bytes)
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_weavon"));
        cmd.current_dir(&self.0)
            .args(args)
            .env("HOME", self.0.join(".home"))
            .env("XDG_STATE_HOME", self.0.join(".state"))
            .env("SOURCE_DATE_EPOCH", "1700000000")
            .env_remove("WEAVON_COMPAT")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd
    }

    fn run(&self, args: &[&str], code: i32) -> std::io::Result<Output> {
        let out = self.command(args).output()?;
        assert_eq!(out.status.code(), Some(code), "{args:?} {out:?}");
        Ok(out)
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn skewed_jobs_keep_the_discovery_order_of_indexes_and_errors() -> Result {
    let work = Work::new()?;
    for (name, size) in [("a", 1), ("b", 800), ("c", 40), ("d", 800)] {
        work.write(
            &format!("docs/{name}.md"),
            format!("# {name}\n\n{}", "test ".repeat(size)),
        )?;
    }
    let mut first = None;
    for jobs in ["1", "4", "2"] {
        work.run(&["build", "docs", "--emit-llms-txt", "--jobs", jobs], 0)?;
        let index = fs::read_to_string(work.0.join("dist/llms.txt"))?;
        let full = fs::read(work.0.join("dist/llms-full.txt"))?;
        let errors = work.run(
            &[
                "build",
                "docs",
                "-f",
                "json",
                "--jobs",
                jobs,
                "--keep-going",
            ],
            1,
        )?;
        let message = String::from_utf8(errors.stderr)?;
        for (text, suffix) in [(&index, ".html"), (&message, ".md")] {
            let mut rest = text.as_str();
            for name in ["a", "b", "c", "d"] {
                rest = rest
                    .split_once(&format!("{name}{suffix}"))
                    .ok_or(text.clone())?
                    .1;
            }
        }
        let snapshot = (
            index,
            full,
            message
                .split("Converted ")
                .next()
                .unwrap_or_default()
                .to_owned(),
        );
        assert_eq!(&snapshot, first.get_or_insert_with(|| snapshot.clone()));
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_full_stdout_fails_the_process() -> Result {
    let work = Work::new()?;
    work.write("docs/a.md", "# output\n")?;
    let full = std::path::Path::new("/dev/full");
    if full.try_exists()? {
        let run = work
            .command(&["docs/a.md", "-t", "html"])
            .stdout(fs::OpenOptions::new().write(true).open(full)?)
            .output()?;
        assert_eq!(run.status.code(), Some(1), "{run:?}");
        let error = String::from_utf8(run.stderr)?;
        assert!(error.contains("<stdout>"), "{error}");
        assert!(
            error.contains(&std::io::Error::from(nix::errno::Errno::ENOSPC).to_string()),
            "{error}"
        );
    }
    Ok(())
}

#[cfg(debug_assertions)]
#[test]
fn simultaneous_retries_clear_the_stopped_builds_staging_files() -> Result {
    let work = Work::new()?;
    fs::create_dir(work.0.join("docs/sub"))?;
    work.write("docs/sub/a.md", "# first\n")?;
    work.write("docs/b.md", "# second\n")?;
    let args = ["build", "docs", "--jobs", "2"];
    for point in [
        "WEAVON_TEST_STOP_BEFORE_RENAME",
        "WEAVON_TEST_STOP_BEFORE_HASH_LINE",
        "WEAVON_TEST_STOP_BEFORE_RECORD",
    ] {
        work.write("docs/sub/a.md", format!("# {point}\n"))?;
        let stopped = work.command(&args).env(point, "1").output()?;
        assert_eq!(stopped.status.code(), Some(70), "{stopped:?}");
        assert!(work.0.join("dist/.weavon-generated.pending").exists());
        let first = work.command(&args).spawn()?;
        let second = work.command(&args).spawn()?;
        for child in [first, second] {
            let run = child.wait_with_output()?;
            assert!(run.status.success(), "{run:?}");
        }
        assert!(fs::read_to_string(work.0.join("dist/sub/a.html"))?.contains(point));
        let mut dirs = vec![work.0.join("dist"), work.0.join(".weavon-cache")];
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(dir)? {
                let path = entry?.path();
                if path.is_dir() {
                    dirs.push(path);
                } else {
                    assert!(
                        matches!(
                            path.extension().and_then(|ext| ext.to_str()),
                            Some("html" | "wvc")
                        ) || path.ends_with(".weavon-generated")
                            || path.ends_with(".weavon-output"),
                        "{path:?}"
                    );
                }
            }
        }
    }
    Ok(())
}
