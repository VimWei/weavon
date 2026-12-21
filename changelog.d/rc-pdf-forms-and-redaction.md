### Fixed

- `weavon pdf fill --flatten` writes a new file, so the old field values and the earlier revisions are not in the output.
- A merge gives a form field whose name an earlier file has the next free name, such as `client_2`. A fill refuses a name that more than one field has.
- `weavon pdf redact` and `weavon pdf verify-redaction` check font programs and filtered inline images for a term, and limit the decoded bytes and the nested form runs of one file.
- `weavon redact` of a PDF to a PDF keeps the pages, the images and the form fields, and removes the matched text in place.
- The PDF reader reads the values that visible form widgets show, and the text of a font with a predefined Unicode CMap such as `UniGB-UCS2-H`.
- A box with a CSS page name starts on a new page with the named size, and the next content after the box goes back to the earlier page name.
