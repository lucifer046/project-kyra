# kayra-store

One SQLite file, `%LOCALAPPDATA%\Kayra\kayra.db` (bundled SQLite, no install needed).

Tables today: `audit` (every gate decision, trimmed to 5,000 rows) and `undo` (reversible
actions as JSON, trimmed to 200). Pending: memory, learned names, recipes, backups (milestone 6).

Rules: no secrets, ever. Add a table with `CREATE TABLE IF NOT EXISTS` in `Store::init` and bump
`user_version` when a migration is needed. Test with `Store::in_memory()`.
