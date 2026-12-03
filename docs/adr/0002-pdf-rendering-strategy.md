# ADR 0002: PDF rendering strategy

Status: Accepted (conditional). The build and deny checks pass. A runtime render test is still open.

## Context
The 2D takeoff needs PDF parsing and page rendering in the browser (spec §9, §16). PDF.js is Apache-2.0 and is ruled out as a dependency of this project. The options are the `tpt-pdf` family from `tpt-solutions/tpt-pdf` (MIT OR Apache-2.0) or a custom canvas renderer. `pdfium-render` is kept as a fallback for PDF variants that `tpt-pdf` cannot handle.

## Decision
1. Parse with `tpt-pdf-core` and render with `tpt-pdf-render` compiled to `wasm32-unknown-unknown`. This is the path, once the spike passes.
2. Fall back to a custom canvas renderer if the spike fails. Do not use PDF.js.
3. Keep `pdfium-render` (MIT) as the fallback for PDFs that `tpt-pdf` cannot handle. The decision on that is recorded in a later ADR.

Spike status, from the tpt-pdf review in todo.md:
- `tpt-pdf-render` compiles for `wasm32` (`cargo check`). Passed.
- `tpt-pdf-core`, `-intelligence`, `-render`, `-generation` and `-capi` pass `cargo deny check licenses bans` under the spec §5 policy after the fixes in ADR 0009.
- `lopdf` 0.33 has advisory RUSTSEC-2026-0187 (unbounded recursion in `Document::load*`). It must move to 0.42 or later, or carry a depth-capped fork, before any PDF input is parsed. This is a blocker for Phase 4.
- Not yet tested: page rendering at runtime in the browser.

## Consequences
- The 2D pipeline depends on an upstream we do not yet own. See [ADR 0009](0009-tpt-pdf-adoption.md).
- No PDF parse runs until the lopdf advisory is fixed. Phase 4 parse code is gated on that.
