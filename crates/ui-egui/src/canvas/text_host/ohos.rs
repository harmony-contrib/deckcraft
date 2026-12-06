//! Translate OHOS UTF-16 edits at the UI boundary; the engine keeps character positions.

use super::TextOffsets;
use deckcraft_engine::{Session, cmd::text::body_of};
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

/// Rebuild the same bounded committed-text window the framework published for this editor.
/// Offsets reported by the system start at the beginning of that window.
fn context(session: &Session) -> Option<(TextOffsets, usize, egui::output::IMESurroundingTextPayload)> {
    let doc = session.active()?;
    let sel = doc.selection.text.as_ref()?;
    if doc.composition.is_some() {
        return None;
    }
    let offsets = TextOffsets::new(Some(body_of(doc, sel)?));
    let caret = offsets.offset(sel.caret);
    let cursor = *offsets.bytes.get(caret)?;
    let anchor = *offsets.bytes.get(offsets.offset(sel.anchor))?;
    let egui::output::IMESurroundingText::Available(window) = egui::output::IMESurroundingText::from_text(&offsets.text, cursor, anchor, None) else {
        return None;
    };
    Some((offsets, caret, window))
}

fn select(session: &mut Session, start: usize, end: usize) -> deckcraft_engine::Result<Value> {
    let Some((offsets, caret, window)) = context(session) else { return Ok(Value::Null) };
    let Some(prefix) = window.text.get(..window.cursor) else { return Ok(Value::Null) };
    let origin = caret.saturating_sub(prefix.chars().count());
    let pos = |offset| offsets.pos(origin.saturating_add(char_count(window.text.chars(), offset, false)));
    let (anchor, caret) = (pos(start), pos(end));
    session.execute("text.select", &json!({"anchor": [anchor.para, anchor.ch], "caret": [caret.para, caret.ch]}))
}

fn delete(session: &mut Session, before: usize, after: usize) -> deckcraft_engine::Result<Value> {
    let Some(doc) = session.active() else { return Ok(Value::Null) };
    if doc.composition.is_some() {
        return Ok(Value::Null);
    }
    if doc.selection.text.as_ref().is_some_and(|sel| sel.anchor != sel.caret) {
        return session.execute("text.delete", &json!({"dir": "backward"}));
    }
    let Some((_, _, window)) = context(session) else { return Ok(Value::Null) };
    let (Some(prefix), Some(suffix)) = (window.text.get(..window.cursor), window.text.get(window.cursor..)) else { return Ok(Value::Null) };
    session.delete_surrounding(char_count(prefix.chars().rev(), before, true), char_count(suffix.chars(), after, true), false)
}

/// The framework consumes standard IME events. Give it a full pass for events that precede a
/// UTF-16 edit (for example a commit) before reading the resulting caret and surrounding text.
#[cfg(target_env = "ohos")]
pub(crate) fn input(app: &mut crate::SlideApp, ctx: &egui::Context, raw: &mut egui::RawInput) {
    use egui::{Event, ImeEvent};
    let owner = app.session.active().and_then(|d| d.selection.text.as_ref().map(|s| egui::Id::unique((d.uid, s.shape, s.cell))));
    let editor = ctx.data(|d| d.get_temp::<(egui::Id, egui::Id)>(egui::Id::unique("ohos-slide-ime")));
    let active = editor
        .filter(|(doc, id)| Some(*doc) == owner && craft::ui::runtime::focus::is_focused(ctx, *id))
        .filter(|_| raw.focused && !crate::dialogs::modal_open(ctx) && !app.palette_open && !app.backstage_open() && app.opening.is_none());
    let special = |event: &Event| matches!(event, Event::Ime(ImeEvent::Selection { .. } | ImeEvent::DeleteSurroundingUtf16 { .. }));
    if let Some((source, mut events)) = app.deferred_ime.take() {
        if Some(source) != active {
            events.retain(|event| !special(event));
        }
        events.append(&mut raw.events);
        raw.events = events;
    }
    let Some(source) = active else { return };
    let Some(first) = raw.events.iter().position(&special) else { return };
    if first != 0 {
        app.deferred_ime = Some((source, raw.events.split_off(first)));
        ctx.request_repaint();
        return;
    }
    let count = raw.events.iter().take_while(|e| special(e)).count();
    for event in raw.events.drain(..count) {
        let result = match event {
            Event::Ime(ImeEvent::Selection { start, end }) => select(&mut app.session, start, end),
            Event::Ime(ImeEvent::DeleteSurroundingUtf16 { before, after }) => delete(&mut app.session, before, after),
            _ => continue,
        };
        if let Err(error) = result {
            app.set_status(error.to_string());
        }
    }
    if let Some(next) = raw.events.iter().position(special) {
        app.deferred_ime = Some((source, raw.events.split_off(next)));
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn app(text: &str) -> Session {
        let mut app = Session::with_new();
        let id = app.active().unwrap().doc.slides[0].shapes[0].id;
        app.execute("text.set", &json!({"id": id, "text": text})).unwrap();
        app.execute("text.edit", &json!({"id": id})).unwrap();
        app.execute("text.select", &json!({"anchor": [0, 0]})).unwrap();
        app
    }
    fn text(app: &Session) -> String {
        let st = app.active().unwrap();
        body_of(st, st.selection.text.as_ref().unwrap()).unwrap().paragraphs.iter().map(|p| p.text()).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn utf16_selection_and_deletion_preserve_whole_scalars_and_undo() {
        let mut app = app("A😀中\nB");
        select(&mut app, 3, 3).unwrap();
        assert_eq!(app.active().unwrap().selection.text.as_ref().unwrap().caret, (0, 2));
        delete(&mut app, 1, 0).unwrap();
        assert_eq!(text(&app), "A中\nB");
        app.execute("edit.undo", &json!({})).unwrap();
        assert_eq!(text(&app), "A😀中\nB");
        select(&mut app, 5, usize::MAX).unwrap();
        delete(&mut app, 1, 0).unwrap();
        assert_eq!(text(&app), "A😀中\n");
    }

    #[test]
    fn selection_offsets_are_relative_to_the_bounded_ime_window() {
        let mut app = app(&format!("{}😀Z", "a".repeat(6000)));
        app.execute("text.select", &json!({"anchor": [0, 6000]})).unwrap();
        let (_, _, context) = context(&app).unwrap();
        let cursor = context.text.get(..context.cursor).unwrap().encode_utf16().count();
        select(&mut app, cursor + 1, cursor + 1).unwrap();
        assert_eq!(app.active().unwrap().selection.text.as_ref().unwrap().caret, (0, 6000));
        delete(&mut app, 0, 1).unwrap();
        assert_eq!(text(&app), format!("{}Z", "a".repeat(6000)));
    }
}
