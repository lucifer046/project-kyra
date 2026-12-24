//! Kayra's voice.
//!
//! Three swappable engines, each behind its own trait, so Whisper, Kokoro or a better wake
//! word can replace the Windows defaults later without touching the rest of Kayra:
//!
//! * [`WakeWord`]: an offline phrase list ("Hey Kayra", "Kayra", stop words, wake words when
//!   asleep). Windows compiles the list locally; it works with Wi-Fi off.
//! * [`SpeechIn`]: dictation of one sentence. Windows' dictation uses Microsoft's online
//!   service and needs "Online speech recognition" on in Settings, Privacy, Speech.
//! * [`SpeechOut`]: Windows voices, sentence by sentence, stoppable at once.
//!
//! [`VoiceLoop`] ties them together and talks to the core through [`VoiceHost`], so the
//! listening logic is platform-independent and tested with fakes. The Windows engines live in
//! `win` (behind `cfg(windows)`) and are built by [`windows_engines`].
//!
//! Every phrase list and threshold comes from [`VoiceSettings`] (`[voice]` in config.toml),
//! not from code. Decision (2026-12-24): Windows voices only; no Kokoro download for now.

mod pipeline;
#[cfg(windows)]
mod win;

pub use pipeline::{Mode, PushToTalk, VoiceHost, VoiceLoop};
#[cfg(windows)]
pub use win::windows_engines;

use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// `[voice]` in config.toml. Every field is optional.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceSettings {
    /// Turn listening on at start-up. Typed commands always work.
    pub enabled: bool,
    /// Recognizer language tag, e.g. "en-IN". Empty: Windows' speech language.
    pub language: String,
    /// Phrases that start listening for a sentence.
    pub wake_words: Vec<String>,
    /// Phrases that stop Kayra talking. Matched with a higher confidence bar while it speaks,
    /// so its own voice from the speakers doesn't trigger them.
    pub stop_words: Vec<String>,
    /// Phrases heard while asleep (besides nothing else).
    pub wake_up_words: Vec<String>,
    /// 0..1. Minimum confidence for a wake word.
    pub wake_confidence: f32,
    /// 0..1. Minimum confidence for a stop word while Kayra is speaking.
    pub stop_confidence: f32,
    /// Silence that ends your sentence, in milliseconds.
    pub end_silence_ms: u64,
    /// Seconds to wait for you to start a sentence after the wake word.
    pub sentence_start_seconds: u64,
    /// Part of a Windows voice's name ("Heera", "Zira", "Kalpana"). Empty: the default voice.
    pub voice: String,
    /// Speaking rate, 0.5 to 2.0.
    pub rate: f64,
    /// After Kayra asks a question, listen for the answer without the wake word.
    pub follow_up: bool,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        let v = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect();
        Self {
            enabled: true,
            language: String::new(),
            wake_words: v(&["hey kayra", "kayra", "okay kayra", "hi kayra"]),
            stop_words: v(&[
                "stop",
                "kayra stop",
                "wait",
                "cancel",
                "stop talking",
                "be quiet",
            ]),
            wake_up_words: v(&[
                "wake up",
                "kayra wake up",
                "wake up kayra",
                "hey kayra wake up",
            ]),
            wake_confidence: 0.45,
            stop_confidence: 0.8,
            end_silence_ms: 800,
            sentence_start_seconds: 6,
            voice: String::new(),
            rate: 1.0,
            follow_up: true,
        }
    }
}

/// Why an engine could not run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceError {
    /// The app has no package identity and the API requires it.
    NeedsIdentity,
    /// Settings, Privacy, Speech: "Online speech recognition" is off.
    OnlineSpeechOff,
    /// The microphone is missing or Windows blocked access to it.
    Microphone,
    /// The language pack for the recognizer language isn't installed.
    Language(String),
    /// Listening was cancelled on purpose (push-to-talk, shutdown).
    Cancelled,
    /// Nothing was said before the timeout.
    Silence,
    Other(String),
}

impl VoiceError {
    /// What Kayra says once, when voice can't start.
    pub fn spoken(&self) -> String {
        match self {
            VoiceError::NeedsIdentity => {
                "Voice needs Kayra's development identity registered. Typed commands still work.".into()
            }
            VoiceError::OnlineSpeechOff => {
                "Dictation is off in Windows privacy settings, so I can only hear my short commands.".into()
            }
            VoiceError::Microphone => "I can't reach the microphone. Check Settings, Privacy, Microphone.".into(),
            VoiceError::Language(l) => format!("The {l} speech language isn't installed on this PC."),
            VoiceError::Cancelled | VoiceError::Silence => String::new(),
            VoiceError::Other(e) => format!("Voice didn't start: {e}"),
        }
    }

    /// Errors that mean "try again", not "voice is broken".
    pub fn is_transient(&self) -> bool {
        matches!(self, VoiceError::Cancelled | VoiceError::Silence)
    }
}

/// A recognised utterance.
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub text: String,
    /// 0..1.
    pub confidence: f32,
}

/// Stops speech from any thread. Each `stop()` bumps a generation; a sentence that started
/// under an older generation ends at once.
#[derive(Debug, Clone, Default)]
pub struct StopHandle(Arc<AtomicU64>);

impl StopHandle {
    pub fn stop(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
    pub fn generation(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// Cancels the current listen from any thread (push-to-talk, shutdown).
pub trait ListenCanceller: Send + Sync {
    fn cancel(&self);
}

/// Listens for a fixed list of phrases, offline.
pub trait WakeWord: Send {
    /// Replaces the phrase list. Recompiles only when the list changed.
    fn set_phrases(&mut self, phrases: &[String]) -> Result<(), VoiceError>;
    /// Blocks until one phrase is heard, the listen is cancelled, or a long silence passes.
    fn wait(&mut self) -> Result<Heard, VoiceError>;
    fn canceller(&self) -> Arc<dyn ListenCanceller>;
}

/// Takes one dictated sentence.
pub trait SpeechIn: Send {
    fn listen_once(&mut self) -> Result<Heard, VoiceError>;
    fn canceller(&self) -> Arc<dyn ListenCanceller>;
}

/// Speaks one sentence at a time. `speak` blocks until the sentence ends or is stopped.
pub trait SpeechOut: Send {
    fn speak(&mut self, sentence: &str) -> Result<(), VoiceError>;
    fn stop_handle(&self) -> StopHandle;
}

/// The three engines a voice setup needs.
pub struct Engines {
    pub wake: Box<dyn WakeWord>,
    pub dictation: Box<dyn SpeechIn>,
    pub voice: Box<dyn SpeechOut>,
}

/// Prints instead of speaking. Used on other platforms and in tests.
#[derive(Debug, Default)]
pub struct ConsoleOut {
    pub spoken: Vec<String>,
    stop: StopHandle,
}

impl SpeechOut for ConsoleOut {
    fn speak(&mut self, sentence: &str) -> Result<(), VoiceError> {
        self.spoken.push(sentence.to_owned());
        Ok(())
    }
    fn stop_handle(&self) -> StopHandle {
        self.stop.clone()
    }
}

/// Maps a Windows speech HRESULT to a [`VoiceError`] with an actionable meaning.
pub fn classify_hresult(code: u32, message: &str) -> VoiceError {
    match code {
        // SPERR_SPEECH_PRIVACY_POLICY_NOT_ACCEPTED
        0x8004_5509 => VoiceError::OnlineSpeechOff,
        // E_ACCESSDENIED: usually the microphone privacy switch.
        0x8007_0005 => VoiceError::Microphone,
        // APPMODEL_ERROR_NO_PACKAGE as an HRESULT, and "class not registered" for packaged-only APIs.
        0x8007_3D54 | 0x8004_0154 => VoiceError::NeedsIdentity,
        // SPERR_NOT_FOUND / language not supported.
        0x8004_5503 | 0x8004_5508 => VoiceError::Language(message.to_owned()),
        // E_ABORT / ERROR_CANCELLED: our own cancel.
        0x8000_4004 | 0x8007_04C7 => VoiceError::Cancelled,
        _ => VoiceError::Other(format!("0x{code:08X} {message}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hresults_map_to_actions() {
        assert_eq!(
            classify_hresult(0x8004_5509, ""),
            VoiceError::OnlineSpeechOff
        );
        assert_eq!(classify_hresult(0x8007_0005, ""), VoiceError::Microphone);
        assert_eq!(classify_hresult(0x8000_4004, ""), VoiceError::Cancelled);
        assert!(matches!(
            classify_hresult(0x1234, "x"),
            VoiceError::Other(_)
        ));
    }

    #[test]
    fn stop_handle_generations() {
        let h = StopHandle::default();
        let g = h.generation();
        h.clone().stop();
        assert_ne!(h.generation(), g);
    }

    #[test]
    fn settings_have_lowercase_phrases() {
        let s = VoiceSettings::default();
        for p in s
            .wake_words
            .iter()
            .chain(&s.stop_words)
            .chain(&s.wake_up_words)
        {
            assert_eq!(p, &p.to_lowercase());
        }
    }
}
