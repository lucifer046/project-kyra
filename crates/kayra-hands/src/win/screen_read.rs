//! Reading the screen without sending a picture anywhere.
//!
//! "What's on my screen?" reads the window you're using through UI Automation, the same tree
//! a screen reader uses: the title, text, buttons, links and field contents (never a password
//! field). When an app exposes too little text (games, some old or custom-drawn apps), Windows'
//! own offline OCR reads the window's pixels instead. Nothing leaves the PC except the text
//! the brain gets to answer you.
//!
//! "Click Submit" presses a control by its name through UI Automation (Invoke, Toggle or
//! Select), never by guessing coordinates. The safety gate has already checked the name:
//! delete, send, pay and similar ask first, and shopping steps are refused.

use super::util::com;
use super::windows_ctl::{current_window, hwnd_of};
use kayra_policy::ActionResult;
use windows::Win32::Foundation::RECT;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
    IUIAutomationSelectionItemPattern, IUIAutomationTogglePattern, IUIAutomationValuePattern,
    TreeScope_Descendants, UIA_ButtonControlTypeId, UIA_CONTROLTYPE_ID, UIA_CheckBoxControlTypeId,
    UIA_DocumentControlTypeId, UIA_EditControlTypeId, UIA_HyperlinkControlTypeId,
    UIA_InvokePatternId, UIA_ListItemControlTypeId, UIA_MenuItemControlTypeId,
    UIA_RadioButtonControlTypeId, UIA_SelectionItemPatternId, UIA_TabItemControlTypeId,
    UIA_TextControlTypeId, UIA_TogglePatternId, UIA_TreeItemControlTypeId, UIA_ValuePatternId,
};
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

/// Most elements read from one window, and most characters returned.
const MAX_ELEMENTS: i32 = 800;
const MAX_CHARS: usize = 8000;
/// Below this much text from UI Automation, OCR reads the pixels too.
const OCR_BELOW: usize = 60;

const KINDS: &[(UIA_CONTROLTYPE_ID, &str)] = &[
    (UIA_ButtonControlTypeId, "button"),
    (UIA_TextControlTypeId, "text"),
    (UIA_EditControlTypeId, "field"),
    (UIA_DocumentControlTypeId, "document"),
    (UIA_HyperlinkControlTypeId, "link"),
    (UIA_MenuItemControlTypeId, "menu item"),
    (UIA_CheckBoxControlTypeId, "check box"),
    (UIA_RadioButtonControlTypeId, "option"),
    (UIA_TabItemControlTypeId, "tab"),
    (UIA_ListItemControlTypeId, "list item"),
    (UIA_TreeItemControlTypeId, "tree item"),
];

/// Controls a "click" may press.
const PRESSABLE: &[UIA_CONTROLTYPE_ID] = &[
    UIA_ButtonControlTypeId,
    UIA_HyperlinkControlTypeId,
    UIA_MenuItemControlTypeId,
    UIA_CheckBoxControlTypeId,
    UIA_RadioButtonControlTypeId,
    UIA_TabItemControlTypeId,
    UIA_ListItemControlTypeId,
    UIA_TreeItemControlTypeId,
];

fn kind_name(id: UIA_CONTROLTYPE_ID) -> Option<&'static str> {
    KINDS.iter().find(|(k, _)| *k == id).map(|(_, n)| *n)
}

fn automation() -> windows::core::Result<IUIAutomation> {
    com();
    // SAFETY: creating the system UI Automation object on a COM-initialised thread.
    unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }
}

/// Every visible element of the window, as (control type, name, value).
fn elements(
    raw: isize,
) -> windows::core::Result<Vec<(IUIAutomationElement, UIA_CONTROLTYPE_ID, String)>> {
    let automation = automation()?;
    // SAFETY: COM calls on interfaces we own; every result is checked.
    unsafe {
        let root = automation.ElementFromHandle(hwnd_of(raw))?;
        let condition = automation.CreateTrueCondition()?;
        let all = root.FindAll(TreeScope_Descendants, &condition)?;
        let count = all.Length()?.min(MAX_ELEMENTS);
        let mut out = Vec::new();
        for i in 0..count {
            let Ok(e) = all.GetElement(i) else { continue };
            if e.CurrentIsOffscreen().map(|b| b.as_bool()).unwrap_or(false) {
                continue;
            }
            let kind = e.CurrentControlType().unwrap_or_default();
            let name = e.CurrentName().map(|b| b.to_string()).unwrap_or_default();
            out.push((e, kind, name.trim().to_owned()));
        }
        Ok(out)
    }
}

/// The text a field or document holds, never for a password field.
fn value_of(e: &IUIAutomationElement) -> Option<String> {
    // SAFETY: COM calls on an element we hold.
    unsafe {
        if e.CurrentIsPassword().map(|b| b.as_bool()).unwrap_or(true) {
            return None;
        }
        let pattern: IUIAutomationValuePattern = e.GetCurrentPatternAs(UIA_ValuePatternId).ok()?;
        let value = pattern.CurrentValue().ok()?.to_string();
        let value = value.trim();
        (!value.is_empty()).then(|| value.chars().take(1500).collect())
    }
}

fn uia_lines(raw: isize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let Ok(all) = elements(raw) else {
        return lines;
    };
    for (e, kind, name) in all {
        let Some(kind_label) = kind_name(kind) else {
            continue;
        };
        let mut line = String::new();
        if !name.is_empty() {
            line = format!("{kind_label}: {name}");
        }
        if (kind == UIA_EditControlTypeId || kind == UIA_DocumentControlTypeId)
            && let Some(v) = value_of(&e)
        {
            line = if line.is_empty() {
                format!("{kind_label}: {v}")
            } else {
                format!("{line} = {v}")
            };
        }
        if !line.is_empty() && !lines.contains(&line) {
            lines.push(line);
        }
    }
    lines
}

/// Windows' offline OCR over the window's pixels.
fn ocr(raw: isize) -> Option<String> {
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Security::Cryptography::CryptographicBuffer;

    let mut rect = RECT::default();
    // SAFETY: reads the window's rectangle into a local.
    unsafe { GetWindowRect(hwnd_of(raw), &mut rect) }.ok()?;
    let max = OcrEngine::MaxImageDimension().ok()? as i32;
    let w = (rect.right - rect.left).min(max);
    let h = (rect.bottom - rect.top).min(max);
    let pixels = super::screen::grab(rect.left, rect.top, w, h)?;
    let buffer = CryptographicBuffer::CreateFromByteArray(&pixels).ok()?;
    let bitmap =
        SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, w, h).ok()?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().ok()?;
    let result = engine.RecognizeAsync(&bitmap).ok()?.join().ok()?;
    let text = result.Text().ok()?.to_string();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// "What's on my screen?": the window you're using, as text.
pub fn read() -> ActionResult {
    let Some(win) = current_window() else {
        return ActionResult::failed("I can't tell which window you're looking at.");
    };
    let mut out = format!("Window: {} ({})\n", win.title, win.process);
    let lines = uia_lines(win.hwnd);
    let body: usize = lines.iter().map(String::len).sum();
    for line in &lines {
        if out.len() + line.len() > MAX_CHARS {
            out.push_str("(more not shown)\n");
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    if body < OCR_BELOW {
        match ocr(win.hwnd) {
            Some(text) => {
                out.push_str("Text read from the window's pixels (OCR):\n");
                out.push_str(&text.chars().take(MAX_CHARS).collect::<String>());
            }
            None if lines.is_empty() => {
                return ActionResult::not_found(format!(
                    "I can see {}, but it doesn't show me any text.",
                    super::windows_ctl::short_title(&win.title)
                ));
            }
            None => {}
        }
    }
    ActionResult::ok(out.trim_end().to_owned())
}

/// "Click Submit": presses the named control in the window you're using.
pub fn click(name: &str) -> ActionResult {
    let want = name.trim().to_lowercase();
    if want.is_empty() {
        return ActionResult::failed("What should I click?");
    }
    let Some(win) = current_window() else {
        return ActionResult::failed("I can't tell which window you're looking at.");
    };
    let Ok(all) = elements(win.hwnd) else {
        return ActionResult::failed("That window doesn't let me read its buttons.");
    };
    let pressable: Vec<_> = all
        .into_iter()
        .filter(|(_, kind, n)| PRESSABLE.contains(kind) && !n.is_empty())
        .collect();
    let pick = pressable
        .iter()
        .find(|(_, _, n)| n.to_lowercase() == want)
        .or_else(|| {
            pressable
                .iter()
                .find(|(_, _, n)| n.to_lowercase().starts_with(&want))
        })
        .or_else(|| {
            pressable
                .iter()
                .find(|(_, _, n)| n.to_lowercase().contains(&want))
        });
    let Some((e, _, label)) = pick else {
        return ActionResult::not_found(format!(
            "I can't find {name} in {}. Ask me what's on the screen to hear the names.",
            super::windows_ctl::short_title(&win.title)
        ));
    };
    // SAFETY: COM calls on an element we hold.
    let pressed = unsafe {
        if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
            p.Invoke().is_ok()
        } else if let Ok(p) =
            e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
        {
            p.Toggle().is_ok()
        } else if let Ok(p) =
            e.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
        {
            p.Select().is_ok()
        } else {
            false
        }
    };
    if pressed {
        ActionResult::ok(format!("Clicked {label}."))
    } else {
        ActionResult::failed(format!(
            "I found {label}, but it can't be pressed that way."
        ))
    }
}
