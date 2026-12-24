//! Keyboard input through SendInput: media keys, hotkeys and typing Unicode text.

use kayra_policy::ActionResult;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, SendInput, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END,
    VK_ESCAPE, VK_F4, VK_HOME, VK_LEFT, VK_LWIN, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE,
    VK_MEDIA_PREV_TRACK, VK_MENU, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};

pub enum MediaKey {
    PlayPause,
    Next,
    Previous,
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn unicode(unit: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: unit,
                dwFlags: if up {
                    KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
                } else {
                    KEYEVENTF_UNICODE
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send(inputs: &[INPUT]) -> bool {
    if inputs.is_empty() {
        return true;
    }
    // SAFETY: the slice of fully initialised INPUT structs outlives the call.
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    sent as usize == inputs.len()
}

pub fn media_key(k: MediaKey) -> crate::Outcome {
    let (vk, said) = match k {
        MediaKey::PlayPause => (VK_MEDIA_PLAY_PAUSE, "Done."),
        MediaKey::Next => (VK_MEDIA_NEXT_TRACK, "Next track."),
        MediaKey::Previous => (VK_MEDIA_PREV_TRACK, "Previous track."),
    };
    if send(&[key(vk, false), key(vk, true)]) {
        ActionResult::ok(said).into()
    } else {
        ActionResult::failed("Windows blocked the media key.").into()
    }
}

fn parse_key(name: &str) -> Option<VIRTUAL_KEY> {
    Some(match name {
        "ctrl" | "control" => VK_CONTROL,
        "shift" => VK_SHIFT,
        "alt" => VK_MENU,
        "win" | "windows" | "super" => VK_LWIN,
        "enter" | "return" => VK_RETURN,
        "tab" => VK_TAB,
        "esc" | "escape" => VK_ESCAPE,
        "space" => VK_SPACE,
        "backspace" => VK_BACK,
        "delete" | "del" => VK_DELETE,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        "home" => VK_HOME,
        "end" => VK_END,
        "f4" => VK_F4,
        s if s.len() == 1 => {
            let c = s.chars().next()?.to_ascii_uppercase();
            if c.is_ascii_alphanumeric() {
                VIRTUAL_KEY(c as u16)
            } else {
                return None;
            }
        }
        _ => return None,
    })
}

/// Presses a combination like "ctrl+c" or "win+d": modifiers down in order, released in
/// reverse.
pub fn hotkey(combo: &str) -> ActionResult {
    let keys: Option<Vec<VIRTUAL_KEY>> = combo
        .to_lowercase()
        .split('+')
        .map(|k| parse_key(k.trim()))
        .collect();
    let Some(keys) = keys.filter(|k| !k.is_empty()) else {
        return ActionResult::failed(format!("I don't know the key combination {combo}."));
    };
    let mut inputs: Vec<INPUT> = keys.iter().map(|k| key(*k, false)).collect();
    inputs.extend(keys.iter().rev().map(|k| key(*k, true)));
    if send(&inputs) {
        ActionResult::ok("Done.")
    } else {
        ActionResult::failed("Windows blocked the key press.")
    }
}

/// Types text into whatever has focus, as Unicode, so any language works.
pub fn type_text(text: &str) -> ActionResult {
    if text.is_empty() {
        return ActionResult::failed("There was nothing to type.");
    }
    let mut inputs = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        if unit == u16::from(b'\n') {
            inputs.push(key(VK_RETURN, false));
            inputs.push(key(VK_RETURN, true));
        } else {
            inputs.push(unicode(unit, false));
            inputs.push(unicode(unit, true));
        }
    }
    if send(&inputs) {
        ActionResult::ok("Typed it.")
    } else {
        ActionResult::failed(
            "Windows blocked the typing. An app running as administrator ignores input from normal apps.",
        )
    }
}
