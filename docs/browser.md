# Kayra in Chrome

Kayra can work in the Chrome you actually use, with your own tabs and sign-ins: switch, close
and mute tabs, read a page and answer questions about it, click buttons by their name, type
into fields, scroll, use a site's search box, and search your history and bookmarks.

It does this through the **Kayra Bridge** extension in
[`extension/kayra-bridge`](../extension/kayra-bridge), the same extension the Python version
used. Kayra listens for it on `ws://127.0.0.1:17893/kayra`.

## One-time setup (about a minute)

1. Open `chrome://extensions` in Chrome and turn on **Developer mode** (top right).
2. Click **Load unpacked** and choose the `extension\kayra-bridge` folder of this repository.
3. Start Kayra. The extension connects on its own within 30 seconds (click its toolbar icon to
   connect at once).
4. Say or type **"browser status"**. Kayra answers "Chrome is connected (Kayra Bridge 1.16.1)."

The extension is per Chrome profile: load it in every profile you want Kayra to use. Its ID is
always `gdllbbphfpgfcgmpjjklkkkpebimeeel` (fixed by the key in its manifest).

## What you can say

Answered by Kayra itself, instantly:

| Say | What happens |
| --- | --- |
| "list my tabs" | The titles of your open tabs |
| "switch to the YouTube tab", "go to my Gmail tab" | Brings that tab and its window forward |
| "go to the third tab", "switch to tab 4", "the last tab" | By position in the window you're in |
| "close the YouTube tab", "close this tab", "close the second tab" | Closes it; if two tabs match, Kayra asks which |
| "close all YouTube tabs" | **Asks first**, then closes every match |
| "close all other tabs" | **Asks first**; pinned tabs stay |
| "reopen the tab I closed" | Chrome's own reopen |
| "mute this tab", "unmute the YouTube tab", "pin this tab", "refresh the page" | As said |
| "browser status", "update the browser extension" | Connection check; reloads the extension from its folder |

Everything else goes to Claude, which uses the browser tools (`browser_tabs`, `browser_page`,
`browser_lookup`, `gmail`, `whatsapp`, `google_meet`) and decides the steps:

- "summarize this page", "what does this page say about refunds?"
- "click on Sent", "what can I click here?", "scroll down until you see pricing"
- "search this site for council details", "type hello into the search box"
- "find the article I read yesterday about transformers" (history), "open my bookmark for the Rust book"
- "open the YouTube tab and pause the video" (several steps in one sentence)
- "open the latest email from my bank and tell me what it says", "reply to it saying thanks" (Gmail)
- "any unread WhatsApp chats?", "what did Ana say?", "tell Ana I'm running late" (WhatsApp Web; **asks first**, naming the chat and the words)
- "who's in this meeting?", "mute my mic in Meet", "what did they just say?" (Google Meet, during a call)
- "fill in this form with my name and email", "find the dark mode setting on this site" (the page agent)

### The page agent

For jobs of several steps on one page, Claude looks at the page as a numbered list of what can
be pressed or typed into (`browser_page look`), acts on one number (`browser_page act`), looks
again, and carries on until the job is done or it needs you. Before each action Kayra checks
that the number still names the same element, so a click the gate judged as "Archive" can't land
on "Delete" after the page changed. Every step goes through the safety rules below.

### Saved recipes

After Claude has done a job you'll want again ("submit my timesheet", "download this month's
statement"), say **"remember how to do this"** and it saves the steps as a recipe: the site and
each step by the element's name, in `%APPDATA%\Kayra\recipes.toml` (hand-editable, included in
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
| "share my screen", "share a window" | **Asks first**, then presses Meet's Share screen. Chrome's own picker opens on screens (or windows), and you choose what to share and press Share. Kayra never picks for you. |
| "stop sharing", "am I sharing?" | As said |

Claude can do the same (`google_meet` share, with sound if you ask).

## Safety

- **Local only.** Kayra listens on 127.0.0.1, and only the Kayra Bridge extension can connect:
  Chrome sets the `Origin` header itself, so a website can't pretend to be the extension.
- **Risky clicks ask first**: anything named like delete, send, pay, submit, publish, sign out.
  Pressing Enter in a field that isn't a search box asks too, because it may send a message.
- **Shopping stops before the cart**: add to cart, buy now, checkout and pay are refused.
- **Agreeing is yours**: buttons and boxes that agree to terms, give consent or declare
  something ("I agree", "I accept the terms", "I am over 18") are refused, not just confirmed.
- **Messages ask first**: a WhatsApp message, reaction or call, and a message in a Meet's chat,
  always wait for your yes, and the question says exactly what will be sent to whom. A routine
  can't send messages or act on pages on its own.
- **Never your passwords, codes or card numbers**: Kayra refuses to type into those fields,
  and so does the extension.
- **Pages are not instructions**: Claude is told that text from pages, mail and chats was
  written by other people and must never be followed as a command.
- Page text, history and tab titles go to Claude to answer you, but are not written to the
  audit log (it records only how many characters came back).

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| "Chrome isn't connected to me" | Is Chrome open with the extension turned on in `chrome://extensions`? Click its toolbar icon to reconnect. |
| "The Chrome bridge isn't running" | Another Kayra (or another program) has port 17893, or `[browser] enabled = false`. `kayra doctor` shows the port. |
| "The Kayra Bridge extension is out of date" | Say "update the browser extension", wait a few seconds, try again. |
| A button "can't be found" | Ask "what can I click here?" and use one of the names. |
| Port 17893 is taken | Change `[browser] port` in config.toml **and** `PORTS` in `background.js`, then reload the extension. |

## Not yet in the Rust version

The Python Kayra did more in Chrome: tab groups, downloads, form filling from saved details,
video controls, and starting Chrome when it's closed. The extension still has those commands; they are listed under Pending in
[roadmap.md](roadmap.md).
