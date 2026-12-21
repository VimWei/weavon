### Fixed

- The PDF reader gives one `W_PDF_PAGE_TRUNCATED` warning when a font CMap has more entries or text than the reader work limit. Before, the reader dropped the entries after the limit with no warning, so text could be missing with no notice.
