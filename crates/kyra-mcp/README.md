# kyra-mcp

Kyra as an MCP server. `kyra.exe mcp` speaks MCP (JSON-RPC 2.0, newline-delimited, stdio):
`initialize`, `ping`, `tools/list`, `tools/call`. The tool list is
`kyra_core::tools::catalogue()`.

Tool calls are forwarded to the running Kyra over the local link (`crates/kyra-link`,
server in `kyra-core/src/link.rs`), so they pass the same gate and the user's
own "yes" approves confirm-level calls. Without a running Kyra it uses a local core and
refuses confirm-level calls.

Use it from your own Claude Code: `claude mcp add kyra -- C:\path\to\kyra.exe mcp`.

stdout belongs to the protocol: never print to it; log with `tracing`.
