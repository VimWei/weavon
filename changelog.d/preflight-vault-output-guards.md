### Fixed

- `weavon check --preflight --overlay` and `weavon FILE -o OUT.png` write each PNG file and each `.png.json` file only to a new file or a regular file. They stop with exit code 6 before they write a file or make a folder when an output is a FIFO, a folder, a symbolic link, or a path through a symbolically linked folder. They check the files of all pages first, so a refused page leaves no file of another page.
