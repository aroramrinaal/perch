//! A key as macOS reports it, as Rune takes it.

use perch::Modifiers;
use rune::{Key, KeyEvent, Mods};

pub(crate) fn event(code: u16, text: &str, held: Modifiers) -> Option<KeyEvent> {
    let key = match code {
        36 | 76 => Key::Enter,
        48 => Key::Tab,
        51 => Key::Backspace,
        53 => Key::Escape,
        115 => Key::Home,
        116 => Key::PageUp,
        117 => Key::Delete,
        119 => Key::End,
        121 => Key::PageDown,
        123 => Key::Left,
        124 => Key::Right,
        125 => Key::Down,
        126 => Key::Up,
        _ => {
            let typed = text.chars().next().filter(|c| !c.is_control())?;
            if held.command && typed != ' ' {
                Key::Command(typed.to_ascii_lowercase())
            } else {
                Key::Text(text.to_owned())
            }
        }
    };
    let mods = Mods {
        shift: held.shift,
        ctrl: held.control,
        alt: held.option,
        cmd: held.command,
        ..Mods::default()
    };
    Some(KeyEvent { key, mods })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forwards_navigation_and_modifiers() {
        let held = Modifiers {
            shift: true,
            ..Default::default()
        };
        let event = event(123, "", held).unwrap();
        assert!(matches!(event.key, Key::Left));
        assert!(event.mods.shift);
    }

    #[test]
    fn preserves_text_and_normalizes_commands() {
        let plain = Modifiers::default();
        assert!(matches!(event(0, "é", plain).unwrap().key, Key::Text(ref s) if s == "é"));
        assert!(event(0, "", plain).is_none());
        let command = Modifiers {
            command: true,
            ..plain
        };
        assert!(matches!(
            event(0, "K", command).unwrap().key,
            Key::Command('k')
        ));
    }
}
