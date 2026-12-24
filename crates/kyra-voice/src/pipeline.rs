//! The listening loop, independent of Windows.
//!
//! ```text
//! awake:   phrase list = wake words + stop words
//!            wake word  → host.on_wake() → dictate one sentence → host.heard(sentence)
//!            stop word  → host.heard("stop") (only above stop_confidence while speaking)
//!            Kyra's reply ends with "?" → dictate the answer without a wake word
//! asleep:  phrase list = wake-up words only → host.heard(phrase)
//! mic off: nothing is listened to; checks again every 300 ms
//! push-to-talk: cancels the current listen and dictates straight away
//! ```

use crate::{SpeechIn, VoiceError, VoiceSettings, WakeWord};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// What the core is doing, as the voice loop needs to know it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Awake,
    Speaking,
    Asleep,
    /// "Stop listening": the microphone is closed.
    MicOff,
    /// Kyra is shutting down.
    Quit,
}

/// The core, as seen from the voice loop.
pub trait VoiceHost: Send + Sync {
    fn mode(&self) -> Mode;
    /// A wake word was heard: show "listening" and warm the brain.
    fn on_wake(&self);
    /// Hand an utterance to the core. Returns true when Kyra's reply asks a question.
    fn heard(&self, text: &str) -> bool;
    /// A voice problem the user should hear about once.
    fn on_error(&self, error: &VoiceError);
    /// Dictation ended without a sentence; go back to idle.
    fn on_idle(&self) {}
}

/// Lets the hotkey ask for dictation now.
#[derive(Clone)]
pub struct PushToTalk {
    flag: Arc<AtomicBool>,
    cancel: Arc<dyn crate::ListenCanceller>,
}

impl PushToTalk {
    pub fn press(&self) {
        self.flag.store(true, Ordering::SeqCst);
        self.cancel.cancel();
    }
}

pub struct VoiceLoop {
    wake: Box<dyn WakeWord>,
    dictation: Box<dyn SpeechIn>,
    settings: VoiceSettings,
    push: Arc<AtomicBool>,
    reported: Vec<VoiceError>,
}

impl VoiceLoop {
    pub fn new(
        wake: Box<dyn WakeWord>,
        dictation: Box<dyn SpeechIn>,
        settings: VoiceSettings,
    ) -> Self {
        Self {
            wake,
            dictation,
            settings: settings.expanded(),
            push: Arc::new(AtomicBool::new(false)),
            reported: Vec::new(),
        }
    }

    pub fn push_to_talk(&self) -> PushToTalk {
        PushToTalk {
            flag: self.push.clone(),
            cancel: self.wake.canceller(),
        }
    }

    fn report(&mut self, host: &dyn VoiceHost, error: VoiceError) {
        if error.is_transient() || self.reported.contains(&error) {
            return;
        }
        host.on_error(&error);
        self.reported.push(error);
    }

    fn dictate(&mut self, host: &dyn VoiceHost) -> bool {
        match self.dictation.listen_once() {
            Ok(h) if !h.text.trim().is_empty() => host.heard(h.text.trim()),
            Ok(_) => {
                host.on_idle();
                false
            }
            Err(e) => {
                host.on_idle();
                self.report(host, e);
                false
            }
        }
    }

    /// Waits until Kyra has finished speaking (at most 30 s), for follow-up answers.
    fn wait_until_quiet(host: &dyn VoiceHost) {
        let start = Instant::now();
        while host.mode() == Mode::Speaking && start.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// One pass of the loop. Returns false when Kyra is quitting.
    pub fn step(&mut self, host: &dyn VoiceHost) -> bool {
        let mode = host.mode();
        match mode {
            Mode::Quit => return false,
            Mode::MicOff => {
                std::thread::sleep(Duration::from_millis(300));
                return true;
            }
            _ => {}
        }
        if self.push.swap(false, Ordering::SeqCst) {
            host.on_wake();
            self.converse(host);
            return true;
        }
        let phrases: Vec<String> = if mode == Mode::Asleep {
            self.settings.wake_up_words.clone()
        } else {
            self.settings
                .wake_words
                .iter()
                .chain(&self.settings.stop_words)
                .cloned()
                .collect()
        };
        if let Err(e) = self.wake.set_phrases(&phrases) {
            self.report(host, e);
            std::thread::sleep(Duration::from_secs(2));
            return true;
        }
        let heard = match self.wake.wait() {
            Ok(h) => h,
            Err(VoiceError::Cancelled) => return true, // push-to-talk or mode change
            Err(e) => {
                let transient = e.is_transient();
                self.report(host, e);
                if !transient {
                    std::thread::sleep(Duration::from_secs(2));
                }
                return true;
            }
        };
        let text = heard.text.trim().to_lowercase();
        let now = host.mode();
        if now == Mode::Asleep {
            if self.settings.wake_up_words.contains(&text) {
                host.heard(&text);
            }
            return true;
        }
        if self.settings.stop_words.contains(&text) {
            // While speaking, Kyra's own voice can sound like "stop": demand more confidence.
            if now != Mode::Speaking || heard.confidence >= self.settings.stop_confidence {
                host.heard(&text);
            }
            return true;
        }
        if self.settings.wake_words.contains(&text)
            && heard.confidence >= self.settings.wake_confidence
        {
            // Kyra saying its own name must not wake it.
            if now == Mode::Speaking {
                return true;
            }
            host.on_wake();
            self.converse(host);
        }
        true
    }

    /// Dictates a sentence, then keeps listening for answers while Kyra asks questions.
    fn converse(&mut self, host: &dyn VoiceHost) {
        let mut asked = self.dictate(host);
        let mut turns = 0;
        while asked && self.settings.follow_up && turns < 3 {
            Self::wait_until_quiet(host);
            if host.mode() != Mode::Awake {
                break;
            }
            asked = self.dictate(host);
            turns += 1;
        }
    }

    /// Runs until the host says Kyra is quitting.
    pub fn run(&mut self, host: &dyn VoiceHost) {
        while self.step(host) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Heard, ListenCanceller};
    use std::collections::VecDeque;
    use std::sync::Mutex;

    struct NoCancel;
    impl ListenCanceller for NoCancel {
        fn cancel(&self) {}
    }

    struct Script(VecDeque<Result<Heard, VoiceError>>);
    fn heard(text: &str, confidence: f32) -> Result<Heard, VoiceError> {
        Ok(Heard {
            text: text.into(),
            confidence,
        })
    }

    impl WakeWord for Script {
        fn set_phrases(&mut self, _p: &[String]) -> Result<(), VoiceError> {
            Ok(())
        }
        fn wait(&mut self) -> Result<Heard, VoiceError> {
            self.0.pop_front().unwrap_or(Err(VoiceError::Silence))
        }
        fn canceller(&self) -> Arc<dyn ListenCanceller> {
            Arc::new(NoCancel)
        }
    }
    impl SpeechIn for Script {
        fn listen_once(&mut self) -> Result<Heard, VoiceError> {
            self.0.pop_front().unwrap_or(Err(VoiceError::Silence))
        }
        fn canceller(&self) -> Arc<dyn ListenCanceller> {
            Arc::new(NoCancel)
        }
    }

    #[derive(Default)]
    struct Host {
        mode: Mutex<Option<Mode>>,
        heard: Mutex<Vec<String>>,
        errors: Mutex<Vec<VoiceError>>,
        woke: Mutex<u32>,
    }
    impl Host {
        fn with(mode: Mode) -> Self {
            let h = Host::default();
            *h.mode.lock().unwrap() = Some(mode);
            h
        }
    }
    impl VoiceHost for Host {
        fn mode(&self) -> Mode {
            self.mode.lock().unwrap().unwrap_or(Mode::Awake)
        }
        fn on_wake(&self) {
            *self.woke.lock().unwrap() += 1;
        }
        fn heard(&self, text: &str) -> bool {
            self.heard.lock().unwrap().push(text.into());
            text == "shut down my computer"
        }
        fn on_error(&self, e: &VoiceError) {
            self.errors.lock().unwrap().push(e.clone());
        }
    }

    fn voice(
        wake: Vec<Result<Heard, VoiceError>>,
        said: Vec<Result<Heard, VoiceError>>,
    ) -> VoiceLoop {
        VoiceLoop::new(
            Box::new(Script(wake.into())),
            Box::new(Script(said.into())),
            VoiceSettings::default(),
        )
    }

    #[test]
    fn wake_word_then_sentence() {
        let mut v = voice(
            vec![heard("hey kyra", 0.9)],
            vec![heard("what time is it", 0.8)],
        );
        let host = Host::default();
        v.step(&host);
        assert_eq!(*host.woke.lock().unwrap(), 1);
        assert_eq!(*host.heard.lock().unwrap(), vec!["what time is it"]);
    }

    #[test]
    fn question_gets_a_follow_up_without_wake_word() {
        let mut v = voice(
            vec![heard("kyra", 0.9)],
            vec![heard("shut down my computer", 0.9), heard("no", 0.9)],
        );
        let host = Host::default();
        v.step(&host);
        assert_eq!(
            *host.heard.lock().unwrap(),
            vec!["shut down my computer", "no"]
        );
    }

    #[test]
    fn own_voice_does_not_wake_or_stop_weakly() {
        let mut v = voice(
            vec![heard("kyra", 0.95), heard("stop", 0.5), heard("stop", 0.9)],
            vec![],
        );
        let host = Host::with(Mode::Speaking);
        v.step(&host);
        v.step(&host);
        assert!(
            host.heard.lock().unwrap().is_empty(),
            "name and weak stop are ignored while speaking"
        );
        v.step(&host);
        assert_eq!(*host.heard.lock().unwrap(), vec!["stop"]);
    }

    #[test]
    fn asleep_hears_only_wake_up() {
        let mut v = voice(vec![heard("hey kyra", 0.9), heard("wake up", 0.9)], vec![]);
        let host = Host::with(Mode::Asleep);
        v.step(&host);
        v.step(&host);
        assert_eq!(*host.heard.lock().unwrap(), vec!["wake up"]);
        assert_eq!(*host.woke.lock().unwrap(), 0);
    }

    #[test]
    fn errors_are_reported_once() {
        let mut v = voice(
            vec![heard("kyra", 0.9), heard("kyra", 0.9)],
            vec![
                Err(VoiceError::OnlineSpeechOff),
                Err(VoiceError::OnlineSpeechOff),
            ],
        );
        let host = Host::default();
        v.step(&host);
        v.step(&host);
        assert_eq!(host.errors.lock().unwrap().len(), 1);
    }

    #[test]
    fn push_to_talk_skips_the_wake_word() {
        let mut v = voice(vec![], vec![heard("open notepad", 0.9)]);
        let host = Host::default();
        v.push_to_talk().press();
        v.step(&host);
        assert_eq!(*host.heard.lock().unwrap(), vec!["open notepad"]);
    }

    #[test]
    fn quit_ends_the_loop() {
        let mut v = voice(vec![], vec![]);
        assert!(!v.step(&Host::with(Mode::Quit)));
    }
}
