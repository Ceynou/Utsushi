//! A right-click menu for text boxes (egui has none): cut, copy, paste and select all, with
//! what the clipboard holds shown at the top, so pasting is never done blind.

use eframe::egui::{self, text::CCursor, text::CCursorRange, Id, Response, RichText, Ui};

/// The system clipboard's text (Wayland through the data-control protocol, or X11).
pub fn clipboard_text() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

fn chars_range(s: &str, a: usize, b: usize) -> (usize, usize) {
    let to_byte = |k: usize| s.char_indices().nth(k).map(|(i, _)| i).unwrap_or(s.len());
    (to_byte(a), to_byte(b))
}

/// Attach the menu to a text box `resp` whose id is `id`. Returns true when `text` changed.
pub fn text_menu(ui: &Ui, resp: &Response, id: Id, text: &mut String) -> bool {
    let mut changed = false;
    let ctx = ui.ctx().clone();
    resp.context_menu(|ui| {
        let mut state = egui::text_edit::TextEditState::load(&ctx, id).unwrap_or_default();
        let n = text.chars().count();
        let (a, b) = state.cursor.char_range().map(|r| {
            let (x, y): (usize, usize) = (r.primary.index.into(), r.secondary.index.into());
            (x.min(y).min(n), x.max(y).min(n))
        }).unwrap_or((n, n));
        let clip = clipboard_text();
        let preview = match &clip {
            Some(t) if !t.is_empty() => {
                let short: String = t.chars().take(40).collect();
                format!("Clipboard: {}{}", short.replace('\n', " ⏎ "), if t.chars().count() > 40 { "…" } else { "" })
            }
            Some(_) => "Clipboard: (empty)".to_string(),
            None => "Clipboard: (can't be read)".to_string(),
        };
        ui.label(RichText::new(preview).small().weak());
        ui.separator();
        let selected: String = text.chars().skip(a).take(b - a).collect();
        let mut set = |text: &mut String, new_cursor: usize, ctx: &egui::Context| {
            state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(new_cursor))));
            state.clone().store(ctx, id);
            let _ = text;
        };
        if ui.add_enabled(a < b, egui::Button::new("Cut")).clicked() {
            ctx.copy_text(selected.clone());
            let (x, y) = chars_range(text, a, b);
            text.replace_range(x..y, "");
            set(text, a, &ctx);
            changed = true;
            ui.close();
        }
        if ui.add_enabled(a < b, egui::Button::new("Copy")).clicked() {
            ctx.copy_text(selected.clone());
            ui.close();
        }
        if ui.add_enabled(clip.as_ref().is_some_and(|c| !c.is_empty()), egui::Button::new("Paste")).clicked() {
            if let Some(c) = &clip {
                let c = c.replace(['\n', '\r'], "");
                let (x, y) = chars_range(text, a, b);
                text.replace_range(x..y, &c);
                set(text, a + c.chars().count(), &ctx);
                changed = true;
            }
            ui.close();
        }
        if ui.button("Select all").clicked() {
            state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(n))));
            state.clone().store(&ctx, id);
            ctx.memory_mut(|m| m.request_focus(id));
            ui.close();
        }
    });
    changed
}
