//! Tests for the key mapping.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::encode;

fn k(code: KeyCode, m: KeyModifiers) -> Option<Vec<u8>> {
    encode(&KeyEvent::new(code, m))
}

#[test]
fn keys_map_to_xterm_bytes() {
    assert_eq!(k(KeyCode::Char('a'), KeyModifiers::NONE), Some(b"a".to_vec()));
    assert_eq!(k(KeyCode::Char('c'), KeyModifiers::CONTROL), Some(vec![3]));
    assert_eq!(k(KeyCode::Char('D'), KeyModifiers::CONTROL | KeyModifiers::SHIFT), Some(vec![4]));
    assert_eq!(k(KeyCode::Up, KeyModifiers::NONE), Some(b"\x1b[A".to_vec()));
    assert_eq!(k(KeyCode::Char('b'), KeyModifiers::ALT), Some(b"\x1bb".to_vec()));
    assert_eq!(k(KeyCode::Enter, KeyModifiers::NONE), Some(b"\r".to_vec()));
    assert_eq!(k(KeyCode::Backspace, KeyModifiers::NONE), Some(vec![0x7f]));
    assert_eq!(k(KeyCode::F(5), KeyModifiers::NONE), Some(b"\x1b[15~".to_vec()));
    assert_eq!(k(KeyCode::Char('é'), KeyModifiers::NONE), Some("é".as_bytes().to_vec()));
    assert_eq!(k(KeyCode::CapsLock, KeyModifiers::NONE), None);
}
