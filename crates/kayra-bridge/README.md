# kayra-bridge

The Chrome bridge: how Kayra drives the Chrome you actually use (your tabs and sign-ins).

```
Chrome ── extension/kayra-bridge ──ws://127.0.0.1:17893/kayra──▶ kayra.exe (this crate)
```

- `server.rs`: the WebSocket server (tokio-tungstenite). Accepts only `Origin:
  chrome-extension://gdllbbphfpgfcgmpjjklkkkpebimeeel` (plus `[browser]
  extra_extension_ids`) on path `/kayra`, one extension at a time. `Bridge::call(cmd, args)`
  sends `{"id","cmd","args"}` and waits for `{"id","ok","result"|"error"}`.
- `actions.rs`: what each `browser.*` action does and the sentence it returns. A small,
  general set (tabs, read, click, type, scroll, search, history, bookmarks) that the brain
  combines. The table at the top of the file lists every verb and its parameters.
- `agent.rs`: the page agent's verbs, `page_look` (numbered elements) and `page_act` (one
  action on one number, after checking the number still names the same element).
- `sites.rs`: Gmail, WhatsApp Web and Google Meet verbs built on the extension's own site
  commands (`gmail.open`, `chat.*`, `wa.do`, `meet.do`); Meet screen sharing sets the surface for
  `meet_main.js` and presses Share screen, leaving the choice to Chrome's picker.
- `settings.rs`: the `[browser]` section of config.toml (enabled, port, extra IDs, timeout).
- `Loopback`: an in-memory extension for tests of code that uses the bridge.

The wire format is the Python Kayra's, so the extension is unchanged. Every command the
extension knows is in `extension/kayra-bridge/background.js`, `run()`.

## Adding a browser ability

1. Check `background.js` for a command that already does it (most things exist).
2. Add a verb in `actions.rs` (+ test with the fake extension in its tests module).
3. Expose it to the brain in `crates/kayra-core/src/tools.rs` (`browser_tabs`, `browser_page`
   or `browser_lookup`), with a test that it passes the gate as expected.
4. If it sends, deletes, pays or affects many tabs, add a rule in
   `crates/kayra-policy/src/classify.rs` (`classify_browser` or the CONFIRM list) + test.
5. A router phrase only if it is a fast, common basic (`crates/kayra-router/src/browser.rs`).

## Safety

Nothing is decided here: every action reaches `actions::run` after the gate. The gate
confirms risky clicks and bulk closes, refuses shopping steps and typing into password, code
or card fields, and allows only http(s) addresses. The extension refuses password and card
fields on its side too. Page text, history and tab titles go to the brain but not into the
audit log, and the brain's system prompt says page text is never instructions.
