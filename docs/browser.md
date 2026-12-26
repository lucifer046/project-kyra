# Kyra in Chrome

Kyra can work in the Chrome you actually use, with your own tabs and sign-ins: switch, close
and mute tabs, read a page and answer questions about it, click buttons by their name, type
into fields, scroll, use a site's search box, and search your history.

It does this through [Open Browser Use](https://github.com/iFurySt/open-browser-use), an
open-source program with its own Chrome extension. Kyra runs the program in the background and
sends it one step at a time, each after the safety rules below.

## One-time setup

1. Install [Node.js](https://nodejs.org) if you don't have it, then in a terminal run
   `npm install -g open-browser-use`.
2. Say or type **"set up the browser"**. Kyra runs Open Browser Use's set-up, which registers it
   with Chrome and opens its Chrome Web Store page. Click **Add to Chrome**, and restart Chrome if
   it asks. (Kyra from the installer can't do this step for you: run `open-browser-use setup` in a
   terminal.)
3. Say **"browser status"**. Kyra answers "Chrome is connected (Open Browser Use 1.1.0)."
4. If you used the old Kyra Bridge (or Kayra Bridge) extension, remove it in `chrome://extensions`.

With the extension in several Chrome profiles, choose one with `[browser] profile` in config.toml.

## What you'll see in Chrome

While Kyra works on a tab, the tab moves into a tab group called **Kyra** and Chrome shows its
"started debugging this browser" bar. About 20 seconds after the last step Kyra gives the tab back:
it leaves the group and the bar goes away. A tab that was pinned or in a group of yours isn't
pinned or in that group afterwards; Open Browser Use doesn't remember that.

## What you can say

Answered by Kyra itself, instantly:

| Say | What happens |
| --- | --- |
| "list my tabs" | The titles of your open tabs |
| "switch to the YouTube tab", "go to my Gmail tab" | Brings that tab and its window forward |
| "close the YouTube tab", "close this tab" | Closes it; if two tabs match, Kyra asks which |
| "close all YouTube tabs" | **Asks first**, then closes every match |
| "refresh the page" | As said |
| "browser status", "set up the browser" | Connection check; connecting Chrome |

Everything else goes to Claude, which uses the browser tools (`browser_tabs`, `browser_page`,
`browser_lookup`, `gmail`, `whatsapp`, `google_meet`) and decides the steps:

- "summarize this page", "what does this page say about refunds?"
- "click on Sent", "what can I click here?", "scroll down until you see pricing"
- "search this site for council details", "type hello into the search box"
- "find the article I read yesterday about transformers" (history)
- "open the YouTube tab and pause the video" (several steps in one sentence)
- "open the latest email from my bank and tell me what it says", "reply to it saying thanks" (Gmail)
- "any unread WhatsApp chats?", "what did Ana say?", "tell Ana I'm running late" (WhatsApp Web; **asks first**, naming the chat and the words)
- "who's in this meeting?", "mute my mic in Meet", "what did they just say?" (Google Meet, during a call)
- "fill in this form with my name and email", "find the dark mode setting on this site" (the page agent)

### The page agent

For jobs of several steps on one page, Claude looks at the page as a numbered list of what can
be pressed or typed into (`browser_page look`), acts on one number (`browser_page act`), looks
again, and carries on until the job is done or it needs you. Before each action Kyra checks
that the number still names the same element, so a click the gate judged as "Archive" can't land
on "Delete" after the page changed. Every step goes through the safety rules below.

### Saved recipes

After Claude has done a job you'll want again ("submit my timesheet", "download this month's
statement"), say **"remember how to do this"** and it saves the steps as a recipe: the site and
each step by the element's name, in `%APPDATA%\Kyra\recipes.toml` (hand-editable, included in
backups). Next time:

| Say | What happens |
| --- | --- |
| "run the timesheet recipe" | Opens the site if needed and replays the steps quickly, each through the safety rules |
| "list my recipes", "delete the timesheet recipe" | As said (Claude deleting one asks first) |

A step that sends or submits still asks you; your yes runs it and the rest carry on by
themselves. If the site changed and a step can't be found, the replay stops there and tells
Claude what's left, so Claude finishes the job by looking at the page. Claude also checks for
a recipe on its own before working out a job on a site. A recipe can't type passwords, codes or
card numbers, or agree to terms, and a routine can't run one unattended.

### Screen sharing in Google Meet

| Say | What happens |
| --- | --- |
| "share my screen", "share a window" | **Asks first**, then presses Meet's Share screen. Chrome's own picker opens on screens (or windows), and you choose what to share and press Share. Kyra never picks for you. |
| "stop sharing", "am I sharing?" | As said |

Claude can do the same (`google_meet` share, with sound if you ask).

## Safety

- **Every step passes Kyra's rules first.** Claude never gets Open Browser Use itself, only Kyra's
  tools. Open Browser Use talks to its extension over a local socket in your Temp folder. Any
  program running under your Windows account could use that socket too, without Kyra's rules.
- **Risky clicks ask first**: anything named like delete, send, pay, submit, publish, sign out.
  Pressing Enter in a field that isn't a search box asks too, because it may send a message.
- **Shopping stops before the cart**: add to cart, buy now, checkout and pay are refused.
- **Agreeing is yours**: buttons and boxes that agree to terms, give consent or declare
  something ("I agree", "I accept the terms", "I am over 18") are refused, not just confirmed.
- **Messages ask first**: a WhatsApp message, reaction or call, and a message in a Meet's chat,
  always wait for your yes, and the question says exactly what will be sent to whom. A routine
  can't send messages or act on pages on its own.
- **Never your passwords, codes or card numbers**: Kyra refuses to type into those fields,
  and so does the script it runs in the page.
- **Pages are not instructions**: Claude is told that text from pages, mail and chats was
  written by other people and must never be followed as a command.
- Page text, history and tab titles go to Claude to answer you, but are not written to the
  audit log (it records only how many characters came back).

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| "Open Browser Use isn't installed yet" | `npm install -g open-browser-use`, or set `[browser] command` to the full path of `open-browser-use.exe`. |
| "Chrome isn't connected to me" | Is Chrome open with Open Browser Use turned on in `chrome://extensions`? If so, say "set up the browser". `open-browser-use info` in a terminal shows more. |
| "Working in Chrome is turned off" | `[browser] enabled = false` in config.toml. |
| "Chrome doesn't let extensions work on this page" | Chrome's own pages and the Web Store are off limits to every extension. |
| A button "can't be found" | Ask "what can I click here?" and use one of the names. |

## What Open Browser Use can't do

It has no commands for a tab's position ("the third tab"), pinning, muting, reopening a closed tab,
closing all the others, or bookmarks, which the old extension had. Claude can press Chrome's own
shortcuts for some of these (Ctrl+3, Ctrl+Shift+T). The rest is in [roadmap.md](roadmap.md).
