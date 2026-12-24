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
