# 0009. Scope guard

Status. Accepted. Recorded on 2026-12-09, amended on 2026-12-25. The list of products does not depend on another record. The interfaces that it names as examples come from 0001, 0002, 0004 and 0013.

## Context

Weavon reads, converts, checks and changes documents. Many requests ask for a larger product around those jobs. Each such product brings its own large code base, its own dependencies and its own security risks. A clear list of what Weavon does not build lets a contributor and a reviewer close such a request with one link.

## Decision

Weavon does not build these products.

1. A WYSIWYG editor (an editor that shows the document as it prints while the user types).
2. An embedded JavaScript browser engine.
3. A framework that trains or fine-tunes machine learning models.
4. Cloud large language models (LLMs), embedded LLMs, embedding models, or generative prose rewriting.
5. Chat with your documents.
6. A document management system.
7. A hosted e-signature service.
8. A Turing-complete layout language (a layout language in which a document can run any program).

A request for one of these products gets a reply with a link to this record. Weavon can give such a product an interface instead, for example a command of [0001](0001-commands.md), a hook of [0004](0004-seams.md), or the chunks of [0002](0002-locators.md).

### Optional offline perception packs

Amended on 2026-12-25. Weavon allows optional, offline, user-installed, SHA-256-verified deterministic perception packs for bounded document perception tasks that rule-based geometry alone cannot finish reliably. Permitted examples are fixed-architecture vision and layout packs such as `FFDetr` ONNX for flat-form widget detection and visual math optical character recognition (math-OCR) for scanned or dead STEM PDFs.

Every perception pack must satisfy all five rules.

1. **Never bundled in the core binary.** The pack lives outside the `weavon` binary as an optional pack under [0004](0004-seams.md) and [0013](0013-pack-signatures.md). A user installs it explicitly, and the core binary keeps its size budget in `spec/size-budgets.json`.
2. **Offline and integrity-verified.** Weavon verifies each pack file against its pinned SHA-256 digest and pack signature under [0013](0013-pack-signatures.md) before loading it. Execution makes zero network calls and produces deterministic output for the same input.
3. **Bounded fixed-architecture perception only.** A pack emits structured coordinates, widget classifications, or formula markup from page images or layout regions. Cloud LLMs, chat interfaces, generative prose rewriting, and model training remain strictly out of scope.
4. **Never alters text silently.** Perception output feeds explicit structured diagnostics, coordinates, or verified resolution steps and never rewrites document text without explicit user or caller action. `FFDetr` may suggest blanks on flat PDFs only for interactive review. Weavon must never fill these blanks unattended.
5. **Isolated and resource-bounded.** Execution runs outside the core binary's address space, through an executable pack or typed hook under [0004](0004-seams.md) and [0013](0013-pack-signatures.md), and obeys `Context::limits`.

## Reasons

- Each item is a product of its own size, and other projects build it.
- An embedded browser engine or a Turing-complete layout language would run untrusted programs inside a converter. A document converter must stop at its limits on each input.
- Embedded model calls and chat need network access, keys and a model provider. A conversion must give the same output with no network.
- Bounded offline perception packs follow the same executable-pack design as the offline OCR pack of [0013](0013-pack-signatures.md). Placing `FFDetr` ONNX flat-form widget detection or visual math-OCR in an optional, SHA-256-verified pack keeps the core binary small, offline, and deterministic, and it closes perception gaps on flat forms and scanned STEM PDFs.
- A hosted service needs servers, accounts and storage. Weavon is a program and a library.
- Weavon serves these products better as a dependency. Its locators, chunks, structured output and signatures are the inputs that such products need.

## Rejected options

- **Decide each request on its own.** Each discussion would start again, and the decisions could differ.
- **Build a small version of each product.** A small version of an editor or a chat tool still brings its dependencies and its risks into Weavon.
- **Optional features behind Cargo features.** The code would still need tests, reviews and security fixes in this repository.
- **Bundling perception weights inside the core binary.** Even a small ONNX model would break the binary size budgets of `spec/size-budgets.json` for users who never inspect flat forms or scanned STEM PDFs.
- **Allowing generative prose rewriting or cloud LLMs through perception packs.** Generative models rewrite meaning silently and break offline determinism, so perception packs remain strictly limited to bounded coordinate, widget, and formula recognition.
