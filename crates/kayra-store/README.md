# kayra-store

One SQLite file, `%LOCALAPPDATA%\Kayra\kayra.db` (bundled SQLite, no install needed).

Tables: `audit` (every gate decision, trimmed to 5,000 rows), `undo` (reversible actions as
JSON, trimmed to 200) and `memory` (facts you asked Kayra to remember: at most 200, 300
characters each, no duplicates). `backup_to` writes a consistent copy (`VACUUM INTO`);
`restore_from` puts one back in place while Kayra runs. Pending: learned names, recipes.

Rules: no secrets, ever. Add a table with `CREATE TABLE IF NOT EXISTS` in `Store::init` and bump
`user_version` when a migration is needed. Test with `Store::in_memory()`.
