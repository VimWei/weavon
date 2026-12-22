### Fixed

- `weavon mcp` refuses an edit in place when a different program saves the file while Weavon writes the undo copy, and keeps that save.
- An edit in place in `weavon mcp` syncs the folder after it writes the undo copy and after it replaces the file, so the undo copy and the edit stay after a power cut.
