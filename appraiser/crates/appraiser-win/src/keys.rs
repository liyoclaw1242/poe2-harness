//! Virtual-key codes for the key plan and the hotkey (WN4).

use appraiser_shell::platform::{Hotkey, Key, KeyEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VIRTUAL_KEY, VK_C, VK_CONTROL,
    VK_MENU, VK_SHIFT,
};

pub fn vk_for(key: Key) -> VIRTUAL_KEY {
    match key {
        Key::Ctrl => VK_CONTROL,
        Key::Alt => VK_MENU,
        Key::Shift => VK_SHIFT,
        Key::C => VK_C,
    }
}

/// One INPUT per event of the plan, in order, for a single SendInput call.
pub fn inputs_for(plan: &[KeyEvent]) -> Vec<INPUT> {
    plan.iter()
        .map(|e| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk_for(e.key),
                    wScan: 0,
                    dwFlags: if e.down {
                        KEYBD_EVENT_FLAGS(0)
                    } else {
                        KEYEVENTF_KEYUP
                    },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        })
        .collect()
}

/// Virtual-key code of a hotkey's key: letters, digits and F1–F24.
pub fn vk_for_key_name(name: &str) -> Option<u32> {
    // the named keys of the chord parser's table (RB2)
    let named = [
        ("Space", 0x20),
        ("PageUp", 0x21),
        ("PageDown", 0x22),
        ("End", 0x23),
        ("Home", 0x24),
        ("Left", 0x25),
        ("Up", 0x26),
        ("Right", 0x27),
        ("Down", 0x28),
        ("Insert", 0x2D),
        ("Delete", 0x2E),
        ("Backquote", 0xC0),
        ("Minus", 0xBD),
        ("Equal", 0xBB),
        ("Backslash", 0xDC),
    ];
    if let Some((_, vk)) = named.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
        return Some(*vk);
    }
    let up = name.to_ascii_uppercase();
    let mut chars = up.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_uppercase() || c.is_ascii_digit() => Some(c as u32),
        _ => {
            let n: u32 = up.strip_prefix('F')?.parse().ok()?;
            (1..=24).contains(&n).then_some(0x70 + n - 1)
        }
    }
}

/// B6-2: `SendInput` returns how many events it inserted; fewer than planned means another
/// program or a privilege boundary blocked the input.
pub fn check_inserted(inserted: u32, planned: usize) -> Result<(), String> {
    if inserted as usize == planned {
        Ok(())
    } else {
        Err(format!("SendInput inserted {inserted} of {planned} events"))
    }
}

pub fn modifiers_for(h: &Hotkey) -> HOT_KEY_MODIFIERS {
    let mut m = MOD_NOREPEAT;
    if h.ctrl {
        m |= MOD_CONTROL;
    }
    if h.alt {
        m |= MOD_ALT;
    }
    if h.shift {
        m |= MOD_SHIFT;
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use appraiser_shell::keyplan::{key_plan, CopyMode};
    use appraiser_shell::platform::Modifiers;

    #[test]
    fn plan_to_inputs_and_key_names() {
        let plan = key_plan(
            Modifiers {
                ctrl: true,
                alt: false,
                shift: false,
            },
            CopyMode::Advanced,
        );
        let inputs = inputs_for(&plan);
        assert_eq!(inputs.len(), plan.len());
        // SAFETY: `ki` is the field written by `inputs_for` for INPUT_KEYBOARD entries.
        let first = unsafe { inputs[0].Anonymous.ki };
        assert_eq!(first.wVk, VK_MENU);
        assert_eq!(first.dwFlags, KEYBD_EVENT_FLAGS(0));
        assert_eq!(vk_for_key_name("D"), Some(0x44));
        assert_eq!(vk_for_key_name("F5"), Some(0x74));
        assert_eq!(vk_for_key_name("F25"), None);
        assert_eq!(vk_for_key_name("Space"), Some(0x20));
        assert_eq!(check_inserted(4, 4), Ok(()));
        assert_eq!(
            check_inserted(0, 4),
            Err("SendInput inserted 0 of 4 events".to_string())
        );
        for k in appraiser_shell::settings::key_names() {
            assert!(vk_for_key_name(&k).is_some(), "{k}");
        }
        assert_eq!(vk_for_key_name("Enter"), None);
        let m = modifiers_for(&Hotkey {
            ctrl: true,
            alt: false,
            shift: true,
            key: "D".into(),
        });
        assert_eq!(m, MOD_NOREPEAT | MOD_CONTROL | MOD_SHIFT);
    }
}
