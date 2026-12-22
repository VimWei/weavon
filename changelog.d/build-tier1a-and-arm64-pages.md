### Changed

- The released programs are smaller. The build makes the standard library again without the code for stack traces. An internal error still prints its message and gives exit code 62, but it names no source line, and `RUST_BACKTRACE` prints no stack.

### Fixed

- Start the static Linux arm64 program on a system with memory pages of 64 KiB.
- Build the `dist` profile in the Homebrew formula that compiles from source.
