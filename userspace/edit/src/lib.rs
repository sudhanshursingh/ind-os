//! Ind OS Modal Text Editor Library (`indus-edit`)
//!
//! Standards:
//! - INV-DEVX-001: Bounded text buffer safety
//! - INV-DEVX-002: Capability-mediated remote stream

#![no_std]

pub mod buffer;
pub mod editor;
pub mod types;

pub use buffer::TextBuffer;
pub use editor::EditorSession;
pub use types::{EditError, EditorMode, MAX_COLS, MAX_LINES};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_inv_devx_001_editor_bounds_and_modes() {
        let mut ed = EditorSession::new("spec.md");
        assert_eq!(ed.mode, EditorMode::Normal);
        ed.handle_key(b'i').unwrap();
        assert_eq!(ed.mode, EditorMode::Insert);
        for b in b"IndOS" {
            ed.handle_key(*b).unwrap();
        }
        assert!(ed.dirty);
        assert_eq!(ed.buffer.line_lens[0], 5);
        ed.handle_key(b'\n').unwrap();
        assert_eq!(ed.buffer.line_count, 2);
        ed.handle_key(0x1b).unwrap();
        assert_eq!(ed.mode, EditorMode::Normal);

        for _ in 0..(MAX_COLS + 5) {
            let _ = ed.buffer.insert_char(b'x');
        }
        assert_eq!(ed.buffer.insert_char(b'y'), Err(EditError::LineTooLong));
    }
}
