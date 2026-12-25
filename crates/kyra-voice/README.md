# kyra-voice

Kyra's ears and mouth.

| Item | Use |
| --- | --- |
| `WakeWord`, `SpeechIn`, `SpeechOut` | Engine traits: offline phrase list, one-sentence dictation, sentence-by-sentence speech |
| `VoiceLoop` + `VoiceHost` | The listening logic (wake word → dictation → core; stop words; sleep; follow-up answers; push-to-talk), platform-independent and tested with fakes |
| `VoiceSettings` | `[voice]` in config.toml: every phrase list, threshold and timing |
| `StopHandle`, `ListenCanceller` | Stop speech / cancel a listen from another thread |
| `windows_engines` (Windows) | `WinPhrases`, `WinDictation`, `WinVoice` on Windows.Media.SpeechRecognition and SpeechSynthesis |
| `classify_hresult` | Windows speech errors → actionable `VoiceError` with a spoken sentence |
| `kyra-speech-spike.exe` | Milestone 0 test of identity, languages, wake word, dictation and voice |

The core wiring (threads, speaking state, hotkey) is in `crates/kyra/src/voice.rs`.

How listening works:

- Awake: the phrase list holds wake words and stop words (offline). A wake word starts one
  dictated sentence (online service). If Kyra's reply is a question, it listens for the answer
  without the wake word, up to three times.
- Speaking: Kyra's own name is ignored; a stop word needs `stop_confidence`.
- Every phrase that says "kyra" also matches each of `name_variants` (`VoiceSettings::expanded`),
  because Windows speech often hears "Kira" or "Keira".
- Asleep: only `wake_up_words`. Mic off ("stop listening"): nothing.
- Push-to-talk (Ctrl+Alt+K): stops speech, cancels the current listen and dictates at once.

Known limit: "Hey Kyra, what time is it" in one breath loses the question, because the
wake word and the sentence are two recognitions. Pause briefly after the wake word. A
continuous-recognition engine can remove this later behind the same traits.

Pending: dictation into any app, Kokoro or Whisper engines (not planned for now).
