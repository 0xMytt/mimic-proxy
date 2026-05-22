use mimic::features::vim_editor::VimEditor;
use mimic::features::vim_editor::VimMode;
use crossterm::event::{KeyCode, KeyModifiers, KeyEvent};

fn make_editor(line_count: usize) -> VimEditor {
    let lines: Vec<String> = (0..line_count)
        .map(|i| format!("line {:04}", i))
        .collect();
    let content = lines.join("\r\n");
    let mut editor = VimEditor::new();
    editor.load_content(&content);
    editor
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn key_shift(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::SHIFT)
}

fn press_goto(editor: &mut VimEditor, ch: char) {
    editor.handle_key_event(key(KeyCode::Char('g')));
    editor.handle_key_event(key(KeyCode::Char(ch)));
}

#[test]
fn test_scroll_half_page_down_moves_forward() {
    let mut editor = make_editor(50);
    editor.set_viewport_height(12);
    for _ in 0..8 {
        editor.handle_key_event(key(KeyCode::Char('j')));
    }
    assert_eq!(editor.scroll_row(), 2, "scroll_row after initial j moves");
    assert_eq!(editor.cursor_row(), 8, "cursor_row after initial j moves");

    press_goto(&mut editor, 'j');
    assert_eq!(editor.scroll_row(), 7, "scroll_row after gj");
    assert_eq!(editor.cursor_row(), 13, "cursor_row after gj");
}

#[test]
fn test_scroll_half_page_down_clamps_at_bottom() {
    let mut editor = make_editor(15);
    editor.set_viewport_height(12);
    for _ in 0..14 {
        editor.handle_key_event(key(KeyCode::Char('j')));
    }
    press_goto(&mut editor, 'j');
    let max_scroll = editor.content_lines().len().saturating_sub(10);
    assert!(editor.scroll_row() <= max_scroll);
    assert!(editor.cursor_row() < editor.content_lines().len());
}

#[test]
fn test_scroll_half_page_up_moves_backward() {
    let mut editor = make_editor(50);
    editor.set_viewport_height(12);
    for _ in 0..20 {
        editor.handle_key_event(key(KeyCode::Char('j')));
    }
    let before_scroll = editor.scroll_row();
    let before_cursor = editor.cursor_row();
    assert!(before_cursor > 5);

    press_goto(&mut editor, 'k');
    assert!(editor.scroll_row() < before_scroll);
    assert!(editor.cursor_row() < before_cursor);
}

#[test]
fn test_scroll_half_page_up_stays_at_top() {
    let mut editor = make_editor(50);
    editor.set_viewport_height(12);
    press_goto(&mut editor, 'k');
    assert_eq!(editor.scroll_row(), 0);
    assert_eq!(editor.cursor_row(), 0);
}

#[test]
fn test_goto_last_edit_after_insert() {
    let mut editor = make_editor(10);
    editor.set_viewport_height(12);
    for _ in 0..3 {
        editor.handle_key_event(key(KeyCode::Char('j')));
    }
    editor.handle_key_event(key(KeyCode::Char('l')));
    editor.handle_key_event(key(KeyCode::Char('l')));

    let pre_row = editor.cursor_row();
    editor.handle_key_event(key(KeyCode::Char('i')));
    assert_eq!(editor.get_mode(), VimMode::Insert);
    editor.handle_key_event(key(KeyCode::Char('X')));
    editor.handle_key_event(key(KeyCode::Char('Y')));
    editor.handle_key_event(key(KeyCode::Char('Z')));
    editor.handle_key_event(key(KeyCode::Esc));
    assert_eq!(editor.get_mode(), VimMode::Normal);
    let post_col = editor.cursor_col();
    assert_eq!(post_col, 5);

    editor.handle_key_event(key(KeyCode::Char('j')));
    editor.handle_key_event(key(KeyCode::Char('j')));
    editor.handle_key_event(key(KeyCode::Char('0')));

    press_goto(&mut editor, '.');
    assert_eq!(editor.cursor_row(), pre_row);
    assert_eq!(editor.cursor_col(), post_col);
}

#[test]
fn test_goto_last_edit_with_boundary_clamp() {
    let mut editor = make_editor(3);
    editor.set_viewport_height(12);
    for _ in 0..2 {
        editor.handle_key_event(key(KeyCode::Char('j')));
    }
    editor.handle_key_event(key(KeyCode::Char('i')));
    editor.handle_key_event(key(KeyCode::Char('A')));
    editor.handle_key_event(key(KeyCode::Esc));

    editor.handle_key_event(key(KeyCode::Char('j')));
    editor.handle_key_event(key(KeyCode::Char('d')));
    editor.handle_key_event(key(KeyCode::Char('d')));

    press_goto(&mut editor, '.');
    assert!(editor.cursor_row() < editor.content_lines().len());
}

#[test]
fn test_half_page_scroll_minimal_viewport() {
    let mut editor = make_editor(10);
    editor.set_viewport_height(4);

    press_goto(&mut editor, 'j');
    assert_eq!(editor.scroll_row(), 1);
    assert_eq!(editor.cursor_row(), 1);

    press_goto(&mut editor, 'k');
    assert_eq!(editor.scroll_row(), 0);
    assert_eq!(editor.cursor_row(), 0);
}

#[test]
fn test_goto_last_edit_no_position() {
    let mut editor = make_editor(5);
    editor.set_viewport_height(12);
    press_goto(&mut editor, '.');
    assert_eq!(editor.cursor_row(), 0);
    assert_eq!(editor.cursor_col(), 0);
}

#[test]
fn test_goto_last_edit_after_dd() {
    let mut editor = make_editor(10);
    editor.set_viewport_height(12);
    for _ in 0..5 {
        editor.handle_key_event(key(KeyCode::Char('j')));
    }
    editor.handle_key_event(key(KeyCode::Char('d')));
    editor.handle_key_event(key(KeyCode::Char('d')));

    press_goto(&mut editor, '.');
    assert!(editor.cursor_row() <= editor.content_lines().len().saturating_sub(1));
}

#[test]
fn test_multi_line_yank_paste_preserves_newlines() {
    let mut editor = make_editor(5);
    editor.set_viewport_height(20);

    editor.handle_key_event(key(KeyCode::Char('j')));
    editor.handle_key_event(key(KeyCode::Char('y')));

    let content = "aaa\nbbb\nccc\nddd\neee";
    editor.load_content(content);
    editor.set_viewport_height(20);

    editor.handle_key_event(key(KeyCode::Char('j')));
    editor.handle_key_event(key(KeyCode::Char('v')));
    editor.handle_key_event(key(KeyCode::Char('j')));
    editor.handle_key_event(key(KeyCode::Char('L')));
    editor.handle_key_event(key(KeyCode::Char('y')));
    editor.handle_key_event(key(KeyCode::Esc));

    editor.handle_key_event(key(KeyCode::Char('j')));
    editor.handle_key_event(key(KeyCode::Char('j')));
    press_goto(&mut editor, 'h');

    let pre_count = editor.content_lines().len();
    editor.handle_key_event(key(KeyCode::Char('p')));

    assert_eq!(editor.content_lines().len(), pre_count + 1);
    assert_eq!(editor.content_lines()[4], "ebbbee");
    assert_eq!(editor.content_lines()[5], "ccc");
}

#[test]
fn test_undo_redo_insert_mode() {
    let mut editor = make_editor(3);
    editor.set_viewport_height(20);

    editor.handle_key_event(key_shift(KeyCode::Char('A')));
    editor.handle_key_event(key(KeyCode::Char('X')));
    editor.handle_key_event(key(KeyCode::Char('Y')));
    editor.handle_key_event(key(KeyCode::Char('Z')));
    editor.handle_key_event(key(KeyCode::Esc));
    let post_edit = editor.get_content();
    assert_eq!(post_edit, "line 0000XYZ\r\nline 0001\r\nline 0002");

    editor.handle_key_event(key(KeyCode::Char('u')));
    assert_eq!(editor.get_content(), "line 0000\r\nline 0001\r\nline 0002");

    editor.handle_key_event(key(KeyCode::Char('U')));
    assert_eq!(editor.get_content(), post_edit);
}

#[test]
fn test_undo_redo_delete() {
    let mut editor = make_editor(3);
    editor.set_viewport_height(20);

    editor.handle_key_event(key(KeyCode::Char('d')));
    assert_eq!(editor.content_lines()[0], "ine 0000");

    editor.handle_key_event(key(KeyCode::Char('u')));
    assert_eq!(editor.content_lines()[0], "line 0000");

    editor.handle_key_event(key(KeyCode::Char('U')));
    assert_eq!(editor.content_lines()[0], "ine 0000");
}

#[test]
fn test_undo_redo_multi_step() {
    let mut editor = make_editor(3);
    editor.set_viewport_height(20);

    editor.handle_key_event(key_shift(KeyCode::Char('A')));
    editor.handle_key_event(key(KeyCode::Char('A')));
    editor.handle_key_event(key(KeyCode::Char('B')));
    editor.handle_key_event(key(KeyCode::Char('C')));
    editor.handle_key_event(key(KeyCode::Esc));

    editor.handle_key_event(key(KeyCode::Char('j')));
    editor.handle_key_event(key(KeyCode::Char('d')));

    let after_two_edits = editor.get_content();

    editor.handle_key_event(key(KeyCode::Char('u')));
    assert_eq!(editor.content_lines()[1], "line 0001");

    editor.handle_key_event(key(KeyCode::Char('u')));
    assert_eq!(editor.content_lines()[0], "line 0000");

    editor.handle_key_event(key(KeyCode::Char('U')));
    assert_eq!(editor.content_lines()[0], "line 0000ABC");

    editor.handle_key_event(key(KeyCode::Char('U')));
    assert_eq!(editor.get_content(), after_two_edits);
}
