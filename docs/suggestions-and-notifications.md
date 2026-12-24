# Suggestions and notifications

## "What did I miss?"

Kayra reads the notifications Windows is holding (WhatsApp, Outlook, Teams, reminders, any
app that shows them) and says the new ones:

| Say | What happens |
| --- | --- |
| "what did I miss", "any new notifications", "who messaged me", "read my notifications" | The ones you haven't heard yet, grouped by app ("2 new notifications: 1 from WhatsApp and 1 from Outlook", then each one) |
| "read all my notifications" | Everything Windows is holding, newest first |

Claude has the same through its `notifications` tool, so "did my bank email me?" or "summarize
what came in this morning" work too.

- **The first time**, Windows asks whether Kayra may read your notifications. You can change
  your answer in Settings > Privacy & security > Notifications. Only your own request can bring
  that prompt up: background checks never ask.
- **Needs package identity**: the installed Kayra has it; a development build needs the
  development identity (`packaging/windows/dev-identity`).
- **Nothing is saved**: Kayra remembers which notifications it already told you about until
  it restarts, and their text stays out of the audit log. It never dismisses a notification.
- Notification text is written by other people, and Claude is told never to follow
  instructions in it.

Code: `crates/kayra-core/src/inbox.rs`, Windows side `crates/kayra-hands/src/win/notices.rs`.

## Suggestions: Kayra speaking first

Now and then Kayra says something you didn't ask for, when it's useful:

| Kind | When | What Kayra offers |
| --- | --- | --- |
| Battery | Below 15 percent and not charging (once per discharge) | Lower the screen brightness |
| Messages | New notifications since it last mentioned any (at most every 45 minutes) | Read them |
| Break | 90 minutes of activity without a 5-minute pause | A 5-minute timer |
| Habit | An app you opened on 3 or more of the last 14 days, within half an hour of now, not opened yet today | Open it |

Every suggestion ends with an offer. Say **"yes"** (after the wake word, or typed in the command
bar) within two minutes and Kayra does it, through the same safety gate as any request; **"no"**
makes that kind of suggestion half as frequent until Kayra restarts. Anything else just moves on.

**When Kayra stays quiet:** while it's busy or waiting for a yes, for 90 seconds after you last
spoke to it, when nobody has touched the PC for 5 minutes, when Windows says not to disturb
(Focus, presentation mode, a full-screen game or video, the screen locked), during quiet hours
(22:30 to 08:00), after 6 suggestions in a day, and within 20 minutes of the last one. The same
sentence never comes twice in 6 hours.

**Turning them off:** "stop suggestions" or "don't interrupt me" (until Kayra restarts; "turn on
suggestions" brings them back), or `[suggestions] enabled = false` in config.toml for good. Each
kind has its own switch there too (`docs/configuration.md`).

### Why the decision isn't made by Claude

Kayra looks every 30 seconds. Asking Claude each time whether to speak would be a cloud call
twice a minute all day, costing usage and battery for a "no" almost every time. So the decision
is a small set of readable rules over things Kayra already knows (`crates/kayra-core/src/proactive.rs`),
and Claude comes in the moment you say yes. To add a kind: a field in `Signals`, a candidate
in `Engine::candidate` with its own cooldown, and a test.
