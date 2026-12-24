//! Kayra's voice.
//!
//! Three swappable engines, each behind its own trait, so Whisper, Kokoro or a better wake
//! word can replace the Windows defaults later without touching the rest of Kayra:
//!
//! * [`WakeWord`]: an offline phrase list ("Hey Kayra", "Kayra", lifecycle words when asleep).
//! * [`SpeechIn`]: dictation of one sentence. Windows' dictation uses Microsoft's online
//!   service and needs "Online speech recognition" on in Settings, Privacy, Speech.
//! * [`SpeechOut`]: Windows voices, sentence by sentence, stoppable within one buffer.
//!
//! Milestone 0 ships the traits and the speech spike (`kayra-speech-spike.exe`), which proves
//! on a real PC whether these APIs need package identity. Milestone 3 implements the engines.
//! Decision (2026-12-24): Windows voices only; no Kokoro download for now.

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
    Other(String),
}

impl VoiceError {
    /// What Kayra says once, when voice can't start.
    pub fn spoken(&self) -> String {
        match self {
            VoiceError::NeedsIdentity => "Voice needs Kayra to be installed properly. Typed commands still work.".into(),
            VoiceError::OnlineSpeechOff => {
                "Dictation is off in Windows privacy settings, so I can only hear my short commands.".into()
            }
            VoiceError::Microphone => "I can't reach the microphone. Check Settings, Privacy, Microphone.".into(),
            VoiceError::Language(l) => format!("The {l} speech language isn't installed on this PC."),
            VoiceError::Other(e) => format!("Voice didn't start: {e}"),
        }
    }
}

/// A recognised utterance.
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub text: String,
    /// 0..1.
    pub confidence: f32,
}

/// Listens for a fixed list of phrases, offline.
pub trait WakeWord: Send {
    /// Replaces the phrase list (wake words, or the barge-in list while speaking).
    fn set_phrases(&mut self, phrases: &[&str]) -> Result<(), VoiceError>;
    /// Blocks until one phrase is heard above `min_confidence`.
    fn wait(&mut self, min_confidence: f32) -> Result<Heard, VoiceError>;
}

/// Takes one dictated sentence.
pub trait SpeechIn: Send {
    fn listen_once(&mut self) -> Result<Heard, VoiceError>;
}

/// Speaks sentences and stops on demand.
pub trait SpeechOut: Send {
    fn speak(&mut self, sentence: &str) -> Result<(), VoiceError>;
    fn stop(&mut self);
}

/// Prints instead of speaking. Used until milestone 3 and in tests.
#[derive(Debug, Default)]
pub struct ConsoleOut {
    pub spoken: Vec<String>,
}

impl SpeechOut for ConsoleOut {
    fn speak(&mut self, sentence: &str) -> Result<(), VoiceError> {
        println!("Kayra: {sentence}");
        self.spoken.push(sentence.to_owned());
        Ok(())
    }
    fn stop(&mut self) {}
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
        assert!(matches!(
            classify_hresult(0x1234, "x"),
            VoiceError::Other(_)
        ));
    }

    #[test]
    fn console_out_records() {
        let mut out = ConsoleOut::default();
        out.speak("Hello").unwrap();
        assert_eq!(out.spoken, vec!["Hello"]);
    }
}
