### Added

- In native mode, `weavon` gives the warning `W_MIXED_INPUT_FORMATS` when no `-f` names the input format and the extensions of the input files name different formats, for example `notes.md extra.html`. Weavon reads each file in the format of the first known extension, as before. The help names `-f FORMAT` and `weavon build`. Compat mode does not change.
