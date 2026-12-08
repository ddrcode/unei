//! The matched-bracket highlight (ticket #124): the pair the cursor sits on,
//! as the editor decides it and as the screen shows it.

use std::path::PathBuf;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::Modifier;
use unei::config::palette;
use unei::core::buffer::{Buffer, Cursor};
use unei::editor::Editor;
use unei::editor::testing::feed;

fn ed(name: &str, content: &str) -> Editor {
    let mut b = Buffer::from_text(content);
    b.path = Some(PathBuf::from(name));
    let mut e = Editor::new(b);
    e.set_view(80, 22);
    e
}

/// What the renderer does before drawing: refresh the syntax cache.
fn pair(e: &mut Editor) -> Option<(Cursor, Cursor)> {
    let id = e.current_buffer_id();
    e.ensure_syntax(id);
    e.bracket_pair()
}

fn screen(ed: &mut Editor, w: u16, h: u16) -> ratatui::buffer::Buffer {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| unei::ui::render(f, ed)).unwrap();
    term.backend().buffer().clone()
}

fn cell_of(buf: &ratatui::buffer::Buffer, row: u16, symbol: &str) -> (u16, u16) {
    (0..buf.area.width)
        .find(|&x| buf[(x, row)].symbol() == symbol)
        .map(|x| (x, row))
        .unwrap_or_else(|| panic!("no {symbol:?} on row {row}"))
}

#[test]
fn the_bracket_under_the_cursor_and_its_partner() {
    let mut e = ed("a.rs", "fn f() {\n    g(a(b));\n}\n");
    feed(&mut e, "$"); // on '{'
    assert_eq!(pair(&mut e), Some((Cursor::new(0, 7), Cursor::new(2, 0))));
    feed(&mut e, "k$"); // line 1 ends in ';'
    assert_eq!(pair(&mut e), None);
    feed(&mut e, "j"); // the ')' closing g(
    assert_eq!(pair(&mut e), Some((Cursor::new(1, 10), Cursor::new(1, 5))));
}

#[test]
fn the_grammar_decides_what_a_bracket_is() {
    let mut e = ed("a.rs", "fn f() {\n    g(\")\", 1);\n}\n");
    feed(&mut e, "k5l"); // on '(' of g(
    assert_eq!(
        pair(&mut e),
        Some((Cursor::new(1, 5), Cursor::new(1, 12))),
        "the ')' inside the string is text"
    );
    feed(&mut e, "ll"); // on that quoted ')'
    assert_eq!(pair(&mut e), None);
}

#[test]
fn rust_generics_light_up_too() {
    let mut e = ed("a.rs", "fn f() {\n    let v: Vec<Vec<u8>> = x;\n}\n");
    feed(&mut e, "k18l"); // the inner '<'
    assert_eq!(pair(&mut e), Some((Cursor::new(1, 18), Cursor::new(1, 21))));
    feed(&mut e, "4l"); // the outer '>' — second half of `>>`
    assert_eq!(pair(&mut e), Some((Cursor::new(1, 22), Cursor::new(1, 14))));
}

#[test]
fn insert_mode_also_looks_just_before_the_cursor() {
    let mut e = ed("a.rs", "fn f() {}\n");
    feed(&mut e, "$a"); // append after the final '}': the cursor is past it
    assert_eq!(e.cursor.col, 9);
    assert_eq!(pair(&mut e), Some((Cursor::new(0, 8), Cursor::new(0, 7))));
    feed(&mut e, "<Esc>0h"); // insert before 'f': nothing on either side
    assert_eq!(pair(&mut e), None);
}

#[test]
fn an_unbalanced_bracket_lights_nothing() {
    let mut e = ed("a.rs", "fn f() {\n    g(a;\n}\n");
    feed(&mut e, "k5l"); // the '(' never closed
    assert_eq!(pair(&mut e), None);
}

#[test]
fn plain_text_matches_every_bracket_character() {
    let mut e = ed("notes.txt", "see (this [one]) ok\n");
    feed(&mut e, "4l");
    assert_eq!(pair(&mut e), Some((Cursor::new(0, 4), Cursor::new(0, 15))));
}

#[test]
fn the_screen_paints_both_ends_yellow_and_bold() {
    let mut e = ed("a.rs", "fn f() {\n}\n");
    feed(&mut e, "$"); // on '{'
    let buf = screen(&mut e, 30, 5);
    let close = cell_of(&buf, 1, "}");
    assert_eq!(buf[close].fg, palette::MATCH_PAREN_FG);
    assert!(buf[close].modifier.contains(Modifier::BOLD));
    let open = cell_of(&buf, 0, "{");
    assert!(buf[open].modifier.contains(Modifier::BOLD));
    let name = cell_of(&buf, 0, "f");
    assert!(
        !buf[name].modifier.contains(Modifier::BOLD),
        "an ordinary token is not"
    );

    feed(&mut e, "0"); // the cursor leaves the bracket
    let buf = screen(&mut e, 30, 5);
    assert!(!buf[close].modifier.contains(Modifier::BOLD));
    assert_ne!(buf[close].fg, palette::MATCH_PAREN_FG);
}
