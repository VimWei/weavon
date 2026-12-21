### Added

- `weavon pdf info` shows the Title, Author, Subject, Keywords, Creator and Producer of the document information.
- `weavon inspect` and `weavon extract` read ODS spreadsheets.

### Fixed

- `weavon read`, `inspect`, `index`, `grep`, `mcp` and a conversion read scanned PDF pages with the installed OCR pack, as `weavon extract` does.
- `weavon check` runs the prompt injection check by default, `--checks all` selects each check, and the evidence bundle names the checks and the Weavon version.
- The prompt injection check finds an override in letters that spaces, line breaks or emphasis split, and in PDF text that the page draws from right to left.
- `weavon extract --envelope` and `weavon chunk --envelope` keep JSON and JSON Lines output valid.
- An HTML book copies the project images into the output folder.
- `weavon read` reads a file with `#` in its name, and `weavon inspect --json` lists only the addresses that `weavon read` opens.
- The native DOCX reader refuses a ZIP entry name that is not a relative path in the package.
- `weavon edit fill` names the item of the fill data that is not an object, such as `tags[0]`.
- `weavon setup plugin list` shows the installed plugins when the build has no pack address or `WEAVON_OFFLINE` is set, and `weavon setup` suggests `weavon setup ocr --from DIR` in such a build.
- The help of `weavon mcp` and the hint of `W_MIXED_INPUT_FORMATS` name the correct commands.
