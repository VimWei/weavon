### Added

- `CosLimits::max_form_glyphs` of `weavon-cos` caps the glyphs that the form XObjects of one page show in a redaction or its check (default 65,536).

### Fixed

- `weavon pdf redact` and `weavon pdf verify-redaction` count each draw of a form and the glyphs of each form run against the limits, so forms that draw each other many times stop with a limit error and use little memory.
- `weavon pdf redact` and `weavon pdf verify-redaction` count decoded inline images against `max_total_decoded_len`.
- `weavon pdf redact` keeps the font program of a font with a direct `/FontDescriptor`, and says that it could not read or change a stream when it stops.
- `weavon redact` finds a `%PDF-` header that does not start the file, so a PDF with a line break before the header keeps its form fields.
- `weavon redact` names `weavon pdf repair` when a PDF has damaged cross-reference data, and writes nothing.
- `weavon build` copies only image, audio and video files into HTML output, and a folder build no longer copies files of the working folder.
- `weavon build` without `weavon.yaml`, and a conversion with `--output-dir`, embed only files of the input folders, of the `--resource-path` folders, and of the options that name a file. They no longer embed files of the working folder or follow links out of these folders.
- MCP `find` searches the text that `read` gives, with a tab between table cells and a line break between paragraphs, and its `text` shows the part of a long block around the match.
- MCP `edit` refuses a symbolic link or other file that is not a regular file at the path of the undo copy.
- The prompt injection check finds an override in letters that mixed gaps, hyphens, dots or single spaces split, and in two or three letters on each line.
- `weavon check --checks all` prints `No findings (checked: ...)` after the loss report.
- A ZIP entry name with a NUL byte counts as unsafe.
