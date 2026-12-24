//! Speaking with Windows voices: synthesise a sentence to a stream and play it on a
//! MediaPlayer, checking the stop handle every 30 ms so "stop" cuts in at once.

use super::voice_error;
use crate::{SpeechOut, StopHandle, VoiceError};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Foundation::TypedEventHandler;
use windows::Media::Core::MediaSource;
use windows::Media::Playback::MediaPlayer;
use windows::Media::SpeechSynthesis::SpeechSynthesizer;
use windows::core::{HSTRING, IInspectable};

pub struct WinVoice {
    synth: SpeechSynthesizer,
    player: MediaPlayer,
    finished: Arc<AtomicBool>,
    stop: StopHandle,
}

impl WinVoice {
    /// `voice` is part of a voice's display name ("Heera"); empty keeps Windows' default.
    pub fn new(voice: &str, rate: f64) -> Result<Self, VoiceError> {
        let synth = SpeechSynthesizer::new().map_err(|e| voice_error(&e))?;
        if !voice.trim().is_empty() {
            let wanted = voice.trim().to_lowercase();
            if let Ok(all) = SpeechSynthesizer::AllVoices() {
                if let Some(v) = all.into_iter().find(|v| {
                    v.DisplayName()
                        .is_ok_and(|n| n.to_string().to_lowercase().contains(&wanted))
                }) {
                    let _ = synth.SetVoice(&v);
                } else {
                    tracing::warn!(voice, "voice not installed; using the default");
                }
            }
        }
        if let Ok(options) = synth.Options() {
            let _ = options.SetSpeakingRate(rate.clamp(0.5, 2.0));
        }
        let player = MediaPlayer::new().map_err(|e| voice_error(&e))?;
        let finished = Arc::new(AtomicBool::new(false));
        let on_end = finished.clone();
        player
            .MediaEnded(&TypedEventHandler::<MediaPlayer, IInspectable>::new(
                move |_, _| {
                    on_end.store(true, Ordering::SeqCst);
                    Ok(())
                },
            ))
            .map_err(|e| voice_error(&e))?;
        let on_fail = finished.clone();
        let _ = player.MediaFailed(&TypedEventHandler::new(move |_, _| {
            on_fail.store(true, Ordering::SeqCst);
            Ok(())
        }));
        Ok(Self {
            synth,
            player,
            finished,
            stop: StopHandle::default(),
        })
    }
}

impl SpeechOut for WinVoice {
    fn speak(&mut self, sentence: &str) -> Result<(), VoiceError> {
        let generation = self.stop.generation();
        let stream = self
            .synth
            .SynthesizeTextToStreamAsync(&HSTRING::from(sentence))
            .and_then(|op| op.join())
            .map_err(|e| voice_error(&e))?;
        if self.stop.generation() != generation {
            return Ok(()); // stopped while synthesising
        }
        let content_type = stream.ContentType().map_err(|e| voice_error(&e))?;
        let source =
            MediaSource::CreateFromStream(&stream, &content_type).map_err(|e| voice_error(&e))?;
        self.finished.store(false, Ordering::SeqCst);
        self.player
            .SetSource(&source)
            .map_err(|e| voice_error(&e))?;
        self.player.Play().map_err(|e| voice_error(&e))?;
        // A sentence longer than a minute is not a sentence; never hang here.
        let deadline = Instant::now() + Duration::from_secs(60);
        while !self.finished.load(Ordering::SeqCst) && Instant::now() < deadline {
            if self.stop.generation() != generation {
                let _ = self.player.Pause();
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        Ok(())
    }

    fn stop_handle(&self) -> StopHandle {
        self.stop.clone()
    }
}
