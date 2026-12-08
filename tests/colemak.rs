//! Keyboard layouts (ticket #23): commands follow the physical key, typing
//! follows the layout. Every spec below is what a Colemak keyboard SENDS for
//! the physical keys a QWERTY hand would press.

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use unei::config::keyboard::Layout;
use unei::editor::testing::{editor_from, feed, text};
use unei::editor::{Editor, Mode};

fn colemak(content: &str) -> Editor {
    let mut ed = editor_from(content);
    ed.keyboard = Layout::Colemak;
    ed
}

fn statusline(ed: &mut Editor) -> String {
    let (w, h) = (40u16, 6u16);
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| unei::ui::render(f, ed)).unwrap();
    let buf = term.backend().buffer().clone();
    (0..h)
        .map(|y| {
            (0..w)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .find(|row| row.contains("NORMAL"))
        .expect("a statusline")
}

#[test]
fn navigation_reads_unei_on_a_colemak_keyboard() {
    let mut ed = colemak("ab\ncd\nef\n");
    feed(&mut ed, "e"); // physical k: down
    assert_eq!((ed.cursor.line, ed.cursor.col), (1, 0));
    feed(&mut ed, "i"); // physical l: right
    assert_eq!((ed.cursor.line, ed.cursor.col), (1, 1));
    feed(&mut ed, "u"); // physical i: up
    assert_eq!((ed.cursor.line, ed.cursor.col), (0, 1));
    feed(&mut ed, "n"); // physical j: left
    assert_eq!((ed.cursor.line, ed.cursor.col), (0, 0));
}

#[test]
fn typing_follows_the_layout() {
    let mut ed = colemak("x\n");
    feed(&mut ed, "hunei <Esc>"); // h: insert; the letters land as typed
    assert_eq!(text(&ed), "unei x\n");
    feed(&mut ed, "$pe"); // physical r: replace with the character e, as typed
    assert_eq!(text(&ed), "unei e\n");
}

#[test]
fn find_targets_are_text() {
    let mut ed = colemak("abc e k\n");
    feed(&mut ed, "te"); // physical f, then the character e
    assert_eq!(ed.cursor.col, 4);
    feed(&mut ed, "0tk"); // k stays k, not QWERTY's n
    assert_eq!(ed.cursor.col, 6);
}

#[test]
fn leader_and_ctrl_chords_sit_on_physical_keys() {
    let mut ed = colemak("ab\n");
    feed(&mut ed, "x<Space>;"); // cut a, then Space p: paste the cut after
    assert_eq!(text(&ed), "ba\n");
    feed(&mut ed, "<C-;>"); // Ctrl+p: the file picker
    assert!(ed.file_picker.is_some());
    feed(&mut ed, "<Esc>");
    assert!(ed.file_picker.is_none());
}

#[test]
fn the_command_line_is_shift_on_the_physical_semicolon() {
    let mut ed = colemak("foo\n");
    feed(&mut ed, "O"); // Colemak's O sits where QWERTY types ':'
    assert_eq!(ed.mode, Mode::Command);
    feed(&mut ed, "s/foo/bar/<CR>"); // typed as sent
    assert_eq!(text(&ed), "bar\n");
    feed(&mut ed, "y"); // Colemak's y is QWERTY's o: open a line below
    assert_eq!(ed.mode, Mode::Insert);
    feed(&mut ed, "<Esc>");
}

#[test]
fn undo_dot_repeat_and_window_chords_are_physical() {
    let mut ed = colemak("a b c d\n");
    feed(&mut ed, "sw"); // physical d w
    assert_eq!(text(&ed), "b c d\n");
    feed(&mut ed, "."); // replays the command, not the keys
    assert_eq!(text(&ed), "c d\n");
    feed(&mut ed, "l"); // physical u: undo
    assert_eq!(text(&ed), "b c d\n");
    feed(&mut ed, "<C-w>r"); // Ctrl+w s: a horizontal split
    assert_eq!(ed.window_count(), 2);
}

#[test]
fn the_switch_chord_works_whichever_layout_the_keyboard_is_in() {
    // the keyboard is already Colemak, the editor not yet told:
    // Space k c as a Colemak keyboard sends it
    let mut ed = editor_from("a\n");
    feed(&mut ed, "<Space>ec");
    assert_eq!(ed.keyboard, Layout::Colemak);
    // back on a QWERTY keyboard, the editor still Colemak: Space k q as sent
    feed(&mut ed, "<Space>kq");
    assert_eq!(ed.keyboard, Layout::Qwerty);
    // the agreeing cases, and the toggle from either keyboard
    feed(&mut ed, "<Space>kc");
    assert_eq!(ed.keyboard, Layout::Colemak);
    feed(&mut ed, "<Space>eq");
    assert_eq!(ed.keyboard, Layout::Qwerty);
    feed(&mut ed, "<Space>kk");
    assert_eq!(ed.keyboard, Layout::Colemak);
    feed(&mut ed, "<Space>ee");
    assert_eq!(ed.keyboard, Layout::Qwerty);
    // an unknown third key cancels the chord and does nothing else
    feed(&mut ed, "<Space>kx");
    assert_eq!(ed.keyboard, Layout::Qwerty);
    assert_eq!(text(&ed), "a\n");
}

#[test]
fn the_statusline_shows_the_keyboard() {
    let mut ed = editor_from("a\n");
    assert!(statusline(&mut ed).contains(Layout::Qwerty.glyph()));
    feed(&mut ed, "<Space>kc");
    let row = statusline(&mut ed);
    assert!(row.contains(Layout::Colemak.glyph()));
    assert!(!row.contains(Layout::Qwerty.glyph()));
}

#[test]
fn the_picker_query_is_text_and_its_keys_are_physical() {
    let mut ed = colemak("a\n");
    feed(&mut ed, "<C-;>"); // Ctrl+p
    feed(&mut ed, "fp"); // the query, as typed
    assert_eq!(
        ed.file_picker.as_ref().map(|p| p.query.as_str()),
        Some("fp")
    );
    feed(&mut ed, "<C-l>"); // Ctrl+u: clear the query
    assert_eq!(ed.file_picker.as_ref().map(|p| p.query.as_str()), Some(""));
    feed(&mut ed, "<Esc>");
    assert!(ed.file_picker.is_none());
}
