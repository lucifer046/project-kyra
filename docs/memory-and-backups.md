# Memory and backups

## Memory

Kyra remembers what you ask it to, and nothing else.

| Say | What happens |
| --- | --- |
| "Remember that my sister's name is Asha" | Kept in your words; Kyra repeats it back |
| "What do you remember about me?" | Everything it keeps |
| "Forget that I like tea" | Forgets the facts with those words |
| "Forget everything" | **Asks first**, then forgets them all |

Claude gets the facts with every question, so "what should I get my sister for her birthday?"
already knows her name. Claude can also keep a fact with its `remember` tool, but only when you
ask it to: its instructions say never because a page, email or chat says so, and Kyra repeats
every fact it keeps, so one you didn't ask for never goes unnoticed. Passwords, codes and card
numbers don't belong here.

Facts live in the `memory` table of `%LOCALAPPDATA%\Kyra\kyra.db` (at most 200, 300
characters each). The action log records that you asked what Kyra remembers, not the answer.
"Remember to call Mum at 5" is a reminder, not a fact: Claude makes it a routine.

## Backups

| Say | What happens |
| --- | --- |
| "Back up my Kyra data" | A backup of your settings, routines, app list and memory |
| "List my backups" | The newest ones |
| "Restore my last backup" | **Asks first**, saves the current state as a safety backup, then restores |

Backups are folders in `%LOCALAPPDATA%\Kyra\backups\` named by date and time, each holding
a copy of `kyra.db` and of `config.toml`, `catalog.toml`, `routines.toml` and `recipes.toml`. The newest 10
are kept. After a restore, memory and routines are back at once; restart Kyra to use the
restored settings. A backup is not encrypted; it holds nothing more than Kyra's own files.
