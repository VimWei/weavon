### Fixed

- `weavon build` without book chapters reads the `bibliography`, `csl` and `citation-abbreviations` files of the front matter only from the project, the input folders, the `--resource-path` folders and the data folders, also with `--sandbox`. A path with `../`, an absolute path, or a link out of these folders now stops the file with an error. The files of `--bibliography`, `--csl`, `--citation-abbreviations` and `-M` stay readable.
