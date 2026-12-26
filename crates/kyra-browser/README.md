# kyra-browser

How Kyra works in the Chrome you actually use (your tabs and sign-ins), through
[Open Browser Use](https://github.com/iFurySt/open-browser-use) (OBU). User docs: `docs/browser.md`.

```
kyra.exe (this crate) ── stdio ──▶ open-browser-use mcp ── local socket ──▶ OBU host ──▶ OBU extension
```

- `browser.rs`: `Browser`, the handle the core holds. `Browser::call(cmd, args)` runs one command;
  `Browser::fake` is a stand-in Chrome for tests.
- `obu.rs`: finds and runs OBU, and borrows a tab for a job (`hold`, `release`). Kyra claims every
  tab it touches, even ones it opened, because OBU closes unclaimed ones when a session ends.
- `commands.rs`: the commands (`tabs.list`, `page.click`, `chat.open`...) on top of OBU's methods
  and Chrome DevTools. The table at the top lists them.
- `page.js`: what runs inside a page, in Kyra's own isolated world. `meet_share.js` is the hint for
  Meet's share picker, in the page's world.
- `actions.rs`: what each `browser.*` action does and the sentence it returns. The table at the top
  lists every verb and its parameters.
- `agent.rs`: the page agent's verbs, `page_look` (numbered elements) and `page_act` (one action on
  one number, after checking the number still names the same element).
- `sites.rs`: Gmail, WhatsApp Web and Google Meet.
- `settings.rs`: the `[browser]` section of config.toml.

## Adding a browser ability

1. Add a command in `commands.rs` (a function in `page.js` if it happens inside the page).
2. Add a verb in `actions.rs` (+ test with `Browser::fake`).
3. Expose it to the brain in `crates/kyra-core/src/tools.rs` (`browser_tabs`, `browser_page` or
   `browser_lookup`), with a test that it passes the gate as expected.
4. If it sends, deletes, pays or affects many tabs, add a rule in
   `crates/kyra-policy/src/classify.rs` (`classify_browser` or the CONFIRM list) + test.
5. A router phrase only if it is a fast, common basic (`crates/kyra-router/src/browser.rs`).

## Safety

Nothing is decided here: every action reaches `actions::run` after the gate. The gate confirms
risky clicks and bulk closes, refuses shopping steps and typing into password, code or card fields,
and allows only http(s) addresses; `page.js` refuses password and card fields too. Page text,
history and tab titles go to the brain but not into the audit log, and the brain's system prompt
says page text is never instructions. The brain never gets OBU's own MCP server.
