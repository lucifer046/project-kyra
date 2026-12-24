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

Everything else goes to Claude, which uses three browser tools (`browser_tabs`,
`browser_page`, `browser_lookup`) and decides the steps:

- "summarize this page", "what does this page say about refunds?"
- "click on Sent", "what can I click here?", "scroll down until you see pricing"
- "search this site for council details", "type hello into the search box"
- "find the article I read yesterday about transformers" (history), "open my bookmark for the Rust book"
- "open the YouTube tab and pause the video" (several steps in one sentence)

## Safety

- **Local only.** Kayra listens on 127.0.0.1, and only the Kayra Bridge extension can connect:
  Chrome sets the `Origin` header itself, so a website can't pretend to be the extension.
- **Risky clicks ask first**: anything named like delete, send, pay, submit, publish, sign out.
  Pressing Enter in a field that isn't a search box asks too, because it may send a message.
- **Shopping stops before the cart**: add to cart, buy now, checkout and pay are refused.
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

The Python Kayra did much more in Chrome: Gmail and WhatsApp flows, Google Meet controls and
screen sharing, tab groups, downloads, form filling from saved details, video controls, the
page agent with saved recipes, and starting Chrome when it's closed. The extension still has
all of those commands; they are listed under Pending in [roadmap.md](roadmap.md) and come back
as general tools for Claude rather than one phrase pattern each.
