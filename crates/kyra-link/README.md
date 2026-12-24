# kyra-link

The local link between Kyra's processes. `kyra.exe` runs the server
(`crates/kyra-core/src/link.rs`); `kyra-ui.exe` and `kyra mcp` are clients.

- Transport: TCP on 127.0.0.1, a random port, one JSON object per line.
- Discovery and auth: `%LOCALAPPDATA%\Kyra\core-endpoint.json` holds the port and a random
  token; every request carries the token.
- Ops: `tool`, `command`, `status`, `actions`, `info`, `show_ui`, `push_to_talk`,
  `subscribe` (then a stream of `LinkEvent`s).

This crate holds the protocol types (`EndpointInfo`, `Status`, `ActionRow`, `LinkEvent`) and
`CoreClient`. It has no Windows code and no dependency on the core, so the UI stays small.

Not to be confused with `kyra-bridge`, the WebSocket server the Chrome extension talks to.
