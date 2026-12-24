//! Listening: an offline phrase list (wake words, stop words) and one-sentence dictation.

use super::voice_error;
use crate::{Heard, ListenCanceller, SpeechIn, VoiceError, WakeWord};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Foundation::TimeSpan;
use windows::Globalization::Language;
use windows::Media::SpeechRecognition::{
    SpeechRecognitionListConstraint, SpeechRecognitionResult, SpeechRecognitionResultStatus,
    SpeechRecognitionScenario, SpeechRecognitionTopicConstraint, SpeechRecognizer,
};
use windows::core::HSTRING;
use windows_collections::IIterable;
use windows_future::IAsyncOperation;

fn timespan(d: Duration) -> TimeSpan {
    TimeSpan {
        Duration: (d.as_nanos() / 100) as i64,
    }
}

fn recognizer(language: &str) -> Result<SpeechRecognizer, VoiceError> {
    let made = if language.trim().is_empty() {
        SpeechRecognizer::new()
    } else {
        Language::CreateLanguage(&HSTRING::from(language.trim()))
            .and_then(|l| SpeechRecognizer::Create(&l))
    };
    made.map_err(|e| voice_error(&e))
}

/// The operation being listened to, so another thread can cancel it.
#[derive(Default)]
struct Pending(Mutex<Option<IAsyncOperation<SpeechRecognitionResult>>>);

impl ListenCanceller for Pending {
    fn cancel(&self) {
        if let Some(op) = self.0.lock().ok().and_then(|g| g.clone()) {
            let _ = op.Cancel();
        }
    }
}

fn recognize(rec: &SpeechRecognizer, pending: &Pending) -> Result<Heard, VoiceError> {
    let op = rec.RecognizeAsync().map_err(|e| voice_error(&e))?;
    if let Ok(mut slot) = pending.0.lock() {
        *slot = Some(op.clone());
    }
    let result = op.join();
    if let Ok(mut slot) = pending.0.lock() {
        *slot = None;
    }
    let result = result.map_err(|e| voice_error(&e))?;
    let status = result.Status().map_err(|e| voice_error(&e))?;
    if status != SpeechRecognitionResultStatus::Success {
        return Err(match status {
            SpeechRecognitionResultStatus::UserCanceled => VoiceError::Cancelled,
            SpeechRecognitionResultStatus::TimeoutExceeded => VoiceError::Silence,
            SpeechRecognitionResultStatus::MicrophoneUnavailable => VoiceError::Microphone,
            SpeechRecognitionResultStatus::NetworkFailure => {
                VoiceError::Other("no connection to the dictation service".into())
            }
            other => VoiceError::Other(format!("recognition status {other:?}")),
        });
    }
    let text = result.Text().map(|t| t.to_string()).unwrap_or_default();
    if text.trim().is_empty() {
        return Err(VoiceError::Silence);
    }
    let confidence = result.RawConfidence().unwrap_or(0.0) as f32;
    Ok(Heard { text, confidence })
}

/// The offline phrase list. Recompiled only when the list changes.
pub struct WinPhrases {
    recognizer: SpeechRecognizer,
    language: String,
    current: Vec<String>,
    pending: Arc<Pending>,
}

impl WinPhrases {
    pub fn new(language: &str) -> Result<Self, VoiceError> {
        Ok(Self {
            recognizer: recognizer(language)?,
            language: language.to_owned(),
            current: Vec::new(),
            pending: Arc::new(Pending::default()),
        })
    }
}

impl WakeWord for WinPhrases {
    fn set_phrases(&mut self, phrases: &[String]) -> Result<(), VoiceError> {
        if phrases == self.current.as_slice() {
            return Ok(());
        }
        // A fresh recognizer per list: constraints can't be swapped on a compiled one reliably.
        let rec = recognizer(&self.language)?;
        let list: IIterable<HSTRING> = phrases.iter().map(HSTRING::from).collect::<Vec<_>>().into();
        let constraint =
            SpeechRecognitionListConstraint::Create(&list).map_err(|e| voice_error(&e))?;
        rec.Constraints()
            .and_then(|c| c.Append(&constraint))
            .map_err(|e| voice_error(&e))?;
        let compiled = rec
            .CompileConstraintsAsync()
            .and_then(|op| op.join())
            .map_err(|e| voice_error(&e))?;
        let status = compiled.Status().map_err(|e| voice_error(&e))?;
        if status != SpeechRecognitionResultStatus::Success {
            return Err(VoiceError::Other(format!(
                "phrase list did not compile: {status:?}"
            )));
        }
        // Listen in long stretches; the loop simply listens again after a silence.
        let timeouts = rec.Timeouts().map_err(|e| voice_error(&e))?;
        let _ = timeouts.SetInitialSilenceTimeout(timespan(Duration::from_secs(60)));
        let _ = timeouts.SetBabbleTimeout(timespan(Duration::from_secs(4)));
        self.recognizer = rec;
        self.current = phrases.to_vec();
        Ok(())
    }

    fn wait(&mut self) -> Result<Heard, VoiceError> {
        recognize(&self.recognizer, &self.pending)
    }

    fn canceller(&self) -> Arc<dyn ListenCanceller> {
        self.pending.clone()
    }
}

/// One-sentence dictation through Windows' online speech service.
pub struct WinDictation {
    recognizer: SpeechRecognizer,
    pending: Arc<Pending>,
}

impl WinDictation {
    pub fn new(
        language: &str,
        end_silence_ms: u64,
        start_seconds: u64,
    ) -> Result<Self, VoiceError> {
        let rec = recognizer(language)?;
        let topic = SpeechRecognitionTopicConstraint::Create(
            SpeechRecognitionScenario::Dictation,
            &HSTRING::from("dictation"),
        )
        .map_err(|e| voice_error(&e))?;
        rec.Constraints()
            .and_then(|c| c.Append(&topic))
            .map_err(|e| voice_error(&e))?;
        // Compiling here surfaces "Online speech recognition is off" at start-up, once.
        let compiled = rec
            .CompileConstraintsAsync()
            .and_then(|op| op.join())
            .map_err(|e| voice_error(&e))?;
        let status = compiled.Status().map_err(|e| voice_error(&e))?;
        if status != SpeechRecognitionResultStatus::Success {
            return Err(VoiceError::OnlineSpeechOff);
        }
        let timeouts = rec.Timeouts().map_err(|e| voice_error(&e))?;
        let _ =
            timeouts.SetInitialSilenceTimeout(timespan(Duration::from_secs(start_seconds.max(2))));
        let _ = timeouts.SetEndSilenceTimeout(timespan(Duration::from_millis(
            end_silence_ms.clamp(300, 3000),
        )));
        Ok(Self {
            recognizer: rec,
            pending: Arc::new(Pending::default()),
        })
    }
}

impl SpeechIn for WinDictation {
    fn listen_once(&mut self) -> Result<Heard, VoiceError> {
        recognize(&self.recognizer, &self.pending)
    }

    fn canceller(&self) -> Arc<dyn ListenCanceller> {
        self.pending.clone()
    }
}
