<div align="center">

# Kyra

**An open-source desktop AI assistant you talk to.**<br>
It answers, researches, and operates your computer.

[![License: MIT](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)
![Python 3.10–3.14](https://img.shields.io/badge/python-3.10%E2%80%933.14-blue.svg)
![Windows and Linux](https://img.shields.io/badge/platform-Windows%20%7C%20Linux-lightgrey.svg)

[Quick start](#quick-start) · [What to say](#what-to-say) · [User guide](docs/USER_GUIDE.md) · [Docs](docs/README.md) · [Known bugs](docs/roadmap/BUGS.md)

</div>

> **Kyra was called Kayra** until December 2026. This Python version still uses the old name inside
> the app and its code, so call it "Kayra" when you speak to it.

## What it does

- **Talks with you** by voice or text, remembers what you ask it to, and stops mid-sentence when you say "stop".
- **Controls your computer:** apps, windows, media, volume, Wi-Fi, files, screenshots and timers.
- **Controls Chrome** (Linux): tabs, Gmail, Calendar, WhatsApp and Google Meet, through its own extension.
- **Searches the web** live, or writes a full research report.
- **Follows your hand** as a mouse pointer through the webcam, if you turn it on.
- **Asks first** before risky actions such as shutting down the computer.

## Quick start

You need Python 3.10–3.14, a microphone, and Chrome or Edge (on Linux, Google Chrome).

```bash
git clone https://github.com/lucifer046/project-kyra.git
cd project-kyra
python setup.py    # once: installs everything and asks for API keys
python run.py      # every time
```

On Linux, use `python3`. Say yes when setup offers the faster speech model.

**Kyra needs one AI model to think with.** Either works:

- **Local:** a running [LM Studio](https://lmstudio.ai) or other OpenAI-compatible server. Used first when available.
- **Cloud:** one API key for Claude, Groq or Gemini, entered in setup or Settings.

## What to say

| Say | Kyra |
| --- | --- |
| "open YouTube" | opens the app or site |
| "set volume to 40%" | changes the setting |
| "set a timer for 5 minutes" | notifies you when it ends |
| "what's the weather in Tokyo" | searches the web and answers |
| "run deep research on solid state batteries" | writes a report into `Reports/` |
| "stop" · "go to sleep" · "exit" | goes quiet · stands by · quits |

The [user guide](docs/USER_GUIDE.md#command-reference) has the full list.

## How it works

```mermaid
flowchart LR
    A[Voice or text] --> B[Understand the request]
    B --> C[Chat]
    B --> D[Web search and research]
    B --> E[Safety check] --> F[Your desktop]
    C & D & F --> G[Spoken reply]
```

## Platforms

| | Windows 10/11 | Linux (Hyprland) | Other Linux |
| --- | :---: | :---: | :---: |
| Voice, chat, search, research | ✅ | ✅ | ✅ |
| Apps, media, system control | ✅ | ✅ | ✅ |
| Windows and workspaces | ✅ | ✅ | — |
| Chrome extension | — | ✅ | — |

[Omarchy](docs/platforms/OMARCHY.md) is the main Linux target. An NVIDIA GPU is optional and only speeds up speech.

## Privacy

Memory, logs and settings stay on your computer, and Kyra's voice is generated offline. Three things go online: **microphone audio** (to the browser's speech service, Google or Microsoft), **web searches**, and **your requests** if you use a cloud model. [Details](docs/USER_GUIDE.md#privacy-and-your-data).

## Help and contributing

- **Something not working?** Run `python run.py --doctor`, then see the [debugging guide](docs/USER_GUIDE.md#debugging-guide).
- **Found a bug?** [Open an issue](https://github.com/lucifer046/project-kyra/issues).
- **Want to contribute?** Read [`AGENTS.md`](AGENTS.md), and run `python tests/run_all.py` before a pull request.

## License

[MIT](LICENSE) © 2026 Divya Prakash. The bundled Kokoro voice model is Apache-2.0, and some dependencies are GPL or LGPL; [see the note](docs/USER_GUIDE.md#third-party-licenses).
