# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

Unei is a bespoke, personal vim-like terminal editor written in Rust (Ratatui as renderer). It is intentionally opinionated and zero-config: a monolith with no plugins and no external configuration. Work is ticket-driven: one GitHub issue → one branch → one PR.

## Architecture

The crate is a library (headless, fully testable editor core) plus a thin binary (`src/main.rs`, terminal event loop):

- `config/` — ALL configuration, compiled in: options (`OPTIONS`), the key→command tables (`keymap.rs` — the IJKL layout lives here), the keyboard layouts (`keyboard.rs` — commands are read by physical key, Colemak→QWERTY, in `Editor::handle_key`; typing is never translated; `Space k …` switches), chrome palette, capture→style theme (`theme.rs`), and the tree-sitter grammar registry (`languages.rs` — add a language here + a Cargo dep; when a grammar crate can't be linked — it pins another `tree-sitter` — vendor its generated C under `grammars/<name>/` and compile it in `build.rs`, as asm6502 and lpf (ours, generated from their `grammar.js`), just and systemverilog (upstream's) do; a language written with hard tabs says so there — `hard_tabs`, Makefiles), and the language-server table (`servers.rs` — which server serves a language, its command, root rule and init options; a new server is one entry). Behavior changes happen here first.
- `syntax.rs` — per-buffer highlight cache driving tree-sitter core directly (deterministic injection layering; see docs/decisions.md). An injection covers the content node minus its named children unless the query sets `injection.include-children` (nvim's semantics), and paints only inside its ranges. Version-checked full reparse, lazily at render; the same parse yields the buffer's bracket tokens (every `()[]{}` token; `<>` only where they open and close one node) for `%` and the matched-bracket highlight.
- `preview/` — window projections (`gp`): `markdown.rs` renders a buffer as the reader sees it, `rust.rs` as the compiler sees it (rust-analyzer's hints and diagnostics written into the text), `csv.rs` as the spreadsheet shows it (an aligned grid, header pinned, scrolled by column). `projection_for` in `mod.rs` is the one place deciding what `gp` does for a path. Each is a pure function of (buffer, inputs, width) → styled lines + a LineMap back to source; the editor caches per buffer and re-derives lazily at render.
- `core/` — buffer (ropey rope + snapshot undo + newline invariant), grapheme/width-aware text helpers, motion resolution (`motion.rs` returns target + linewise/inclusive/exclusive kind), shared command enums, bracket matching (`brackets.rs`: one token stream for `%` and the highlight — the grammar's tokens, or every bracket character when there is no grammar).
- `editor/` — the modal state machine: `Editor::handle_key` consumes `Key`s with no terminal coupling; `normal.rs` (operators, pending state, registers incl. blockwise, dot-repeat, visual mode), `insert.rs`, `cmdline.rs`, `file_picker.rs` (the one overlay list: files, buffers, symbols, grep, location lists — and the one file-opening mechanism), `windows.rs` (split tree + geometry); buffers AND windows use the same checkout model (the focused window's buffer and view state live in flat `Editor` fields, everything else is parked — see docs/decisions.md); `testing.rs` feeds key specs like `"cwfoo<Esc>"` for tests.
- `launch.rs` — CLI working-folder rules (ticket #3): dir arg → root + picker; file arg → parent is root.
- `format.rs` — treefmt-on-save (write → format → reload as one undo step); no treefmt.toml found → silently skipped.
- `lsp/` — hand-rolled generic LSP client (reader thread + channel, utf-8 positions = byte columns), one instance per server in `config/servers.rs` (rust-analyzer, slang-server); a request goes out only when `initialize` advertised its provider, because a server may never answer a method it doesn't know. `editor/analyzer.rs` is the glue (byte↔char conversion lives ONLY there; clients are routed by the file's language). Main loop polls at 30ms for server messages.
- `term.rs` also hosts the custom ratatui backend: RAPID_BLINK/SLOW_BLINK modifier bits are repurposed as red-straight/yellow-curly diagnostic underlines (Kitty SGR 4:3 + 58); it never emits a control byte inside a cell (a CR there moves the terminal cursor — the source view shows control characters as `␍`-style pictures via `core::text::visible`).
- `ui/` — Ratatui rendering only; reads editor state, never mutates semantics.
- `term.rs` — terminal lifecycle (raw mode, Kitty keyboard protocol — or xterm's modifyOtherKeys mode 1 where the kitty flags are not taken, i.e. under tmux, which otherwise never relays `Ctrl+;`; panic-safe restore).

Tests live in module `#[cfg(test)]` blocks and `tests/editing.rs` (golf-style: buffer + keys → expected buffer). Every behavior change should come with golf tests; remember the IJKL layout when writing key specs.

Design decisions that interpret the rules (tree-sitter-only highlighting, buffer newline invariant, keymap-as-data, snapshot undo) are logged in `docs/decisions.md` — append new ones there.

## Authoritative rules

`docs/rules.md` is the project constitution. Read it before making design decisions. **Agents must not modify `docs/rules.md` except in a dedicated, rules-only PR.**

Key constraints from it:

- **Zero-config, zero-plugin monolith.** All behavior is embedded in source; changes require recompilation. Minimal configurability (e.g. key mappings) lives in Rust files under a `config` module. When in doubt, skip configurability entirely.
- **Single way of doing things.** One mechanism per feature, no fallbacks — e.g. exactly one text-coloring method (not built-in + TreeSitter + LSP), one search/replace (standard regexp-based only).
- **Formatting is external.** Formatters run as external tools on save only; the editor just follows current indentation.
- **Kitty terminal is assumed.** Use Kitty extensions (e.g. curly underlines), unicode, and nerd fonts freely. No terminal integration in the other direction: no terminal buffer, no running system commands from the editor.
- **Deliberately excluded features** (do not add): plugins, scripting language, help files, file browser, macro recording, local leader, mouse support, relative line numbers, tabs (tbd).
- **Non-standard navigation keys**: IJKL instead of HJKL (I = up, K = down, J = left, L = right); H enters insert mode (Shift+H inserts at line start). This applies everywhere navigation keys appear, e.g. `Ctrl+w+i` moves to the panel above.

## Development environment

The toolchain comes from the Nix flake (direnv auto-loads it via `.envrc`; otherwise run `nix develop`). It provides `rustc`, `cargo`, `clippy`, `rustfmt`, `rust-analyzer`, and `cargo-mutants`.

Standard Cargo workflow:

- Build: `cargo build`
- Run: `cargo run`
- Test all: `cargo test`
- Test one: `cargo test <test_name>`
- Lint: `cargo clippy`
- Format: `cargo fmt`
- Mutation testing: `cargo mutants` (output in `mutants.out*/`, gitignored)
- Parse tree of a file through the grammar registry (field names, anonymous nodes, timings, error count — what a query needs to see): `cargo run --release --example parse_tree -- <file> [depth]`
- Hot-path timings: `cargo run --release --example perf_probe` (min of a few runs; compare before/after — measure before touching the build profile or a hot path, see docs/decisions.md under ticket #90)
