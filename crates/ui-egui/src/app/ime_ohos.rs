//! Translate OHOS UTF-16 edits at the UI boundary; the engine keeps character positions.

use crate::SlideApp;
use deckcraft_engine::cmd::text::{body_of, ime_surrounding};
use deckcraft_model::{edit::Pos, text::TextBody};
use serde_json::{Value, json};

/// Count complete scalars for a selection offset, or include an intersected surrogate pair
/// for deletion. The iterator is always from the bounded surrounding-text snapshot.
fn char_count(chars: impl Iterator<Item = char>, mut units: usize, round_up: bool) -> usize {
    let mut count = 0;
    for ch in chars {
        if units == 0 || (!round_up && ch.len_utf16() > units) {
            break;
        }
        units = units.saturating_sub(ch.len_utf16());
        count += 1;
    }
    count
}

/// Move from the snapshot's cursor to an offset within that same snapshot, across paragraphs.
fn relative_pos(body: &TextBody, mut pos: Pos, cursor: usize, offset: usize) -> Pos {
    pos.1 = body.paragraphs.get(pos.0).map_or(0, |para| pos.1.min(para.char_len()));
    let forward = offset >= cursor;
    let mut remaining = offset.abs_diff(cursor);
    while remaining > 0 {
        let Some(para) = body.paragraphs.get(pos.0) else { break };
        let available = if forward { para.char_len().saturating_sub(pos.1) } else { pos.1 };
        let step = available.min(remaining);
        pos.1 = if forward { pos.1.saturating_add(step) } else { pos.1 - step };
        remaining -= step;
        if remaining > 0 {
            let next = deckcraft_model::edit::char_move(body, pos, forward);
            if next == pos {
                break;
            }
            pos = next;
            remaining -= 1;
        }
    }
    pos
}

impl SlideApp {
    pub(super) fn select_ime_utf16(&mut self, start: usize, end: usize) -> deckcraft_engine::Result<Value> {
        let Some(st) = self.session.active() else { return Ok(Value::Null) };
        let Some(sel) = &st.selection.text else { return Ok(Value::Null) };
        let (Some(body), Some(context)) = (body_of(st, sel), ime_surrounding(st, sel)) else { return Ok(Value::Null) };
        // A composition is settled by the platform's Enabled event before an OHOS edit.
        // Never map committed offsets onto an outstanding preedit.
        if st.composition.is_some() {
            return Ok(Value::Null);
        }
        let Some(prefix) = context.text.get(..context.cursor) else { return Ok(Value::Null) };
        let cursor = prefix.chars().count();
        let position = |offset| relative_pos(body, sel.caret, cursor, char_count(context.text.chars(), offset, false));
        let (anchor, caret) = (position(start), position(end));
        self.session.execute("text.select", &json!({"anchor": [anchor.0, anchor.1], "caret": [caret.0, caret.1]}))
    }

    pub(super) fn delete_ime_utf16(&mut self, before: usize, after: usize) -> deckcraft_engine::Result<Value> {
        let Some(st) = self.session.active() else { return Ok(Value::Null) };
        let Some(sel) = &st.selection.text else { return Ok(Value::Null) };
        if st.composition.is_some() {
            return Ok(Value::Null);
        }
        if sel.anchor != sel.caret {
            return self.session.execute("text.delete", &json!({"dir": "backward"}));
        }
        let Some(context) = ime_surrounding(st, sel) else { return Ok(Value::Null) };
        let (Some(prefix), Some(suffix)) = (context.text.get(..context.cursor), context.text.get(context.cursor..)) else {
            return Ok(Value::Null);
        };
        self.session.delete_surrounding(char_count(prefix.chars().rev(), before, true), char_count(suffix.chars(), after, true), false)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn app(text: &str) -> SlideApp {
        let mut app = SlideApp::new(deckcraft_engine::Session::with_new(), crate::Services::default());
        let id = app.session.active().unwrap().doc.slides[0].shapes[0].id;
        app.run("text.set", json!({"id": id, "text": text})).unwrap();
        app.run("text.edit", json!({"id": id})).unwrap();
        app.run("text.select", json!({"anchor": [0, 0]})).unwrap();
        app
    }

    fn text(app: &SlideApp) -> String {
        let st = app.session.active().unwrap();
        body_of(st, st.selection.text.as_ref().unwrap()).unwrap().paragraphs.iter().map(|p| p.text()).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn utf16_selection_and_deletion_preserve_whole_scalars_and_undo() {
        let mut app = app("A😀中\nB");
        app.select_ime_utf16(3, 3).unwrap();
        assert_eq!(app.session.active().unwrap().selection.text.as_ref().unwrap().caret, (0, 2));
        app.delete_ime_utf16(1, 0).unwrap();
        assert_eq!(text(&app), "A中\nB");
        app.run("edit.undo", json!({})).unwrap();
        assert_eq!(text(&app), "A😀中\nB");
        app.select_ime_utf16(5, usize::MAX).unwrap();
        app.delete_ime_utf16(1, 0).unwrap();
        assert_eq!(text(&app), "A😀中\n");
    }

    #[test]
    fn selection_offsets_are_relative_to_the_bounded_ime_window() {
        let mut app = app(&format!("{}😀Z", "a".repeat(6000)));
        app.run("text.select", json!({"anchor": [0, 6000]})).unwrap();
        let st = app.session.active().unwrap();
        let context = ime_surrounding(st, st.selection.text.as_ref().unwrap()).unwrap();
        let cursor = context.text.get(..context.cursor).unwrap().encode_utf16().count();
        app.select_ime_utf16(cursor + 1, cursor + 1).unwrap();
        assert_eq!(app.session.active().unwrap().selection.text.as_ref().unwrap().caret, (0, 6000));
        app.delete_ime_utf16(0, 1).unwrap();
        assert_eq!(text(&app), format!("{}Z", "a".repeat(6000)));
    }
}
