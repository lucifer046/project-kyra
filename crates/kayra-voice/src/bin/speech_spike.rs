//! Milestone 0 speech spike. Run it on your PC twice: once as is (unpackaged), and once after
//! registering the development identity (packaging/windows/dev-identity/register.ps1). It
//! answers the question the install plan depends on: do Windows speech recognition and voices
//! work without package identity?
//!
//! Steps: report identity and languages, listen offline for "Hey Kayra", take one dictated
//! sentence online, then speak a sentence with a Windows voice.

#[cfg(not(windows))]
fn main() {
    eprintln!("The speech spike runs on Windows only.");
}

#[cfg(windows)]
fn main() {
    spike::run();
}

#[cfg(windows)]
mod spike {
    use std::time::Duration;
    use windows::Foundation::TimeSpan;
    use windows::Media::Core::MediaSource;
    use windows::Media::Playback::MediaPlayer;
    use windows::Media::SpeechRecognition::{
        SpeechRecognitionListConstraint, SpeechRecognitionResultStatus, SpeechRecognizer,
    };
    use windows::Media::SpeechSynthesis::SpeechSynthesizer;
    use windows::Win32::Foundation::APPMODEL_ERROR_NO_PACKAGE;
    use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
    use windows::core::HSTRING;
    use windows_collections::IIterable;

    fn timespan(d: Duration) -> TimeSpan {
        TimeSpan {
            Duration: (d.as_nanos() / 100) as i64,
        }
    }

    fn report_error(step: &str, e: &windows::core::Error) {
        let code = e.code().0 as u32;
        let meaning = kayra_voice::classify_hresult(code, &e.message());
        println!("  FAILED {step}: 0x{code:08X} {}", e.message());
        println!("  Meaning: {}", meaning.spoken());
    }

    fn identity() {
        let mut len = 0u32;
        // SAFETY: first call asks for the needed length only.
        let rc = unsafe { GetCurrentPackageFullName(&mut len, None) };
        if rc == APPMODEL_ERROR_NO_PACKAGE {
            println!("Package identity: none (running unpackaged)");
            return;
        }
        let mut buf = vec![0u16; len as usize];
        // SAFETY: second call fills a buffer of the reported length.
        let rc = unsafe {
            GetCurrentPackageFullName(&mut len, Some(windows::core::PWSTR(buf.as_mut_ptr())))
        };
        if rc.0 == 0 {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            println!(
                "Package identity: {}",
                String::from_utf16_lossy(&buf[..end])
            );
        } else {
            println!("Package identity: could not read (code {})", rc.0);
        }
    }

    fn languages() {
        match SpeechRecognizer::SystemSpeechLanguage() {
            Ok(lang) => println!(
                "System speech language: {}",
                lang.LanguageTag().unwrap_or_default()
            ),
            Err(e) => report_error("reading the speech language", &e),
        }
        match SpeechRecognizer::SupportedTopicLanguages() {
            Ok(list) => {
                let tags: Vec<String> = list
                    .into_iter()
                    .filter_map(|l| l.LanguageTag().ok())
                    .map(|t| t.to_string())
                    .collect();
                println!(
                    "Dictation languages: {}",
                    if tags.is_empty() {
                        "none".into()
                    } else {
                        tags.join(", ")
                    }
                );
            }
            Err(e) => report_error("listing dictation languages", &e),
        }
        match SpeechRecognizer::SupportedGrammarLanguages() {
            Ok(list) => {
                let tags: Vec<String> = list
                    .into_iter()
                    .filter_map(|l| l.LanguageTag().ok())
                    .map(|t| t.to_string())
                    .collect();
                println!(
                    "Offline phrase-list languages: {}",
                    if tags.is_empty() {
                        "none".into()
                    } else {
                        tags.join(", ")
                    }
                );
            }
            Err(e) => report_error("listing phrase-list languages", &e),
        }
    }

    fn wake_word() -> windows::core::Result<()> {
        println!(
            "\n[1/3] Offline wake word. Say \"Hey Kayra\" within 8 seconds (Wi-Fi can be off)."
        );
        let recognizer = SpeechRecognizer::new()?;
        let phrases: IIterable<HSTRING> = vec![
            HSTRING::from("hey kayra"),
            HSTRING::from("kayra"),
            HSTRING::from("okay kayra"),
        ]
        .into();
        let constraint =
            SpeechRecognitionListConstraint::CreateWithTag(&phrases, &HSTRING::from("wake"))?;
        recognizer.Constraints()?.Append(&constraint)?;
        let compiled = recognizer.CompileConstraintsAsync()?.join()?;
        println!("  Phrase list compiled: {:?}", compiled.Status()?);
        recognizer
            .Timeouts()?
            .SetInitialSilenceTimeout(timespan(Duration::from_secs(8)))?;
        let result = recognizer.RecognizeAsync()?.join()?;
        if result.Status()? == SpeechRecognitionResultStatus::Success && !result.Text()?.is_empty()
        {
            println!(
                "  HEARD: \"{}\" (confidence {:?}, raw {:.2})",
                result.Text()?,
                result.Confidence()?,
                result.RawConfidence()?
            );
        } else {
            println!("  Nothing recognised (status {:?}).", result.Status()?);
        }
        Ok(())
    }

    fn dictation() -> windows::core::Result<()> {
        println!("\n[2/3] Online dictation. Say one sentence within 8 seconds (needs internet).");
        let recognizer = SpeechRecognizer::new()?;
        let compiled = recognizer.CompileConstraintsAsync()?.join()?;
        println!("  Dictation grammar: {:?}", compiled.Status()?);
        recognizer
            .Timeouts()?
            .SetInitialSilenceTimeout(timespan(Duration::from_secs(8)))?;
        recognizer
            .Timeouts()?
            .SetEndSilenceTimeout(timespan(Duration::from_millis(800)))?;
        let result = recognizer.RecognizeAsync()?.join()?;
        if result.Status()? == SpeechRecognitionResultStatus::Success && !result.Text()?.is_empty()
        {
            println!(
                "  HEARD: \"{}\" (confidence {:?})",
                result.Text()?,
                result.Confidence()?
            );
        } else {
            println!("  Nothing recognised (status {:?}).", result.Status()?);
        }
        Ok(())
    }

    fn voice() -> windows::core::Result<()> {
        println!("\n[3/3] Windows voice.");
        let voices: Vec<String> = SpeechSynthesizer::AllVoices()?
            .into_iter()
            .filter_map(|v| {
                Some(format!(
                    "{} ({})",
                    v.DisplayName().ok()?,
                    v.Language().ok()?
                ))
            })
            .collect();
        println!("  Installed voices: {}", voices.join(", "));
        let synth = SpeechSynthesizer::new()?;
        let stream = synth
            .SynthesizeTextToStreamAsync(&HSTRING::from(
                "Hello, I'm Kayra. The speech spike works.",
            ))?
            .join()?;
        let player = MediaPlayer::new()?;
        let content_type = stream.ContentType()?;
        player.SetSource(&MediaSource::CreateFromStream(&stream, &content_type)?)?;
        player.Play()?;
        println!("  Speaking now...");
        std::thread::sleep(Duration::from_secs(4));
        Ok(())
    }

    pub fn run() {
        println!("Kayra speech spike\n");
        identity();
        languages();
        if let Err(e) = wake_word() {
            report_error("wake word", &e);
        }
        if let Err(e) = dictation() {
            report_error("dictation", &e);
        }
        if let Err(e) = voice() {
            report_error("voice", &e);
        }
        println!("\nCopy everything above into your milestone 0 notes. Press Enter to close.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
}
