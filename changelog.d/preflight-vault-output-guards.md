### Fixed

- `weavon check --preflight --overlay` and `weavon FILE -o OUT.png` write each PNG file and each `.png.json` file only to a new file or a regular file. They stop with exit code 6 before they write a file or make a folder when an output is a FIFO, a folder, a symbolic link, or a path through a symbolically linked folder. They check the files of all pages first, so a refused page leaves no file of another page.
- `weavon build --to vault` stops with exit code 6 before it reads the documents when `--output-dir` is empty, a file, or a symbolic link, or when the `docs` or `data/s` folder of the vault is a symbolic link. A linked `docs` folder can no longer make the build remove files outside the vault.
