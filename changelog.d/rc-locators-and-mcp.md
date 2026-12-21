### Fixed

- A locator takes `SHEET/CELL` for one cell, such as `book.xlsx#Data/B2`, in `weavon read`, MCP `read`, the VS Code extension and the Neovim plugin.
- `weavon extract --stream` gives a running header or footer the page locator `SOURCE#pN` and counts the body blocks as `weavon read` does, so `weavon read` opens each locator.
- A stamp of `weavon pdf stamp` and other `/Artifact` content is a running header or footer in `weavon extract --stream`, and does not move the locators of the body blocks.
- `weavon extract --stream` keeps a heading at the top of a page out of the running headers.
- MCP `find` searches PDF, XLSX, ODS, PPTX and EPUB files, and lists each file that it could not search in `skipped`.
- MCP `edit` keeps the old file as an undo copy when it replaces a file in place, and gives its path in `undo_path`.
- `weavon read` and MCP `read` give the warning `W_PDF_PAGE_TRUNCATED` when the PDF reader cuts a font CMap or a page. MCP `read` gives it in `warnings`.
