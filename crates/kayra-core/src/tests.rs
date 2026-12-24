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
