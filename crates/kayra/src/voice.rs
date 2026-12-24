//! Wires the voice engines to the core (Windows only).
//!
//! Two threads:
//! * `kayra-voice` runs [`VoiceLoop`]: phrase list → wake word → dictation → `Core::handle`.
//! * `kayra-speaker` speaks every `Event::Said`, marks the core as speaking, and stops at once
//!   on `Event::StopSpeaking` (the word "stop", or Ctrl+.).
//!
//! If the engines can't start (no microphone, language missing, identity needed), Kayra says
//! why once and carries on with typed commands.

use kayra_core::{Core, Event, Source, State};
use kayra_voice::{Mode, PushToTalk, SpeechOut, VoiceError, VoiceHost, VoiceLoop, VoiceSettings};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::runtime::Handle;
use tokio::sync::broadcast::error::TryRecvError;

struct Host {
    core: Arc<Core>,
    rt: Handle,
    quit: Arc<AtomicBool>,
}

impl VoiceHost for Host {
    fn mode(&self) -> Mode {
        if self.quit.load(Ordering::SeqCst) {
            return Mode::Quit;
        }
        match self.core.state() {
            State::Asleep => Mode::Asleep,
            _ if !self.core.listening() => Mode::MicOff,
            State::Speaking => Mode::Speaking,
            _ => Mode::Awake,
        }
    }

    fn on_wake(&self) {
        self.core.indicate(State::Listening);
        let core = self.core.clone();
        self.rt.spawn(async move { core.warm_brain().await });
    }

    fn heard(&self, text: &str) -> bool {
        tracing::info!(%text, "heard");
        let reply = self.rt.block_on(self.core.handle(text, Source::Voice));
        if reply.quit {
            self.quit.store(true, Ordering::SeqCst);
        }
        reply.asks
    }

    fn on_error(&self, error: &VoiceError) {
        tracing::warn!(?error, "voice");
        self.core.announce(&error.spoken());
    }

    fn on_idle(&self) {
        self.core.indicate(State::Idle);
    }
}

/// Speaks what the core says, one sentence at a time.
fn speaker(core: Arc<Core>, mut voice: Box<dyn SpeechOut>, rt: Handle) {
    let stop = voice.stop_handle();
    // "Stop" arrives while a sentence is playing, so it is handled on its own task.
    let mut stops = core.subscribe();
    let stop_for_task = stop.clone();
    rt.spawn(async move {
        while let Ok(event) = stops.recv().await {
            if matches!(event, Event::StopSpeaking | Event::Quit) {
                stop_for_task.stop();
            }
        }
    });
    let mut events = core.subscribe();
    loop {
        let event = match events.blocking_recv() {
            Ok(e) => e,
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
            Err(_) => return,
        };
        match event {
            Event::Said(text) => {
                let generation = stop.generation();
                core.indicate(State::Speaking);
                if let Err(e) = voice.speak(&text) {
                    tracing::warn!(error = ?e, "speech failed");
                }
                // After a stop, drop the rest of what was queued before it.
                if stop.generation() != generation {
                    loop {
                        match events.try_recv() {
                            Ok(Event::Said(_)) | Err(TryRecvError::Lagged(_)) => continue,
                            Ok(Event::Quit) => return,
                            Ok(_) => continue,
                            Err(_) => break,
                        }
                    }
                }
                if events.is_empty() {
                    core.indicate(State::Idle);
                }
            }
            Event::Quit => return,
            _ => {}
        }
    }
}

/// Starts voice if enabled. Returns the push-to-talk handle for the hotkey, or None when
/// voice is off or couldn't start (typed commands still work).
pub fn start(
    core: Arc<Core>,
    rt: Handle,
    settings: VoiceSettings,
    quit: Arc<AtomicBool>,
) -> Option<PushToTalk> {
    if !settings.enabled {
        tracing::info!("voice disabled in config");
        return None;
    }
    let (tx, rx) = std::sync::mpsc::channel::<Option<PushToTalk>>();
    let spawned = std::thread::Builder::new()
        .name("kayra-voice".into())
        .spawn(move || {
            let engines = match kayra_voice::windows_engines(&settings) {
                Ok(e) => e,
                Err(e) => {
                    tracing::warn!(error = ?e, "voice did not start");
                    core.announce(&e.spoken());
                    let _ = tx.send(None);
                    return;
                }
            };
            let speaker_core = core.clone();
            let speaker_rt = rt.clone();
            let voice = engines.voice;
            let _ = std::thread::Builder::new()
                .name("kayra-speaker".into())
                .spawn(move || speaker(speaker_core, voice, speaker_rt));
            let mut voice_loop = VoiceLoop::new(engines.wake, engines.dictation, settings);
            let _ = tx.send(Some(voice_loop.push_to_talk()));
            tracing::info!("voice ready");
            voice_loop.run(&Host { core, rt, quit });
        });
    if spawned.is_err() {
        return None;
    }
    rx.recv().ok().flatten()
}
