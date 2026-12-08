//! Per-buffer syntax highlighting cache.
//!
//! Tree-sitter is the single highlighting mechanism (docs/decisions.md).
//! The engine drives tree-sitter core directly with deterministic layering
//! (the ready-made highlighter mangles event order across injection layers):
//! captures paint a per-byte canvas parents-before-children, injected
//! languages (markdown fences, inline markdown, make recipes, …) are parsed
//! with included ranges — the content node minus its named children, unless
//! the query says `injection.include-children` — and painted on top, only
//! inside those ranges, innermost last. The canvas is folded into per-line
//! char spans for the renderer.
//!
//! A buffer re-highlights whenever its version changes (checked lazily at
//! render); unregistered languages render in the default color.
//!
//! The same parse yields the buffer's bracket tokens (#124) for `%` and the
//! matched-bracket highlight: every anonymous `()[]{}` token of every layer,
//! plus `<`/`>` where they open and close one node (Rust's generics, HTML's
//! tags) — never an operator, never inside an error node. A byte belongs to
//! its deepest layer, so a macro body re-parsed as Rust owns its brackets.

use std::collections::HashMap;
use std::path::Path;

use ropey::Rope;
use streaming_iterator::StreamingIterator;
use tree_sitter::{Node, Parser, QueryCursor};

use crate::config::languages::{self, LangConfig};
use crate::core::brackets::{Bracket, PAIRS, TEXT_PAIRS};
use crate::core::buffer::Buffer;
use crate::core::text::text_lines;
use crate::editor::BufId;

/// Buffers beyond this size render plain (keeps huge files responsive).
const MAX_HIGHLIGHT_BYTES: usize = 2 * 1024 * 1024;
/// Injection nesting cap (markdown → rust → doc-comment markdown → …).
const MAX_DEPTH: usize = 4;
const UNSTYLED: u16 = u16::MAX;

/// One styled run within a line: char columns `start..end`, theme capture.
pub type LineSpan = (u32, u32, u16);

struct Cached {
    version: u64,
    lines: Vec<Vec<LineSpan>>,
    /// The grammar's bracket tokens, sorted by char offset.
    brackets: Vec<Bracket>,
}

#[derive(Default)]
pub struct Syntax {
    cache: HashMap<BufId, Cached>,
}

impl Syntax {
    /// Refreshes the cache for a buffer if its content changed. Returns
    /// whether highlights exist for it.
    pub fn ensure(&mut self, id: BufId, buffer: &Buffer) -> bool {
        let Some(lang) = detect_lang(buffer) else {
            self.cache.remove(&id);
            return false;
        };
        if let Some(cached) = self.cache.get(&id)
            && cached.version == buffer.version()
        {
            return true;
        }
        let Some((lines, brackets)) = highlight(&buffer.rope, lang) else {
            self.cache.remove(&id);
            return false;
        };
        self.cache.insert(
            id,
            Cached {
                version: buffer.version(),
                lines,
                brackets,
            },
        );
        true
    }

    /// The grammar's bracket tokens for a buffer (#124), sorted by char
    /// offset; `None` when the buffer has no grammar (or is too large to
    /// parse), so the caller matches every bracket character instead.
    pub fn brackets(&self, id: BufId) -> Option<&[Bracket]> {
        self.cache.get(&id).map(|c| c.brackets.as_slice())
    }

    pub fn line_spans(&self, id: BufId, line: usize) -> &[LineSpan] {
        self.cache
            .get(&id)
            .and_then(|c| c.lines.get(line))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub fn has_highlights(&self, id: BufId) -> bool {
        self.cache.contains_key(&id)
    }

    pub fn invalidate(&mut self, id: BufId) {
        self.cache.remove(&id);
    }
}

/// The grammar for a buffer. Most files resolve by extension/name, but
/// `.s`/`.asm` are dialect-ambiguous — a 6502 file and a RISC-V file share
/// the extension — so their grammar comes from the asm modeline (#18), the
/// same declaration the machine lens reads (#45). No modeline (or a
/// non-6502 one) means no asm grammar yet: plain, never mis-colored.
fn detect_lang(buffer: &Buffer) -> Option<&'static str> {
    let path = buffer.path.as_deref()?;
    detect_lang_for(path, buffer.rope.lines().map(|l| l.to_string()).take(5))
}

/// The registry language for a file, given its path and first few lines.
/// Most files resolve by extension, but `.s`/`.asm` are dialect-ambiguous
/// so their grammar comes from the asm modeline (#18) — shared by the live
/// highlighter and the picker preview so both agree.
pub fn detect_lang_for(
    path: &Path,
    first_lines: impl Iterator<Item = String>,
) -> Option<&'static str> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    if matches!(ext.as_deref(), Some("s") | Some("asm")) {
        return match crate::lens::modeline(first_lines) {
            Some(crate::lens::Family::Cmos65c02 | crate::lens::Family::Nmos6502) => Some("asm6502"),
            _ => None,
        };
    }
    languages::detect(Some(path))
}

/// A definition found in a buffer, for the symbol picker (#62).
pub struct Symbol {
    pub name: String,
    /// The query capture that matched: `fn`, `struct`, `enum`, `impl`, …
    pub kind: &'static str,
    pub line: usize,
}

/// Extracts a file's definitions via its grammar's symbols query, ordered by
/// line. Empty when the language has no symbols query (only Rust, for now).
pub fn document_symbols(rope: &Rope, lang: &str) -> Vec<Symbol> {
    let Some(config) = languages::config_for(lang) else {
        return Vec::new();
    };
    let Some(query) = &config.symbols else {
        return Vec::new();
    };
    let source = rope.to_string();
    let mut parser = Parser::new();
    if parser.set_language(&config.language).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(&source, None) else {
        return Vec::new();
    };
    let names = query.capture_names();
    let mut out = Vec::new();
    let mut cursor = QueryCursor::new();
    let mut it = cursor.matches(query, tree.root_node(), source.as_bytes());
    while let Some(m) = it.next() {
        for cap in m.captures() {
            if let Ok(name) = cap.node.utf8_text(source.as_bytes()) {
                out.push(Symbol {
                    name: name.to_string(),
                    kind: names[cap.index as usize],
                    line: cap.node.start_position().row,
                });
            }
        }
    }
    out.sort_by_key(|s| s.line);
    out
}

/// Resolves a syntax text object (#78): the innermost `want` node
/// (`"function"` or `"class"`) enclosing the cursor. Returns a char range
/// `start..end` and whether it is linewise. `around` gives the whole node
/// (linewise); inner gives its body's content, braces and surrounding
/// whitespace trimmed — linewise when it spans lines or sits on lines of its
/// own between the delimiters (vim's rule for `i{`), else charwise. A body
/// is either one `.inner` node (Rust's block) or, for grammars without one,
/// what lies between an `.open` node and a `.close` keyword (SystemVerilog's
/// `…; items endmodule`, #117). `None` when the language has no text-object
/// query or nothing encloses the cursor.
pub fn text_object(
    rope: &Rope,
    lang: &str,
    cursor: crate::core::buffer::Cursor,
    want: &str,
    around: bool,
) -> Option<(usize, usize, bool)> {
    let config = languages::config_for(lang)?;
    let query = config.textobjects.as_ref()?;
    let source = rope.to_string();
    let mut parser = Parser::new();
    parser.set_language(&config.language).ok()?;
    let tree = parser.parse(&source, None)?;
    let cursor_byte = rope.char_to_byte(rope.line_to_char(cursor.line) + cursor.col);

    let names = query.capture_names();
    let around_cap = format!("{want}.around");
    let inner_cap = format!("{want}.inner");
    let open_cap = format!("{want}.open");
    let close_cap = format!("{want}.close");
    let mut best: Option<(usize, usize)> = None; // innermost enclosing @around
    let mut inners: Vec<(usize, usize)> = Vec::new();
    let mut opens: Vec<(usize, usize)> = Vec::new();
    let mut closes: Vec<(usize, usize)> = Vec::new();
    let mut qc = QueryCursor::new();
    let mut it = qc.matches(query, tree.root_node(), source.as_bytes());
    while let Some(m) = it.next() {
        for cap in m.captures() {
            let (s, e) = (cap.node.start_byte(), cap.node.end_byte());
            let name = names[cap.index as usize];
            if name == around_cap {
                if s <= cursor_byte
                    && cursor_byte < e
                    && best.is_none_or(|(bs, be)| e - s < be - bs)
                {
                    best = Some((s, e));
                }
            } else if name == inner_cap {
                inners.push((s, e));
            } else if name == open_cap {
                opens.push((s, e));
            } else if name == close_cap {
                closes.push((s, e));
            }
        }
    }
    let (as_, ae) = best?;
    let (s, e, own_lines) = if around {
        (as_, ae, false)
    } else {
        let within = |&(s, e): &(usize, usize)| s >= as_ && e <= ae;
        // a delimited body: the earliest open and the latest close inside the
        // chosen node bound its items — nested declarations' own delimiters
        // lie strictly between them
        let delimited = match (
            opens.iter().filter(|c| within(c)).map(|&(_, e)| e).min(),
            closes.iter().filter(|c| within(c)).map(|&(s, _)| s).max(),
        ) {
            (Some(o), Some(c)) if o <= c => Some((o, c)),
            _ => None,
        };
        // otherwise the chosen node's own body is the largest inner within
        // its span; either way note which lines the delimiters sit on
        let (bs, be, open_line, close_line) = match delimited {
            Some((o, c)) => (
                o,
                c,
                rope.byte_to_line(o.saturating_sub(1)),
                rope.byte_to_line(c),
            ),
            None => {
                let (bs, be) = inners
                    .into_iter()
                    .filter(|c| within(c))
                    .max_by_key(|&(s, e)| e - s)?;
                (
                    bs,
                    be,
                    rope.byte_to_line(bs),
                    rope.byte_to_line(be.saturating_sub(1)),
                )
            }
        };
        let (s, e) = trim_body(&source, bs, be)?;
        let own_lines =
            open_line < rope.byte_to_line(s) && rope.byte_to_line(e.saturating_sub(1)) < close_line;
        (s, e, own_lines)
    };
    let linewise =
        around || own_lines || rope.byte_to_line(s) != rope.byte_to_line(e.saturating_sub(1));
    Some((rope.byte_to_char(s), rope.byte_to_char(e), linewise))
}

/// Drops a body node's enclosing delimiter and surrounding whitespace, leaving
/// its content (statements) — the inner of a `function`/`class` object.
fn trim_body(source: &str, start: usize, end: usize) -> Option<(usize, usize)> {
    let b = source.as_bytes();
    let mut s = start;
    let mut e = end;
    if s < e && matches!(b[s], b'{' | b'(' | b'[') {
        s += 1;
    }
    if e > s && matches!(b[e - 1], b'}' | b')' | b']') {
        e -= 1;
    }
    while s < e && b[s].is_ascii_whitespace() {
        s += 1;
    }
    while e > s && b[e - 1].is_ascii_whitespace() {
        e -= 1;
    }
    (s < e).then_some((s, e))
}

/// Highlights a standalone snippet (fenced code in previews) into per-line
/// spans, resolving the language through the registry incl. aliases.
pub fn highlight_text(text: &str, lang: &str) -> Vec<Vec<LineSpan>> {
    let line_count = text.split('\n').count();
    let mut lines: Vec<Vec<LineSpan>> = vec![Vec::new(); line_count];
    let Some(config) = languages::config_for(lang) else {
        return lines;
    };
    let mut canvas = vec![UNSTYLED; text.len()];
    let mut owner = vec![0u8; text.len()];
    let mut brackets = Vec::new();
    paint_layer(
        text.as_bytes(),
        config,
        None,
        0,
        &mut canvas,
        &mut owner,
        &mut brackets,
    );
    fold_canvas(text, &canvas, &mut lines);
    lines
}

/// Highlights a whole buffer into per-line spans and collects its bracket
/// tokens. `None` for an oversized buffer (or a language without a
/// configuration): plain rendering and plain bracket matching, never an
/// error.
#[allow(clippy::type_complexity)]
fn highlight(rope: &Rope, lang: &str) -> Option<(Vec<Vec<LineSpan>>, Vec<Bracket>)> {
    if rope.len_bytes() > MAX_HIGHLIGHT_BYTES {
        return None;
    }
    let config = languages::config_for(lang)?;
    let mut lines: Vec<Vec<LineSpan>> = vec![Vec::new(); text_lines(rope)];
    let source = rope.to_string();
    let mut canvas = vec![UNSTYLED; source.len()];
    let mut owner = vec![0u8; source.len()];
    let mut raw = Vec::new();
    paint_layer(
        source.as_bytes(),
        config,
        None,
        0,
        &mut canvas,
        &mut owner,
        &mut raw,
    );
    fold_canvas(&source, &canvas, &mut lines);
    Some((lines, bracket_tokens(rope, &owner, raw)))
}

/// A bracket token as the tree walk finds it: the byte of the bracket
/// character and the layer depth it came from.
struct RawBracket {
    byte: usize,
    pair: u8,
    open: bool,
    depth: u8,
}

/// Folds the layers' raw tokens into the buffer's token stream: a token
/// counts only where its layer is the deepest one covering that byte (the
/// Rust re-parse of a macro body wins over the root's token tree, the inline
/// layer over Markdown's block punctuation), as char offsets, sorted.
fn bracket_tokens(rope: &Rope, owner: &[u8], raw: Vec<RawBracket>) -> Vec<Bracket> {
    let mut out: Vec<Bracket> = raw
        .into_iter()
        .filter(|t| owner.get(t.byte) == Some(&t.depth))
        .map(|t| Bracket {
            at: rope.byte_to_char(t.byte),
            pair: t.pair,
            open: t.open,
        })
        .collect();
    out.sort_by_key(|b| b.at);
    out.dedup_by_key(|b| b.at);
    out
}

/// Which bracket an anonymous token is, `()[]{}` only: the token is the
/// bracket itself, or a glued opener ending in one (SystemVerilog's `'{`,
/// bash's `$(` and `${`). Angle brackets are decided structurally instead.
fn bracket_kind(kind: &str) -> Option<(u8, bool)> {
    let plain = &PAIRS[..TEXT_PAIRS];
    let is_bracket = |c: char| plain.iter().any(|&(o, c2)| c == o || c == c2);
    if kind.chars().filter(|&c| is_bracket(c)).count() != 1 {
        return None;
    }
    let last = kind.chars().last()?;
    if let Some(i) = plain.iter().position(|&(o, _)| o == last) {
        return Some((i as u8, true));
    }
    if kind.chars().count() == 1
        && let Some(i) = plain.iter().position(|&(_, c)| c == last)
    {
        return Some((i as u8, false));
    }
    None
}

/// `<` or `>` as a bare anonymous token: `Some(true)` for the opener.
fn angle(node: Node) -> Option<bool> {
    if node.is_named() || node.is_missing() || node.start_byte() >= node.end_byte() {
        return None;
    }
    match node.kind() {
        "<" => Some(true),
        ">" => Some(false),
        _ => None,
    }
}

/// Walks one layer's tree for bracket tokens: every anonymous `()[]{}`
/// token (missing ones — zero-width error repairs — excluded), and the
/// `<`…`>` that are the first and last child of a named, non-error node.
fn collect_brackets(root: Node, depth: u8, out: &mut Vec<RawBracket>) {
    let mut cur = root.walk();
    loop {
        let node = cur.node();
        if node.is_named() {
            let n = node.child_count();
            if !node.is_error()
                && n >= 2
                && let (Some(first), Some(last)) = (node.child(0), node.child(n - 1))
                && angle(first) == Some(true)
                && angle(last) == Some(false)
            {
                let pair = TEXT_PAIRS as u8;
                for (tok, open) in [(first, true), (last, false)] {
                    out.push(RawBracket {
                        byte: tok.start_byte(),
                        pair,
                        open,
                        depth,
                    });
                }
            }
        } else if !node.is_missing()
            && node.start_byte() < node.end_byte()
            && let Some((pair, open)) = bracket_kind(node.kind())
        {
            // a glued opener's bracket is its last byte (`'{` → the `{`)
            out.push(RawBracket {
                byte: node.end_byte() - 1,
                pair,
                open,
                depth,
            });
        }
        if cur.goto_first_child() {
            continue;
        }
        loop {
            if cur.goto_next_sibling() {
                break;
            }
            if !cur.goto_parent() {
                return;
            }
        }
    }
}

/// Parses (a region of) the source with one language and paints its
/// captures, then recurses into its injections. Along the way it claims the
/// layer's bytes in `owner` (deepest layer wins) and collects the layer's
/// bracket tokens into `brackets`.
fn paint_layer(
    source: &[u8],
    config: &'static LangConfig,
    ranges: Option<&[tree_sitter::Range]>,
    depth: usize,
    canvas: &mut [u16],
    owner: &mut [u8],
    brackets: &mut Vec<RawBracket>,
) {
    if depth >= MAX_DEPTH {
        return;
    }
    let mut parser = Parser::new();
    if parser.set_language(&config.language).is_err() {
        return;
    }
    if let Some(ranges) = ranges
        && parser.set_included_ranges(ranges).is_err()
    {
        return;
    }
    let Some(tree) = parser.parse(source, None) else {
        return;
    };
    if let Some(ranges) = ranges {
        for r in ranges {
            let (s, e) = (r.start_byte.min(owner.len()), r.end_byte.min(owner.len()));
            owner[s..e].fill(depth as u8);
        }
    }
    collect_brackets(tree.root_node(), depth as u8, brackets);

    // captures sorted so parents paint before children (start asc, end desc);
    // later query patterns override earlier ones on identical ranges
    // parents paint before children (start asc, end desc). Identical-range
    // ties: bundled patterns resolve FIRST-wins (the official tree-sitter
    // convention their queries assume — e.g. json keys, python function
    // names), while registry `highlights_extra` patterns always override.
    // "Paints later" = "wins", so the rank orders accordingly.
    let mut paints: Vec<(usize, usize, u16, (u8, usize))> = Vec::new();
    let mut cursor = QueryCursor::new();
    let mut it = cursor.matches(&config.highlights, tree.root_node(), source);
    while let Some(m) = it.next() {
        let rank = if m.pattern_index >= config.extra_pattern_start {
            (1u8, m.pattern_index)
        } else {
            (0u8, config.extra_pattern_start - m.pattern_index)
        };
        for cap in m.captures() {
            if let Some(theme) = config.theme_map[cap.index as usize] {
                let r = cap.node.byte_range();
                if r.start < r.end {
                    paints.push((r.start, r.end, theme, rank));
                }
            }
        }
    }
    paints.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.3.cmp(&b.3))
    });
    let canvas_len = canvas.len();
    for (start, end, theme, _) in paints {
        let end = end.min(canvas_len);
        match ranges {
            None => canvas[start..end].fill(theme),
            // an injected layer paints only inside its own ranges — never over
            // a parent's node that was excluded from it (make's `$@` inside a
            // bash string stays make's)
            Some(ranges) => {
                for r in ranges {
                    let (s, e) = (start.max(r.start_byte), end.min(r.end_byte));
                    if s < e {
                        canvas[s..e].fill(theme);
                    }
                }
            }
        }
    }

    // injections: each match contributes content node(s) + a language name
    let Some(injections) = &config.injections else {
        return;
    };
    let content_idx = injections
        .capture_names()
        .iter()
        .position(|n| *n == "injection.content");
    let language_idx = injections
        .capture_names()
        .iter()
        .position(|n| *n == "injection.language");
    let Some(content_idx) = content_idx else {
        return;
    };

    let mut jobs: Vec<(String, Vec<tree_sitter::Range>)> = Vec::new();
    let mut cursor = QueryCursor::new();
    let mut it = cursor.matches(injections, tree.root_node(), source);
    while let Some(m) = it.next() {
        let settings = injections.property_settings(m.pattern_index);
        // language: #set! injection.language "x", or the captured node's text
        let mut language = settings
            .iter()
            .find(|p| p.key.as_ref() == "injection.language")
            .and_then(|p| p.value.as_ref())
            .map(|v| v.to_string());
        let include_children = settings
            .iter()
            .any(|p| p.key.as_ref() == "injection.include-children");
        let mut ranges: Vec<tree_sitter::Range> = Vec::new();
        for cap in m.captures() {
            if Some(cap.index as usize) == language_idx {
                language = cap
                    .node
                    .utf8_text(source)
                    .ok()
                    .map(|s| s.trim().to_string());
            } else if cap.index as usize == content_idx {
                content_ranges(cap.node, include_children, &mut ranges);
            }
        }
        // nothing left (a recipe line that is one `$(MAKE)`): nothing to
        // inject — an empty range list would mean "the whole document"
        if let Some(language) = language
            && !ranges.is_empty()
        {
            jobs.push((language, ranges));
        }
    }
    for (language, ranges) in jobs {
        if let Some(inner) = languages::config_for(&language) {
            paint_layer(
                source,
                inner,
                Some(&ranges),
                depth + 1,
                canvas,
                owner,
                brackets,
            );
        }
    }
}

/// The byte ranges an injection covers: the content node whole when the
/// pattern sets `injection.include-children` (Rust's macro token trees);
/// otherwise — the default, nvim's semantics the queries are written for —
/// the node minus its named children: make's `$(CC)` inside a recipe line
/// stays make's, a blockquote's `> ` prefixes stay markdown's.
fn content_ranges(node: Node, include_children: bool, out: &mut Vec<tree_sitter::Range>) {
    if include_children || node.named_child_count() == 0 {
        out.push(node.range());
        return;
    }
    let (mut from, mut from_point) = (node.start_byte(), node.start_position());
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if child.start_byte() > from {
            out.push(tree_sitter::Range {
                start_byte: from,
                end_byte: child.start_byte(),
                start_point: from_point,
                end_point: child.start_position(),
            });
        }
        (from, from_point) = (child.end_byte(), child.end_position());
    }
    if node.end_byte() > from {
        out.push(tree_sitter::Range {
            start_byte: from,
            end_byte: node.end_byte(),
            start_point: from_point,
            end_point: node.end_position(),
        });
    }
}

/// Converts the per-byte canvas into per-line char spans, merging runs.
fn fold_canvas(source: &str, canvas: &[u16], lines: &mut [Vec<LineSpan>]) {
    let bytes = source.as_bytes();
    let mut byte = 0usize;
    let mut line = 0usize;
    let mut col = 0u32;
    let mut run_start = 0u32;
    let mut run_style = UNSTYLED;

    let flush = |lines: &mut [Vec<LineSpan>], line: usize, start: u32, end: u32, style: u16| {
        if style != UNSTYLED
            && end > start
            && let Some(spans) = lines.get_mut(line)
        {
            spans.push((start, end, style));
        }
    };

    while byte < bytes.len() {
        if bytes[byte] == b'\n' {
            flush(lines, line, run_start, col, run_style);
            line += 1;
            col = 0;
            run_start = 0;
            run_style = UNSTYLED;
            byte += 1;
            continue;
        }
        let style = canvas[byte];
        if style != run_style {
            flush(lines, line, run_start, col, run_style);
            run_start = col;
            run_style = style;
        }
        let len = match bytes[byte] {
            0x00..=0x7F => 1,
            0xC0..=0xDF => 2,
            0xE0..=0xEF => 3,
            _ => 4,
        };
        byte += len;
        col += 1;
    }
    flush(lines, line, run_start, col, run_style);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bracket tokens of `src` drawn in place: a bracket character where
    /// the grammar says there is a bracket token, a space elsewhere.
    fn picture(lang: &str, src: &str) -> String {
        let rope = Rope::from_str(src);
        let (_, brackets) = highlight(&rope, lang).expect("highlighted");
        let mut out: Vec<char> = src
            .chars()
            .map(|c| if c == '\n' { '\n' } else { ' ' })
            .collect();
        for b in brackets {
            let (open, close) = PAIRS[b.pair as usize];
            assert_eq!(out[b.at], ' ', "two tokens at {}", b.at);
            out[b.at] = if b.open { open } else { close };
        }
        out.into_iter().collect()
    }

    fn assert_picture(lang: &str, src: &str, want: &str) {
        let got = picture(lang, src);
        for (n, (g, w)) in got.lines().zip(want.lines()).enumerate() {
            assert_eq!(g.trim_end(), w.trim_end(), "line {n} of:\n{src}");
        }
        assert_eq!(got.lines().count(), want.lines().count());
    }

    #[test]
    fn rust_generics_are_brackets_and_comparisons_are_not() {
        assert_picture(
            "rust",
            "fn f(v: Vec<Vec<u8>>) -> bool { v.len() < 3 && 4 > 2 }\n",
            "    (      <   <  >>)         {      ()              }\n",
        );
    }

    #[test]
    fn brackets_in_strings_and_comments_are_text_and_a_macro_body_is_counted_once() {
        assert_picture(
            "rust",
            "fn f() {\n    let s = \"(\"; // (\n    println!(\"(\", (1));\n}\n",
            "    () {\n\n            (     ( ))\n}\n",
        );
    }

    #[test]
    fn markdown_prose_and_links_have_brackets_and_a_fence_speaks_its_language() {
        assert_picture(
            "markdown",
            "A [l](u) (aside) a < b > c.\n\n```rust\nlet v: Vec<u8> = f(1);\n```\n",
            "  [ ]( ) (     )           \n\n\n          <  >    ( )\n\n",
        );
    }

    #[test]
    fn systemverilog_glued_openers_count_as_their_bracket() {
        assert_picture(
            "systemverilog",
            "module m #(parameter W = 8) (input logic [W-1:0] a);\n  assign b = a < 2 ? '{1, 2} : {a[0], a[1]};\nendmodule\n",
            "          (               ) (            [     ]  )\n                      {    }   { [ ]   [ ]}\n\n",
        );
    }

    #[test]
    fn html_tags_pair_their_angles() {
        assert_picture(
            "html",
            "<div class=\"a\"><br/>hi</div>\n",
            "<             >              \n",
        );
    }

    #[test]
    fn an_oversized_buffer_has_no_grammar_tokens() {
        let rope = Rope::from_str(&"(".repeat(MAX_HIGHLIGHT_BYTES + 1));
        assert!(highlight(&rope, "rust").is_none());
    }
}
