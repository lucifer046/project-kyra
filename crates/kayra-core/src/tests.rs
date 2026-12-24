use super::*;
use kayra_brain::NoBrain;
use kayra_hands::FakeHands;

fn core_with(hands: Arc<FakeHands>) -> Core {
    Core::new(
        &Config::default(),
        &Catalogue::built_in(),
        hands,
        Arc::new(NoBrain),
        Store::in_memory().unwrap(),
    )
}

#[tokio::test]
async fn known_command_runs_through_the_hands() {
    let hands = Arc::new(FakeHands::new());
    let core = core_with(hands.clone());
    let reply = core.handle("open notepad", Source::Typed).await;
    assert_eq!(reply.say, "Opening notepad.");
    assert_eq!(hands.entries(), vec!["app.open \"notepad\"".to_owned()]);
}

#[tokio::test]
async fn shutdown_asks_and_no_cancels() {
    let hands = Arc::new(FakeHands::new());
    let core = core_with(hands.clone());
    let ask = core.handle("shut down my computer", Source::Typed).await;
    assert!(ask.say.contains("shut down your computer"), "{}", ask.say);
    assert!(ask.asks, "a question lets voice listen for the answer");
    assert!(hands.entries().is_empty(), "nothing runs before the yes");
    let no = core.handle("no", Source::Typed).await;
    assert_eq!(no.say, "Okay, I won't.");
    assert!(hands.entries().is_empty());
    // A later bare "yes" authorises nothing.
    let yes = core.handle("yes", Source::Typed).await;
    assert!(
        hands.entries().is_empty(),
        "stale yes ran something: {}",
        yes.say
    );
}

#[tokio::test]
async fn shutdown_yes_runs_exactly_that_action() {
    let hands = Arc::new(FakeHands::new());
    let core = core_with(hands.clone());
    core.handle("shut down my computer", Source::Typed).await;
    core.handle("yes", Source::Typed).await;
    assert_eq!(
        hands.entries(),
        vec!["system.shutdown \"computer\"".to_owned()]
    );
}

#[tokio::test]
async fn undo_restores_volume() {
    let hands = Arc::new(FakeHands::new());
    let core = core_with(hands.clone());
    assert_eq!(hands.volume(), 50);
    core.handle("set volume to 30%", Source::Typed).await;
    assert_eq!(hands.volume(), 30);
    let reply = core.handle("undo", Source::Typed).await;
    assert_eq!(hands.volume(), 50);
    assert!(reply.say.contains("50"), "{}", reply.say);
    assert_eq!(
        core.handle("undo", Source::Typed).await.say,
        "There's nothing to undo."
    );
}

#[tokio::test]
async fn sleep_ignores_voice_until_wake() {
    let hands = Arc::new(FakeHands::new());
    let core = core_with(hands.clone());
    core.handle("go to sleep", Source::Voice).await;
    assert_eq!(core.state(), State::Asleep);
    assert_eq!(
        core.handle("open notepad", Source::Voice).await,
        Reply::default()
    );
    assert!(hands.entries().is_empty());
    assert_eq!(
        core.handle("wake up", Source::Voice).await.say,
        "I'm awake."
    );
    assert_eq!(core.state(), State::Idle);
}

#[tokio::test]
async fn quit_is_confirmed() {
    let core = core_with(Arc::new(FakeHands::new()));
    let ask = core.handle("exit", Source::Typed).await;
    assert!(!ask.quit);
    let yes = core.handle("yes", Source::Typed).await;
    assert!(yes.quit);
}

#[tokio::test]
async fn stop_listening_closes_the_mic_only() {
    let core = core_with(Arc::new(FakeHands::new()));
    core.handle("stop listening", Source::Voice).await;
    assert!(!core.listening());
    assert_eq!(core.state(), State::Idle);
    core.handle("start listening", Source::Typed).await;
    assert!(core.listening());
}

#[tokio::test]
async fn unknown_goes_to_the_brain() {
    let core = core_with(Arc::new(FakeHands::new()));
    let mut events = core.subscribe();
    let reply = core
        .handle("tell me a fun fact about space", Source::Typed)
        .await;
    assert_eq!(reply.say, "", "brain sentences arrive as events");
    assert!(reply.spoke);
    let mut saw_sentence = false;
    while let Ok(e) = events.try_recv() {
        if matches!(e, Event::Said(_)) {
            saw_sentence = true;
        }
    }
    assert!(saw_sentence);
}

#[tokio::test]
async fn denied_actions_are_explained_and_audited() {
    let core = core_with(Arc::new(FakeHands::new()));
    let reply = core.gate(Action::new("system", "registry_write")).await;
    assert!(reply.starts_with("I won't do that"));
    let rows = core.recent_actions(5);
    assert_eq!(rows[0].risk, "DENY");
}

#[tokio::test]
async fn timers_and_time_are_local() {
    let hands = Arc::new(FakeHands::new());
    let core = core_with(hands.clone());
    assert_eq!(
        core.handle("set a timer for 1 minute", Source::Typed)
            .await
            .say,
        "Timer set for 1 minute."
    );
    assert!(
        core.handle("what time is it", Source::Typed)
            .await
            .say
            .starts_with("It's ")
    );
    assert!(hands.entries().is_empty());
}

#[tokio::test]
async fn brain_tool_calls_pass_the_gate() {
    let hands = Arc::new(FakeHands::new());
    let core = core_with(hands.clone());
    let ok = core
        .call_tool("open_app", &serde_json::json!({ "name": "Calculator" }))
        .await
        .unwrap();
    assert_eq!(ok, "Opening calculator.");
    let wait = core
        .call_tool("power", &serde_json::json!({ "command": "shutdown" }))
        .await
        .unwrap();
    assert!(wait.starts_with("Not done yet"), "{wait}");
    assert_eq!(
        hands.entries().len(),
        1,
        "shutdown must not run without the user's yes"
    );
    // The user's own yes runs it.
    core.handle("yes", Source::Voice).await;
    assert_eq!(
        hands.entries().last().unwrap(),
        "system.shutdown \"computer\""
    );
}

#[tokio::test]
async fn brain_cannot_call_unknown_tools() {
    let core = core_with(Arc::new(FakeHands::new()));
    assert!(
        core.call_tool("run_shell", &serde_json::json!({ "command": "format c:" }))
            .await
            .is_err()
    );
}

/// A core with a stand-in Chrome: two tabs, and a log of the commands it received.
fn core_with_chrome() -> (Core, Arc<std::sync::Mutex<Vec<String>>>) {
    let core = core_with(Arc::new(FakeHands::new()));
    let bridge = kayra_bridge::Bridge::new(Duration::from_secs(1));
    let ext = bridge.loopback();
    ext.hello("1.16.1");
    let log = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = log.clone();
    ext.serve(move |cmd, args| {
        seen.lock().unwrap().push(format!("{cmd} {args}"));
        let youtube = serde_json::json!({ "id": 2, "title": "Lo-fi - YouTube", "url": "https://youtube.com/", "windowId": 1, "index": 1 });
        match cmd {
            "tabs.activate" => Ok(youtube),
            "tabs.close" => Ok(serde_json::json!({ "closed": 3 })),
            "page.text" => Ok(serde_json::json!({ "title": "Inbox", "url": "https://mail.google.com/", "text": "Secret mail body" })),
            _ => Err(format!("unknown command {cmd}")),
        }
    });
    core.attach_browser(bridge);
    (core, log)
}

#[tokio::test]
async fn tab_commands_reach_chrome() {
    let (core, log) = core_with_chrome();
    let reply = core
        .handle("switch to the youtube tab", Source::Typed)
        .await;
    assert_eq!(reply.say, "Switched to Lo-fi - YouTube.");
    assert!(log.lock().unwrap()[0].starts_with("tabs.activate"));
}

#[tokio::test]
async fn closing_many_tabs_asks_first() {
    let (core, log) = core_with_chrome();
    let ask = core.handle("close all youtube tabs", Source::Typed).await;
    assert!(
        ask.say.contains("Close every tab that matches youtube"),
        "{}",
        ask.say
    );
    assert!(
        log.lock().unwrap().is_empty(),
        "nothing closes before the yes"
    );
    let done = core.handle("yes", Source::Typed).await;
    assert_eq!(done.say, "Closed 3 tabs.");
}

#[tokio::test]
async fn page_text_goes_to_the_brain_but_not_the_log() {
    let (core, _) = core_with_chrome();
    let text = core
        .call_tool("browser_page", &serde_json::json!({ "command": "read" }))
        .await
        .unwrap();
    assert!(text.contains("Secret mail body"));
    let row = &core.recent_actions(1)[0];
    assert_eq!(row.action, "browser.page_read");
    assert!(!row.message.contains("Secret"), "{}", row.message);
}

#[tokio::test]
async fn browser_actions_without_the_bridge_explain_why() {
    let core = core_with(Arc::new(FakeHands::new()));
    let reply = core.handle("list my tabs", Source::Typed).await;
    assert!(
        reply.say.contains("Chrome bridge isn't running"),
        "{}",
        reply.say
    );
}

mod routines {
    use super::*;
    use crate::routines::tick_routines;
    use serde_json::json;

    fn at(s: &str) -> chrono::NaiveDateTime {
        chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").unwrap()
    }

    async fn run_all(handles: Vec<tokio::task::JoinHandle<()>>) {
        for h in handles {
            h.await.unwrap();
        }
    }

    #[tokio::test]
    async fn shut_down_after_the_download_asks_once_then_runs() {
        let hands = Arc::new(FakeHands::new());
        let core = Arc::new(core_with(hands.clone()));
        let answer = core
            .call_tool(
                "create_routine",
                &json!({
                    "name": "Shut down after download",
                    "once": true,
                    "trigger": { "kind": "download_finished" },
                    "steps": [{ "kind": "action", "tool": "power", "args": { "command": "shutdown" } }]
                }),
            )
            .await
            .unwrap();
        assert!(answer.starts_with(NEEDS_CONFIRMATION), "{answer}");
        assert!(
            answer.contains("shut down the computer without asking again"),
            "{answer}"
        );
        assert!(core.routines().is_empty(), "nothing saved before the yes");

        let saved = core.handle("yes", Source::Typed).await;
        assert!(
            saved.say.starts_with("Saved it: when the downloads finish"),
            "{}",
            saved.say
        );
        assert!(saved.say.contains("after the next one finishes"));
        assert_eq!(
            core.routines()[0].approved,
            vec!["system.shutdown|computer|power_target=computer".to_owned()]
        );

        // A download starts, then finishes and the folder stays quiet.
        *hands.snapshot.lock().unwrap() = kayra_routines::Snapshot {
            downloading: Some(true),
            ..Default::default()
        };
        run_all(tick_routines(&core, at("2026-12-24 10:00:00")).await).await;
        hands.snapshot.lock().unwrap().downloading = Some(false);
        run_all(tick_routines(&core, at("2026-12-24 10:00:05")).await).await;
        assert!(hands.entries().is_empty(), "not before the quiet spell");
        run_all(tick_routines(&core, at("2026-12-24 10:00:25")).await).await;
        assert_eq!(
            hands.entries(),
            vec!["system.shutdown \"computer\"".to_owned()]
        );
        assert!(core.routines().is_empty(), "a once routine deletes itself");
    }

    #[tokio::test]
    async fn an_unapproved_risky_step_asks_when_it_runs() {
        let hands = Arc::new(FakeHands::new());
        let core = Arc::new(core_with(hands.clone()));
        // As if written by hand without "approved".
        core.routines
            .lock()
            .unwrap()
            .upsert(kayra_routines::Routine {
                name: "night".into(),
                enabled: true,
                once: false,
                trigger: kayra_routines::Trigger::Startup {},
                steps: vec![kayra_routines::Step::Command {
                    text: "shut down my computer".into(),
                }],
                approved: vec![],
                created: String::new(),
            })
            .unwrap();
        let mut said = core.subscribe();
        run_all(tick_routines(&core, at("2026-12-24 22:00:00")).await).await;
        assert!(hands.entries().is_empty());
        let mut heard = Vec::new();
        while let Ok(event) = said.try_recv() {
            if let Event::Said(s) = event {
                heard.push(s);
            }
        }
        assert!(
            heard.iter().any(|s| s.contains("shut down your computer")),
            "{heard:?}"
        );
        core.handle("yes", Source::Typed).await;
        assert_eq!(
            hands.entries(),
            vec!["system.shutdown \"computer\"".to_owned()]
        );
    }

    #[tokio::test]
    async fn phrases_names_and_switches() {
        let hands = Arc::new(FakeHands::new());
        let core = Arc::new(core_with(hands.clone()));
        let saved = core
            .call_tool(
                "create_routine",
                &json!({
                    "name": "Good night",
                    "trigger": { "kind": "phrase", "phrase": "good night kayra" },
                    "steps": [
                        { "kind": "action", "tool": "set_mute", "args": { "muted": true } },
                        { "kind": "say", "text": "Sleep well." }
                    ]
                }),
            )
            .await
            .unwrap();
        assert!(saved.starts_with("Saved it"), "{saved}");

        core.handle("Good night, Kayra!", Source::Typed).await;
        assert_eq!(hands.entries(), vec!["media.mute".to_owned()]);
        core.handle("run good night", Source::Typed).await;
        assert_eq!(hands.entries().len(), 2);

        let list = core.handle("list my routines", Source::Typed).await;
        assert!(
            list.say.contains("Good night: when you say"),
            "{}",
            list.say
        );
        let off = core
            .handle("turn off the good night routine", Source::Typed)
            .await;
        assert_eq!(off.say, "The routine Good night is off.");
        core.handle("good night kayra", Source::Typed).await;
        assert_eq!(
            hands.entries().len(),
            2,
            "a switched-off phrase does nothing"
        );
        // "turn off wifi" is still Wi-Fi, not a routine.
        core.handle("turn off the wifi", Source::Typed).await;
    }

    #[tokio::test]
    async fn the_brain_cannot_save_refused_steps_or_quietly_run_approved_ones() {
        let core = Arc::new(core_with(Arc::new(FakeHands::new())));
        let refused = core
            .call_tool(
                "create_routine",
                &json!({
                    "name": "shop",
                    "trigger": { "kind": "startup" },
                    "steps": [{ "kind": "action", "tool": "browser_page", "args": { "command": "click", "name": "Buy now" } }]
                }),
            )
            .await;
        assert!(refused.is_err(), "{refused:?}");
        assert!(core.routines().is_empty());

        core.call_tool(
            "create_routine",
            &json!({
                "name": "bye",
                "trigger": { "kind": "phrase", "phrase": "bye bye" },
                "steps": [{ "kind": "action", "tool": "power", "args": { "command": "sleep" } }]
            }),
        )
        .await
        .unwrap();
        core.handle("yes", Source::Typed).await;
        assert_eq!(core.routines().len(), 1);
        let run = core
            .call_tool("run_routine", &json!({ "name": "bye" }))
            .await
            .unwrap();
        assert!(run.starts_with(NEEDS_CONFIRMATION), "{run}");
        let delete = core
            .call_tool("delete_routine", &json!({ "name": "bye" }))
            .await
            .unwrap();
        assert!(delete.starts_with(NEEDS_CONFIRMATION), "{delete}");
    }
}

mod memory_and_backups {
    use super::*;
    use kayra_brain::{BoxFuture, BrainError, BrainEvent, TurnRequest};
    use tokio::sync::mpsc::UnboundedSender;

    /// A brain that remembers what it was given.
    #[derive(Default)]
    struct Recorder(std::sync::Mutex<Vec<TurnRequest>>);

    impl Brain for Recorder {
        fn name(&self) -> &str {
            "recorder"
        }
        fn turn<'a>(
            &'a self,
            request: TurnRequest,
            events: UnboundedSender<BrainEvent>,
        ) -> BoxFuture<'a, Result<(), BrainError>> {
            self.0.lock().unwrap().push(request);
            Box::pin(async move {
                let _ = events.send(BrainEvent::Sentence("Okay.".into()));
                let _ = events.send(BrainEvent::Done);
                Ok(())
            })
        }
    }

    #[tokio::test]
    async fn remembered_facts_reach_the_brain() {
        let brain = Arc::new(Recorder::default());
        let core = Core::new(
            &Config::default(),
            &Catalogue::built_in(),
            Arc::new(FakeHands::new()),
            brain.clone(),
            Store::in_memory().unwrap(),
        );
        let r = core
            .handle("Remember that my sister's name is Asha", Source::Typed)
            .await;
        assert_eq!(
            r.say,
            "Okay, I'll remember that your sister's name is Asha."
        );
        core.handle("what's a good gift idea for her birthday", Source::Typed)
            .await;
        assert_eq!(
            brain.0.lock().unwrap()[0].memory,
            vec!["my sister's name is Asha".to_owned()]
        );
        let list = core
            .handle("what do you remember about me", Source::Typed)
            .await;
        assert!(
            list.say.contains("your sister's name is Asha"),
            "{}",
            list.say
        );
        // The log keeps that something was listed, not what.
        assert!(
            !core
                .recent_actions(5)
                .iter()
                .any(|row| row.action == "memory.list" && row.message.contains("Asha"))
        );

        let ask = core.handle("forget everything", Source::Typed).await;
        assert!(ask.say.contains("Should I go ahead"), "{}", ask.say);
        core.handle("yes", Source::Typed).await;
        assert!(core.memories().is_empty());
    }

    #[tokio::test]
    async fn backup_then_restore_round_trips_memory_and_files() {
        let root = std::env::temp_dir().join(format!("kayra-core-bk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = Paths {
            config_dir: root.join("config"),
            data_dir: root.join("data"),
        };
        std::fs::create_dir_all(&paths.config_dir).unwrap();
        std::fs::write(
            paths.config_dir.join("config.toml"),
            "assistant_name = \"Kayra\"\n",
        )
        .unwrap();
        let core = core_with(Arc::new(FakeHands::new()));
        core.set_paths(paths.clone());

        core.handle("remember that i like masala chai", Source::Typed)
            .await;
        let r = core.handle("back up my kayra data", Source::Typed).await;
        assert!(r.say.starts_with("Backed up"), "{}", r.say);

        core.handle("forget masala chai", Source::Typed).await;
        std::fs::write(
            paths.config_dir.join("config.toml"),
            "assistant_name = \"Jarvis\"\n",
        )
        .unwrap();
        assert!(core.memories().is_empty());

        let ask = core.handle("restore my last backup", Source::Typed).await;
        assert!(ask.say.contains("Restore your last backup"), "{}", ask.say);
        let done = core.handle("yes", Source::Typed).await;
        assert!(done.say.starts_with("Restored the backup"), "{}", done.say);
        assert_eq!(core.memories(), vec!["i like masala chai".to_owned()]);
        assert!(
            std::fs::read_to_string(paths.config_dir.join("config.toml"))
                .unwrap()
                .contains("Kayra")
        );
        // The state before the restore was saved too.
        let listed = core.handle("list my backups", Source::Typed).await;
        assert!(
            listed.say.starts_with("You have 2 backups"),
            "{}",
            listed.say
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}

#[tokio::test]
async fn screen_reading_and_clicks_go_through_the_gate() {
    let hands = Arc::new(FakeHands::new());
    let core = core_with(hands.clone());
    let text = core
        .call_tool("read_screen", &serde_json::json!({}))
        .await
        .unwrap();
    assert!(text.contains("could not be saved"));
    let row = &core.recent_actions(1)[0];
    assert!(
        !row.message.contains("could not be saved"),
        "screen text stays out of the log"
    );
    assert_eq!(
        core.call_tool("click_on_screen", &serde_json::json!({ "name": "OK" }))
            .await
            .unwrap(),
        "Clicked OK."
    );
    let ask = core
        .call_tool(
            "click_on_screen",
            &serde_json::json!({ "name": "Delete all" }),
        )
        .await
        .unwrap();
    assert!(ask.starts_with(NEEDS_CONFIRMATION));
    assert!(
        core.call_tool(
            "click_on_screen",
            &serde_json::json!({ "name": "Place order" })
        )
        .await
        .is_err()
    );
}

mod research {
    use super::*;
    use kayra_brain::{BoxFuture, BrainError, Depth, ResearchSettings, Researcher};

    struct FakeResearcher;

    impl Researcher for FakeResearcher {
        fn research<'a>(
            &'a self,
            topic: &'a str,
            depth: Depth,
        ) -> BoxFuture<'a, Result<String, BrainError>> {
            Box::pin(async move {
                assert_eq!(depth, Depth::Deep);
                Ok(format!(
                    "# {topic}\n\nThey store energy [1].\n\n<script>x()</script>\n\n## Sources\n\n[1] Example, https://example.com"
                ))
            })
        }
    }

    #[tokio::test]
    async fn a_report_is_written_opened_and_announced() {
        let folder = std::env::temp_dir().join(format!("kayra-reports-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let hands = Arc::new(FakeHands::new());
        let core = Arc::new(core_with(hands.clone()));
        core.enable_background();
        core.set_researcher(
            Arc::new(FakeResearcher),
            ResearchSettings {
                folder: folder.display().to_string(),
                ..Default::default()
            },
        );
        let mut events = core.subscribe();
        let r = core
            .handle("Run deep research on solid-state batteries", Source::Typed)
            .await;
        assert!(
            r.say
                .starts_with("I'm doing deep research on solid-state batteries."),
            "{}",
            r.say
        );
        let busy = core.handle("research tea", Source::Typed).await;
        assert!(busy.say.contains("still researching"), "{}", busy.say);
        core.wait_for_research().await;

        let files: Vec<String> = std::fs::read_dir(&folder)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(files.len(), 2, "{files:?}");
        let html_name = files.iter().find(|f| f.ends_with(".html")).unwrap();
        assert!(
            html_name.ends_with("solid-state batteries.html"),
            "{html_name}"
        );
        let html = std::fs::read_to_string(folder.join(html_name)).unwrap();
        assert!(!html.contains("<script>x()"));
        assert!(
            hands
                .entries()
                .iter()
                .any(|e| e.starts_with("file.open_report"))
        );
        let mut said = Vec::new();
        while let Ok(e) = events.try_recv() {
            if let Event::Said(s) = e {
                said.push(s);
            }
        }
        assert!(
            said.iter()
                .any(|s| s == "Your report on solid-state batteries is ready. I've opened it."),
            "{said:?}"
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[tokio::test]
    async fn without_a_researcher_it_says_so() {
        let core = Arc::new(core_with(Arc::new(FakeHands::new())));
        let r = core.handle("research tea", Source::Typed).await;
        assert_eq!(r.say, "Research isn't set up in this Kayra.");
    }
}

#[tokio::test]
async fn browser_extension_setup_copies_and_opens_the_folder() {
    let root = std::env::temp_dir().join(format!("kayra-ext-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let hands = Arc::new(FakeHands::new());
    let core = core_with(hands.clone());
    core.set_paths(Paths {
        config_dir: root.join("config"),
        data_dir: root.join("data"),
    });
    let r = core
        .handle("set up the browser extension", Source::Typed)
        .await;
    assert!(
        r.say
            .starts_with("The Kayra Bridge extension is ready. I've opened the folder."),
        "{}",
        r.say
    );
    assert!(root.join("data/kayra-bridge/manifest.json").exists());
    assert!(
        hands
            .entries()
            .iter()
            .any(|e| e.starts_with("kayra.open_extension_folder"))
    );
    std::fs::remove_dir_all(&root).unwrap();
}

#[tokio::test]
async fn update_checks_can_be_turned_off() {
    let mut config = Config::default();
    config.updates.enabled = false;
    let core = Core::new(
        &config,
        &Catalogue::built_in(),
        Arc::new(FakeHands::new()),
        Arc::new(NoBrain),
        Store::in_memory().unwrap(),
    );
    let r = core.handle("check for updates", Source::Typed).await;
    assert!(r.say.contains("turned off"), "{}", r.say);
}

fn notice(id: u32, app: &str, title: &str, body: &str) -> kayra_hands::Notice {
    kayra_hands::Notice {
        id,
        app: app.into(),
        title: title.into(),
        body: body.into(),
        at_unix: 1_000 + i64::from(id),
    }
}

#[tokio::test]
async fn what_did_i_miss_reads_new_notifications_once() {
    let hands = Arc::new(FakeHands::new());
    *hands.notices.lock().unwrap() = vec![
        notice(2, "WhatsApp", "Ana", "Lunch today?"),
        notice(1, "Outlook", "Rent", "Your invoice is ready"),
        notice(3, "Kayra", "Timer", "done"),
    ];
    let core = core_with(hands.clone());
    let first = core.handle("what did I miss", Source::Typed).await;
    assert!(
        first
            .say
            .starts_with("2 new notifications: 1 from WhatsApp and 1 from Outlook."),
        "{}",
        first.say
    );
    assert!(
        first.say.contains("WhatsApp, Ana: Lunch today?"),
        "{}",
        first.say
    );
    assert!(
        !first.say.contains("Timer"),
        "Kayra's own notices are skipped"
    );
    assert_eq!(
        core.handle("any new notifications", Source::Typed)
            .await
            .say,
        "Nothing new."
    );
    hands
        .notices
        .lock()
        .unwrap()
        .push(notice(4, "Teams", "Dev", "build is green"));
    let next = core.handle("what did I miss", Source::Typed).await;
    assert!(
        next.say.starts_with("1 new notification: 1 from Teams."),
        "{}",
        next.say
    );
    // The text of notifications stays out of the audit log.
    let row = core.recent_actions(1).remove(0);
    assert!(row.message.contains("not logged"), "{}", row.message);
}

#[tokio::test]
async fn a_suggestion_offers_and_yes_runs_the_offer() {
    let hands = Arc::new(FakeHands::new());
    hands.snapshot.lock().unwrap().battery = Some((9, false));
    *hands.presence.lock().unwrap() = kayra_hands::Presence {
        idle_secs: Some(5),
        busy: Some(false),
    };
    let core = core_with(hands.clone());
    let noon = chrono::NaiveDate::from_ymd_opt(2026, 12, 24)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap();
    let mut bus = core.subscribe();
    let s = core.proactive_tick(noon).await.expect("battery suggestion");
    assert!(
        s.text.starts_with("Your battery is at 9 percent"),
        "{}",
        s.text
    );
    let said = loop {
        if let Event::Said(t) = bus.recv().await.unwrap() {
            break t;
        }
    };
    assert_eq!(said, s.text);
    // Nothing more while the offer waits.
    assert!(
        core.proactive_tick(noon + chrono::Duration::hours(1))
            .await
            .is_none()
    );
    core.handle("yes", Source::Typed).await;
    assert_eq!(hands.entries(), vec!["screen.brightness_step".to_owned()]);
}

#[tokio::test]
async fn suggestions_stay_quiet_after_you_speak_and_when_told() {
    let hands = Arc::new(FakeHands::new());
    hands.snapshot.lock().unwrap().battery = Some((9, false));
    *hands.presence.lock().unwrap() = kayra_hands::Presence {
        idle_secs: Some(5),
        busy: Some(false),
    };
    let core = core_with(hands.clone());
    let noon = chrono::NaiveDate::from_ymd_opt(2026, 12, 24)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap();
    core.handle("what time is it", Source::Typed).await;
    assert!(core.proactive_tick(noon).await.is_none(), "you just spoke");
    *core.last_heard.lock().unwrap() = None;
    core.handle("dont interrupt me", Source::Typed).await;
    *core.last_heard.lock().unwrap() = None;
    assert!(core.proactive_tick(noon).await.is_none(), "told to stop");
    core.handle("turn on suggestions", Source::Typed).await;
    *core.last_heard.lock().unwrap() = None;
    let s = core.proactive_tick(noon).await.expect("back on");
    core.handle("no", Source::Typed).await;
    assert!(hands.entries().is_empty(), "no runs nothing: {:?}", s);
}

#[test]
fn suggestion_follow_ups_are_router_commands() {
    let router = kayra_router::Router::new("Kayra", Vec::new());
    for phrase in [
        "brightness down",
        "what did I miss",
        "set a timer for 5 minutes",
        "open outlook",
    ] {
        assert!(
            matches!(router.route(phrase), kayra_router::Route::Action(_)),
            "{phrase} doesn't route to an action"
        );
    }
}

fn core_on_a_form() -> (Core, Arc<std::sync::Mutex<Vec<String>>>) {
    let core = core_with(Arc::new(FakeHands::new()));
    let bridge = kayra_bridge::Bridge::new(Duration::from_secs(1));
    let ext = bridge.loopback();
    ext.hello("1.16.1");
    let acts = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = acts.clone();
    ext.serve(move |cmd, args| match cmd {
        "tabs.active" => Ok(serde_json::json!({ "id": 1, "url": "https://timesheets.example.com/week" })),
        "page.snapshot" => Ok(serde_json::json!({ "url": "https://timesheets.example.com/week", "title": "Week", "text": "", "items": [
            { "id": 1, "role": "textbox", "name": "Hours" },
            { "id": 2, "role": "button", "name": "Next" },
            { "id": 3, "role": "button", "name": "Submit timesheet" },
            { "id": 4, "role": "button", "name": "Done" }
        ]})),
        "page.act" => {
            seen.lock().unwrap().push(format!("{} {}", args["op"].as_str().unwrap(), args["id"]));
            Ok(serde_json::json!({ "ok": true }))
        }
        _ => Err(format!("unknown command {cmd}")),
    });
    core.attach_browser(bridge);
    (core, acts)
}

#[tokio::test]
async fn recipes_save_replay_and_ask_at_risky_steps() {
    let (core, acts) = core_on_a_form();
    let dir = std::env::temp_dir().join(format!("kayra-recipes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(core.load_recipes(dir.join("recipes.toml")).is_none());
    let saved = core
        .call_tool(
            "save_recipe",
            &serde_json::json!({
                "name": "timesheet",
                "site": "https://timesheets.example.com/week",
                "goal": "Fill in 8 hours and submit",
                "steps": [
                    { "op": "type", "name": "Hours", "text": "8" },
                    { "op": "click", "name": "Next" },
                    { "op": "click", "name": "Submit timesheet" },
                    { "op": "click", "name": "Done" }
                ]
            }),
        )
        .await
        .unwrap();
    assert!(
        saved.starts_with("Saved the recipe \"timesheet\" for timesheets.example.com, 4 steps"),
        "{saved}"
    );
    let file = std::fs::read_to_string(dir.join("recipes.toml")).unwrap();
    assert!(file.contains("name = \"Submit timesheet\""), "{file}");

    let asked = core.handle("run the timesheet recipe", Source::Typed).await;
    assert!(
        asked
            .say
            .starts_with("Step 3 of 4: Click Submit timesheet in Chrome?"),
        "{}",
        asked.say
    );
    assert_eq!(acts.lock().unwrap().as_slice(), ["type 1", "click 2"]);
    let done = core.handle("yes", Source::Typed).await;
    assert!(
        done.say
            .ends_with("Done: the timesheet recipe ran all 4 steps."),
        "{}",
        done.say
    );
    assert_eq!(
        acts.lock().unwrap().as_slice(),
        ["type 1", "click 2", "click 3", "click 4"]
    );

    // A step that types a password can't be saved.
    let refused = core
        .call_tool(
            "save_recipe",
            &serde_json::json!({ "name": "login", "site": "example.com", "goal": "x",
                "steps": [{ "op": "type", "name": "Password", "text": "hunter2" }] }),
        )
        .await;
    assert!(refused.is_err(), "{refused:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_recipe_stops_where_the_page_changed() {
    let (core, acts) = core_on_a_form();
    core.call_tool(
        "save_recipe",
        &serde_json::json!({ "name": "old", "site": "timesheets.example.com", "goal": "x",
            "steps": [
                { "op": "click", "name": "Next" },
                { "op": "click", "name": "Approve all" },
                { "op": "click", "name": "Done" }
            ] }),
    )
    .await
    .unwrap();
    let r = core
        .call_tool(
            "recipes",
            &serde_json::json!({ "command": "run", "name": "old" }),
        )
        .await
        .unwrap();
    assert!(r.contains("stopped at step 2 of 3"), "{r}");
    assert!(r.contains("3. click Done"), "{r}");
    assert_eq!(acts.lock().unwrap().as_slice(), ["click 2"]);
}
