//! Serializable command shortcuts. The map stores an override for a stable command id;
//! `None` means deliberately unassigned, while a missing entry uses the built-in default.

use eframe::egui::{InputState, Key, Modifiers};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type ShortcutMap = BTreeMap<String, Option<Shortcut>>;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Shortcut {
    pub key: Key,
    /// Ctrl on Windows/Linux, Command on macOS.
    pub command: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Shortcut {
    pub fn new(key: Key) -> Self {
        Self { key, command: false, shift: false, alt: false }
    }

    pub fn label(self) -> String {
        let mut out = String::new();
        if self.command {
            out.push_str(if cfg!(target_os = "macos") { "Cmd+" } else { "Ctrl+" });
        }
        if self.alt {
            out.push_str("Alt+");
        }
        if self.shift {
            out.push_str("Shift+");
        }
        out.push_str(&key_label(self.key));
        out
    }

    pub fn modifiers(self) -> Modifiers {
        Modifiers {
            alt: self.alt,
            ctrl: self.command && !cfg!(target_os = "macos"),
            shift: self.shift,
            mac_cmd: self.command && cfg!(target_os = "macos"),
            command: self.command,
        }
    }

    pub fn consume(self, input: &mut InputState) -> bool {
        input.consume_key(self.modifiers(), self.key)
    }

    /// Ctrl+A, C, V, X, Z and Y belong to the text box while typing (select all, copy,
    /// paste, cut, undo, redo): commands bound to them wait until the text box is left.
    pub fn is_text_editing(self) -> bool {
        self.command && !self.alt && matches!(self.key, Key::A | Key::C | Key::V | Key::X | Key::Z | Key::Y)
    }

    /// Function keys and page-navigation keys keep working in a text box, as before.
    pub fn works_while_typing(self) -> bool {
        (self.command && !self.is_text_editing()) || matches!(self.key, Key::F1 | Key::F2 | Key::F3 | Key::F4 | Key::F5 | Key::F6 | Key::F7 | Key::F8 | Key::F9 | Key::F10 | Key::F11 | Key::F12 | Key::PageUp | Key::PageDown)
    }
}

pub fn binding_or_default(map: &ShortcutMap, id: &str, default: &str) -> Option<Shortcut> {
    match map.get(id) {
        Some(binding) => *binding,
        None => parse_shortcut(default),
    }
}

pub fn parse_shortcut(text: &str) -> Option<Shortcut> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if text == "+" {
        return Some(Shortcut::new(Key::Plus));
    }
    let mut out = Shortcut::new(Key::A);
    let mut key = None;
    for part in text.split('+').map(str::trim) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "cmd" | "command" | "control" => out.command = true,
            "shift" => out.shift = true,
            "alt" | "option" => out.alt = true,
            _ => key = parse_key(part),
        }
    }
    out.key = key?;
    Some(out)
}

pub fn parse_key(text: &str) -> Option<Key> {
    let t = text.trim().to_ascii_lowercase().replace([' ', '_', '-'], "");
    Some(match t.as_str() {
        "left" | "arrowleft" | "←" => Key::ArrowLeft,
        "right" | "arrowright" | "→" => Key::ArrowRight,
        "up" | "arrowup" | "↑" => Key::ArrowUp,
        "down" | "arrowdown" | "↓" => Key::ArrowDown,
        "esc" | "escape" => Key::Escape,
        "tab" => Key::Tab,
        "backspace" => Key::Backspace,
        "enter" | "return" => Key::Enter,
        "space" => Key::Space,
        "insert" => Key::Insert,
        "del" | "delete" => Key::Delete,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" | "pgup" => Key::PageUp,
        "pagedown" | "pgdn" => Key::PageDown,
        ":" | "colon" => Key::Colon,
        "," | "comma" => Key::Comma,
        "\\" | "backslash" => Key::Backslash,
        "/" | "slash" => Key::Slash,
        "|" | "pipe" => Key::Pipe,
        "?" | "questionmark" => Key::Questionmark,
        "!" | "exclamationmark" => Key::Exclamationmark,
        "[" | "openbracket" => Key::OpenBracket,
        "]" | "closebracket" => Key::CloseBracket,
        "{" | "opencurlybracket" => Key::OpenCurlyBracket,
        "}" | "closecurlybracket" => Key::CloseCurlyBracket,
        "`" | "backtick" => Key::Backtick,
        "-" | "minus" => Key::Minus,
        "." | "period" => Key::Period,
        "+" | "plus" => Key::Plus,
        "=" | "equals" => Key::Equals,
        ";" | "semicolon" => Key::Semicolon,
        "'" | "quote" => Key::Quote,
        "0" => Key::Num0,
        "1" => Key::Num1,
        "2" => Key::Num2,
        "3" => Key::Num3,
        "4" => Key::Num4,
        "5" => Key::Num5,
        "6" => Key::Num6,
        "7" => Key::Num7,
        "8" => Key::Num8,
        "9" => Key::Num9,
        "a" => Key::A,
        "b" => Key::B,
        "c" => Key::C,
        "d" => Key::D,
        "e" => Key::E,
        "f" => Key::F,
        "g" => Key::G,
        "h" => Key::H,
        "i" => Key::I,
        "j" => Key::J,
        "k" => Key::K,
        "l" => Key::L,
        "m" => Key::M,
        "n" => Key::N,
        "o" => Key::O,
        "p" => Key::P,
        "q" => Key::Q,
        "r" => Key::R,
        "s" => Key::S,
        "t" => Key::T,
        "u" => Key::U,
        "v" => Key::V,
        "w" => Key::W,
        "x" => Key::X,
        "y" => Key::Y,
        "z" => Key::Z,
        "f1" => Key::F1,
        "f2" => Key::F2,
        "f3" => Key::F3,
        "f4" => Key::F4,
        "f5" => Key::F5,
        "f6" => Key::F6,
        "f7" => Key::F7,
        "f8" => Key::F8,
        "f9" => Key::F9,
        "f10" => Key::F10,
        "f11" => Key::F11,
        "f12" => Key::F12,
        _ => return None,
    })
}

pub fn key_label(key: Key) -> String {
    match key {
        Key::ArrowLeft => "←".into(),
        Key::ArrowRight => "→".into(),
        Key::ArrowUp => "↑".into(),
        Key::ArrowDown => "↓".into(),
        Key::PageUp => "Page Up".into(),
        Key::PageDown => "Page Down".into(),
        Key::Num0 => "0".into(),
        Key::Num1 => "1".into(),
        Key::Num2 => "2".into(),
        Key::Num3 => "3".into(),
        Key::Num4 => "4".into(),
        Key::Num5 => "5".into(),
        Key::Num6 => "6".into(),
        Key::Num7 => "7".into(),
        Key::Num8 => "8".into(),
        Key::Num9 => "9".into(),
        Key::OpenBracket => "[".into(),
        Key::CloseBracket => "]".into(),
        Key::OpenCurlyBracket => "{".into(),
        Key::CloseCurlyBracket => "}".into(),
        Key::Comma => ",".into(),
        Key::Period => ".".into(),
        Key::Minus => "−".into(),
        Key::Plus => "+".into(),
        Key::Equals => "=".into(),
        Key::Escape => "Esc".into(),
        Key::Delete => "Delete".into(),
        _ => format!("{key:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_editing_keys_stay_with_the_text_box() {
        let ctrl = |key| Shortcut { key, command: true, shift: false, alt: false };
        assert!(!ctrl(Key::A).works_while_typing());
        assert!(!ctrl(Key::Z).works_while_typing());
        assert!(!Shortcut { key: Key::Z, command: true, shift: true, alt: false }.works_while_typing());
        assert!(ctrl(Key::S).works_while_typing());
        assert!(ctrl(Key::P).works_while_typing());
        assert!(Shortcut { key: Key::F5, command: false, shift: false, alt: false }.works_while_typing());
    }

    #[test]
    fn defaults_and_overrides_round_trip() {
        let f5 = parse_shortcut("F5").unwrap();
        assert_eq!(f5.key, Key::F5);
        assert_eq!(f5.label(), "F5");
        let export = parse_shortcut("Ctrl+Shift+E").unwrap();
        assert!(export.command && export.shift && !export.alt);
        assert_eq!(export.key, Key::E);
        assert_eq!(export.label(), if cfg!(target_os = "macos") { "Cmd+Shift+E" } else { "Ctrl+Shift+E" });
        assert_eq!(parse_shortcut("Page Down").unwrap().key, Key::PageDown);
        assert_eq!(parse_shortcut("]").unwrap().key, Key::CloseBracket);
        assert_eq!(parse_shortcut("+").unwrap().key, Key::Plus);

        let mut map = ShortcutMap::new();
        assert_eq!(binding_or_default(&map, "read_page", "F5"), Some(f5));
        map.insert("read_page".into(), Some(export));
        assert_eq!(binding_or_default(&map, "read_page", "F5"), Some(export));
        map.insert("read_page".into(), None);
        assert_eq!(binding_or_default(&map, "read_page", "F5"), None);
        let json = serde_json::to_string(&map).unwrap();
        let loaded: ShortcutMap = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded, map);
    }
}
