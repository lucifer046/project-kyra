//! Lifecycle words, matched exactly on the whole cleaned utterance before anything else, so
//! they work offline and can never be classified as something else. Ported from the Python
//! `core/voice_control.py` phrase tables (V22). The sets are disjoint; a test asserts it.

/// What a lifecycle phrase asks Kyra itself to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lifecycle {
    /// Stop talking now (barge-in). Never closes anything.
    Interrupt,
    /// Close the microphone and change nothing else.
    PauseListening,
    ResumeListening,
    /// Standby: Kyra stays alive and stops doing anything on its own.
    Sleep,
    Wake,
    /// End Kyra's process. Always confirmation-gated.
    Quit,
}

pub(crate) const INTERRUPT: &[&str] = &[
    "stop",
    "wait",
    "hold",
    "hold on",
    "hold up",
    "stop talking",
    "stop speaking",
    "wait a second",
    "wait a minute",
    "hold on a second",
    "shut up",
    "pause",
    "quiet",
    "be quiet",
    "silence",
    "enough",
    "cancel",
    "nevermind",
    "never mind",
    "stop kyra",
    "kyra stop",
    "रुको",
    "रुक",
    "ठहरो",
    "बस",
    "चुप",
    "स्टॉप",
    "वेट",
    "होल्ड",
    "रुको जरा",
];

pub(crate) const PAUSE_LISTENING: &[&str] = &[
    "stop listening",
    "stop listening to me",
    "pause listening",
    "pause the microphone",
    "pause the mic",
    "mute the microphone",
    "mute the mic",
    "stop hearing me",
    "close the microphone",
    "close the mic",
    "mute listening",
    "dont listen",
    "do not listen",
    "stop hearing",
    "stop listening now",
    "kyra stop listening",
    "stop listening kyra",
    "turn off listening",
    "turn listening off",
    "turn off the listening",
    "turn off your ears",
    "stop the microphone",
    "turn off the microphone",
    "turn off mic",
    "turn off the mic",
];

pub(crate) const RESUME_LISTENING: &[&str] = &[
    "start listening",
    "resume listening",
    "listen again",
    "listen to me",
    "open the microphone",
    "open the mic",
    "unmute the microphone",
    "unmute the mic",
    "turn on listening",
    "turn listening on",
    "turn on the microphone",
    "turn on the mic",
    "start the microphone",
    "keep listening",
];

pub(crate) const SLEEP: &[&str] = &[
    "go to sleep",
    "sleep kyra",
    "kyra sleep",
    "kyra go to sleep",
    "go to standby",
    "stand by",
    "take a nap",
    "go quiet",
    "go idle",
    "put kyra to sleep",
    "put yourself to sleep",
    "enter sleep mode",
    "sleep mode",
    "go into sleep mode",
    "kyra go into sleep mode",
    "kyra enter sleep mode",
];

pub(crate) const WAKE: &[&str] = &[
    "wake up",
    "wake",
    "wake kyra",
    "kyra wake up",
    "wake up kyra",
    "are you there",
    "come back",
    "kyra wake",
    "wake up now",
    "exit sleep mode",
    "leave sleep mode",
];

pub(crate) const QUIT: &[&str] = &[
    "exit",
    "quit",
    "goodbye kyra",
    "bye kyra",
    "shutdown kyra",
    "shut down kyra",
    "kyra shutdown",
    "kyra shut down",
    "turn off kyra",
    "kyra turn off",
    "close kyra",
    "kill kyra",
    "terminate kyra",
    "shut yourself down",
    "turn yourself off",
    "shut yourself off",
    "turn off your engine",
    "turn off the engine",
    "shut down your engine",
    "shut down the engine",
    "stop your engine",
    "power down kyra",
    "exit kyra",
    "quit kyra",
    "shut down",
    "shutdown",
    "end kyra",
    "kyra stop running",
    "shutdown the engine",
    "turn the engine off",
    "kyra turn the engine off",
    "turn off the kyra engine",
    "shut down the kyra engine",
    "kyra shut down the engine",
    "close the engine",
    "end the engine",
    "kill the engine",
];

/// Matches the whole cleaned utterance. `text` must already be lowercased and cleaned; the
/// leading "hey"/"okay" and trailing "please" are tolerated, the name "kyra" is kept.
pub fn match_lifecycle(text: &str) -> Option<Lifecycle> {
    let mut t = text.trim();
    for f in ["hey ", "okay ", "ok ", "please "] {
        t = t.strip_prefix(f).unwrap_or(t);
    }
    t = t.strip_suffix(" please").unwrap_or(t);
    let candidates = [t.to_owned(), t.replace("kyra ", "").replace(" kyra", "")];
    for c in &candidates {
        let c = c.as_str();
        // Order matters only for safety: the interrupt reading wins over anything stronger.
        if INTERRUPT.contains(&c) {
            return Some(Lifecycle::Interrupt);
        }
        if PAUSE_LISTENING.contains(&c) {
            return Some(Lifecycle::PauseListening);
        }
        if RESUME_LISTENING.contains(&c) {
            return Some(Lifecycle::ResumeListening);
        }
        if SLEEP.contains(&c) {
            return Some(Lifecycle::Sleep);
        }
        if WAKE.contains(&c) {
            return Some(Lifecycle::Wake);
        }
    }
    // Quit is checked on the text as said, so "stop kyra" (an interrupt) never reaches it.
    if QUIT.contains(&t) {
        return Some(Lifecycle::Quit);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_disjoint() {
        let tables = [
            INTERRUPT,
            PAUSE_LISTENING,
            RESUME_LISTENING,
            SLEEP,
            WAKE,
            QUIT,
        ];
        for (i, a) in tables.iter().enumerate() {
            for b in tables.iter().skip(i + 1) {
                for phrase in a.iter() {
                    assert!(!b.contains(phrase), "{phrase:?} is in two tables");
                }
            }
        }
    }

    #[test]
    fn basics() {
        assert_eq!(match_lifecycle("stop"), Some(Lifecycle::Interrupt));
        assert_eq!(match_lifecycle("stop kyra"), Some(Lifecycle::Interrupt));
        assert_eq!(
            match_lifecycle("stop listening"),
            Some(Lifecycle::PauseListening)
        );
        assert_eq!(match_lifecycle("kyra go to sleep"), Some(Lifecycle::Sleep));
        assert_eq!(match_lifecycle("wake up"), Some(Lifecycle::Wake));
        assert_eq!(match_lifecycle("exit"), Some(Lifecycle::Quit));
        assert_eq!(match_lifecycle("shut down"), Some(Lifecycle::Quit));
    }

    #[test]
    fn computer_shutdown_is_not_lifecycle() {
        assert_eq!(match_lifecycle("shut down my computer"), None);
        assert_eq!(match_lifecycle("turn off the wifi"), None);
    }
}
