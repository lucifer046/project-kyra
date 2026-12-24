# kayra-voice

Traits for the voice engines (`WakeWord`, `SpeechIn`, `SpeechOut`), `classify_hresult` for
Windows speech errors, and the milestone 0 speech spike `kayra-speech-spike.exe`.

The spike's manifest (`packaging/windows/dev-identity/kayra-speech-spike.exe.manifest`) is
embedded by `build.rs`. Register the dev identity with
`packaging/windows/dev-identity/register.ps1` to test with package identity.

Pending (milestone 3): Windows engines behind the traits, barge-in, dictation into apps.
Decision: Windows voices only.
