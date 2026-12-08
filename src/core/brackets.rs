//! Bracket pairs for `%` and the matched-bracket highlight (ticket #124).
//!
//! One matcher, one token stream, two sources. A buffer with a grammar lends
//! its bracket *tokens*, collected by `syntax` from the same parse that
//! highlights it: a `(` inside a string or a comment is not one, Rust's
//! `<…>` generics are, `a < b` is not. A buffer without a grammar has no
//! strings or comments to skip, so every `()[]{}` character is a token.
//! Matching is vim's: same-type nesting outward from the token.

use std::ops::Range;

use ropey::Rope;

use crate::core::buffer::Cursor;

/// Opener/closer pairs; a token's `pair` indexes this table. Angle brackets
/// exist only as grammar tokens — a plain `<` is as likely "less than".
pub const PAIRS: [(char, char); 4] = [('(', ')'), ('[', ']'), ('{', '}'), ('<', '>')];
/// How many of `PAIRS` the text source recognises: `()[]{}`.
pub const TEXT_PAIRS: usize = 3;

/// One bracket token: the char offset of the bracket character itself, its
/// pair, and which side it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bracket {
    pub at: usize,
    pub pair: u8,
    pub open: bool,
}

/// The bracket tokens of a buffer.
pub enum Tokens<'a> {
    /// The grammar's bracket tokens, sorted by offset.
    Grammar(&'a [Bracket]),
    /// No grammar: every `()[]{}` character of the text.
    Text(&'a Rope),
}

impl Tokens<'_> {
    /// The token whose bracket character sits at `pos`.
    pub fn at(&self, pos: usize) -> Option<Bracket> {
        match self {
            Tokens::Grammar(all) => all
                .binary_search_by_key(&pos, |b| b.at)
                .ok()
                .map(|i| all[i]),
            Tokens::Text(rope) => {
                (pos < rope.len_chars()).then(|| text_token(rope.char(pos), pos))?
            }
        }
    }

    /// The first token within a char range (`%`'s seek along the line).
    pub fn first_in(&self, range: Range<usize>) -> Option<Bracket> {
        match self {
            Tokens::Grammar(all) => {
                let i = all.partition_point(|b| b.at < range.start);
                all.get(i).copied().filter(|b| b.at < range.end)
            }
            Tokens::Text(rope) => {
                let start = range.start.min(rope.len_chars());
                let end = range.end.min(rope.len_chars());
                rope.chars_at(start)
                    .take(end.saturating_sub(start))
                    .enumerate()
                    .find_map(|(k, c)| text_token(c, start + k))
            }
        }
    }

    /// The partner of a token: same-type nesting outward from it. None when
    /// the bracket is unbalanced.
    pub fn partner(&self, b: Bracket) -> Option<usize> {
        match self {
            Tokens::Grammar(all) => {
                let i = all.binary_search_by_key(&b.at, |t| t.at).ok()?;
                let same = |t: &Bracket| t.pair == b.pair;
                if b.open {
                    nest(all[i + 1..].iter().copied().filter(same), true)
                } else {
                    nest(all[..i].iter().rev().copied().filter(same), false)
                }
            }
            Tokens::Text(rope) => {
                if b.open {
                    let after = rope
                        .chars_at(b.at + 1)
                        .enumerate()
                        .filter_map(|(k, c)| text_token(c, b.at + 1 + k));
                    nest(after.filter(|t| t.pair == b.pair), true)
                } else {
                    let before = rope
                        .chars_at(b.at)
                        .reversed()
                        .enumerate()
                        .filter_map(|(k, c)| text_token(c, b.at - 1 - k));
                    nest(before.filter(|t| t.pair == b.pair), false)
                }
            }
        }
    }
}

/// Walks same-pair tokens away from an opener (`forward`) or back from a
/// closer, counting nesting; the first token that closes depth 0 is the
/// partner.
fn nest(stream: impl Iterator<Item = Bracket>, forward: bool) -> Option<usize> {
    let mut depth = 0usize;
    for t in stream {
        if t.open == forward {
            depth += 1;
        } else if depth == 0 {
            return Some(t.at);
        } else {
            depth -= 1;
        }
    }
    None
}

/// A plain character as a token — the text source's `()[]{}`.
fn text_token(c: char, at: usize) -> Option<Bracket> {
    PAIRS[..TEXT_PAIRS]
        .iter()
        .enumerate()
        .find_map(|(i, &(open, close))| {
            let pair = i as u8;
            if c == open {
                Some(Bracket {
                    at,
                    pair,
                    open: true,
                })
            } else if c == close {
                Some(Bracket {
                    at,
                    pair,
                    open: false,
                })
            } else {
                None
            }
        })
}

/// The cursor (line, column) of a char offset.
pub fn cursor_at(rope: &Rope, idx: usize) -> Cursor {
    let line = rope.char_to_line(idx);
    Cursor::new(line, idx - rope.line_to_char(line))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tok(at: usize, pair: u8, open: bool) -> Bracket {
        Bracket { at, pair, open }
    }

    #[test]
    fn plain_text_pairs_by_nesting_and_skips_other_kinds() {
        let rope = Rope::from_str("f(a[1](b)) x) <y>\n");
        let t = Tokens::Text(&rope);
        assert_eq!(t.at(1), Some(tok(1, 0, true)));
        assert_eq!(t.partner(tok(1, 0, true)), Some(9), "the inner parens nest");
        assert_eq!(t.partner(tok(9, 0, false)), Some(1));
        assert_eq!(
            t.partner(tok(3, 1, true)),
            Some(5),
            "square ignores the parens"
        );
        assert_eq!(t.partner(tok(12, 0, false)), None, "unbalanced closer");
        assert_eq!(t.at(14), None, "a plain `<` is not a bracket");
        assert_eq!(t.first_in(0..rope.len_chars()), Some(tok(1, 0, true)));
        assert_eq!(t.first_in(10..rope.len_chars()), Some(tok(12, 0, false)));
        assert_eq!(t.first_in(13..rope.len_chars()), None);
        assert_eq!(t.at(rope.len_chars() + 5), None, "past the end is nothing");
    }

    #[test]
    fn grammar_tokens_pair_by_nesting_within_their_own_kind() {
        // Vec<Vec<u8>>  →  < at 3, < at 7, > at 10, > at 11 (an opener at 20 stays open)
        let all = [
            tok(3, 3, true),
            tok(7, 3, true),
            tok(10, 3, false),
            tok(11, 3, false),
            tok(14, 0, true),
            tok(16, 0, false),
            tok(20, 2, true),
        ];
        let t = Tokens::Grammar(&all);
        assert_eq!(t.at(7), Some(tok(7, 3, true)));
        assert_eq!(t.at(8), None);
        assert_eq!(t.partner(tok(3, 3, true)), Some(11));
        assert_eq!(t.partner(tok(7, 3, true)), Some(10));
        assert_eq!(t.partner(tok(10, 3, false)), Some(7));
        assert_eq!(t.partner(tok(11, 3, false)), Some(3));
        assert_eq!(
            t.partner(tok(14, 0, true)),
            Some(16),
            "parens ignore the angles"
        );
        assert_eq!(t.partner(tok(20, 2, true)), None);
        assert_eq!(t.first_in(4..12), Some(tok(7, 3, true)));
        assert_eq!(t.first_in(17..20), None);
    }

    #[test]
    fn cursor_of_an_offset() {
        let rope = Rope::from_str("ab\ncd\n");
        assert_eq!(cursor_at(&rope, 4), Cursor::new(1, 1));
        assert_eq!(cursor_at(&rope, 0), Cursor::new(0, 0));
    }
}
