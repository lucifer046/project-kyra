//! The core's state machine and broadcast bus. The UI, the orb, the tray and the log all read
//! the same events; nothing polls while Kayra is idle.

/// What Kayra is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    Listening,
    Thinking,
    Speaking,
    Asleep,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Idle => "idle",
            State::Listening => "listening",
            State::Thinking => "thinking",
            State::Speaking => "speaking",
            State::Asleep => "asleep",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    State(State),
    /// Text Kayra heard or was typed.
    Heard(String),
    /// Text Kayra says (spoken in milestone 3, printed and shown until then).
    Said(String),
    /// A safety-gate decision and its outcome, for the Actions screen.
    Action {
        key: String,
        risk: String,
        outcome: String,
    },
    /// Stop speaking now (barge-in).
    StopSpeaking,
    MicrophoneOpen(bool),
    TimerFinished(String),
    /// Ask the UI to show a surface: "orb", "bar" or "dashboard".
    ShowUi(String),
    /// Start listening now (orb click, hotkey from another process).
    PushToTalk,
    Quit,
}
