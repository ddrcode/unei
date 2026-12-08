//! Keyboard layouts (ticket #23). The author touch-types Colemak and drives
//! the editor by QWERTY muscle memory, so typing follows the layout and every
//! command follows the *physical key*: on a Colemak keyboard the IJKL cluster
//! reads UNEI, `Space ;` is `Space p`, `Ctrl+;` is `Ctrl+p`. The OS does not
//! know which layout is active — a QMK keyboard swaps it in firmware — so the
//! editor is told, with `Space k c` / `Space k q` / `Space k k`.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layout {
    #[default]
    Qwerty,
    Colemak,
}

impl Layout {
    /// The QWERTY character on the physical key that produced `c` under this
    /// layout — what a command key means.
    pub fn physical(self, c: char) -> char {
        match self {
            Layout::Qwerty => c,
            Layout::Colemak => colemak_to_qwerty(c),
        }
    }

    pub fn toggled(self) -> Layout {
        match self {
            Layout::Qwerty => Layout::Colemak,
            Layout::Colemak => Layout::Qwerty,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Layout::Qwerty => "qwerty",
            Layout::Colemak => "colemak",
        }
    }

    /// The statusline badge — the author's lualine glyphs, kept as they are.
    pub fn glyph(self) -> &'static str {
        match self {
            Layout::Qwerty => "\u{f0b18}",
            Layout::Colemak => "\u{f0b0a}",
        }
    }
}

/// Classic Colemak, inverted: the character a Colemak keyboard sends → the
/// QWERTY character on the same physical key. Seventeen keys move; `;` and
/// `o` carry their shifted forms along (`:` sits on QWERTY's `P`, `O` on its
/// `:`), every other key is the same in both layouts.
fn colemak_to_qwerty(c: char) -> char {
    match c {
        // top row: q w f p g j l u y ;
        'f' => 'e',
        'p' => 'r',
        'g' => 't',
        'j' => 'y',
        'l' => 'u',
        'u' => 'i',
        'y' => 'o',
        ';' => 'p',
        'F' => 'E',
        'P' => 'R',
        'G' => 'T',
        'J' => 'Y',
        'L' => 'U',
        'U' => 'I',
        'Y' => 'O',
        ':' => 'P',
        // home row: a r s t d h n e i o
        'r' => 's',
        's' => 'd',
        't' => 'f',
        'd' => 'g',
        'n' => 'j',
        'e' => 'k',
        'i' => 'l',
        'o' => ';',
        'R' => 'S',
        'S' => 'D',
        'T' => 'F',
        'D' => 'G',
        'N' => 'J',
        'E' => 'K',
        'I' => 'L',
        'O' => ':',
        // bottom row: z x c v b k m
        'k' => 'n',
        'K' => 'N',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ijkl_cluster_reads_unei_on_colemak() {
        let c = Layout::Colemak;
        assert_eq!(
            ['u', 'n', 'e', 'i'].map(|k| c.physical(k)),
            ['i', 'j', 'k', 'l']
        );
        assert_eq!(c.physical('h'), 'h', "insert stays on its key");
        assert_eq!(c.physical(';'), 'p');
        assert_eq!(
            c.physical('O'),
            ':',
            "the command line is Shift on QWERTY's ; key"
        );
        assert_eq!(c.physical('o'), ';');
        assert_eq!(c.physical('E'), 'K');
    }

    #[test]
    fn the_table_moves_every_colemak_key_exactly_once() {
        // a permutation of the moving keys: each QWERTY target produced once
        let moving = "fpgjluy;rstdneiok";
        let mut targets: Vec<char> = moving.chars().map(colemak_to_qwerty).collect();
        targets.sort_unstable();
        let mut expect: Vec<char> = "ertyuiopsdfgjkl;n".chars().collect();
        expect.sort_unstable();
        assert_eq!(targets, expect);
        for k in "qwazxcvbhm,./[]'1234567890".chars() {
            assert_eq!(colemak_to_qwerty(k), k, "{k} stays put");
        }
    }

    #[test]
    fn qwerty_is_identity_and_toggle_flips() {
        for k in "abcdefghijklmnopqrstuvwxyz;:".chars() {
            assert_eq!(Layout::Qwerty.physical(k), k);
        }
        assert_eq!(Layout::Qwerty.toggled(), Layout::Colemak);
        assert_eq!(Layout::Colemak.toggled(), Layout::Qwerty);
        assert_ne!(Layout::Qwerty.glyph(), Layout::Colemak.glyph());
    }
}
