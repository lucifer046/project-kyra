# kayra-mcp

Kayra as an MCP server. `kayra.exe mcp` speaks MCP (JSON-RPC 2.0, newline-delimited, stdio):
`initialize`, `ping`, `tools/list`, `tools/call`. The tool list is
`kayra_core::tools::catalogue()`.

Tool calls are forwarded to the running Kayra through `endpoint` (127.0.0.1, random port,
token in `%LOCALAPPDATA%\Kayra\core-endpoint.json`), so they pass the same gate and the user's
own "yes" approves confirm-level calls. Without a running Kayra it uses a local core and
refuses confirm-level calls.

Use it from your own Claude Code: `claude mcp add kayra -- C:\path\to\kayra.exe mcp`.

stdout belongs to the protocol: never print to it; log with `tracing`.
