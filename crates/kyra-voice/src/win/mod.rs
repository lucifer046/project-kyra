//! Windows speech engines: Windows.Media.SpeechRecognition for the phrase list and dictation,
//! Windows.Media.SpeechSynthesis with a MediaPlayer for the voice.

mod listen;
mod speak;

pub use listen::{WinDictation, WinPhrases};
pub use speak::WinVoice;

use crate::{Engines, VoiceError, VoiceSettings, classify_hresult};

pub(crate) fn voice_error(e: &windows::core::Error) -> VoiceError {
    classify_hresult(e.code().0 as u32, &e.message())
}

/// Builds the three Windows engines from settings. Fails with a spoken-ready error when the
/// recognizer can't start (language missing, identity required, microphone blocked).
pub fn windows_engines(settings: &VoiceSettings) -> Result<Engines, VoiceError> {
    let phrases = WinPhrases::new(&settings.language)?;
    let dictation = WinDictation::new(
        &settings.language,
        settings.end_silence_ms,
        settings.sentence_start_seconds,
    )?;
    let voice = WinVoice::new(&settings.voice, settings.rate)?;
    Ok(Engines {
        wake: Box::new(phrases),
        dictation: Box::new(dictation),
        voice: Box::new(voice),
    })
}
