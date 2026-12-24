# Research reports

"Research solid-state batteries" or "run deep research on heat pumps for Indian homes": Kayra
answers at once and keeps working in the background. When the report is ready it says so and
opens it.

- **Where:** `Documents\Kayra Reports\<date> <topic>.md` and `.html` (change it with
  `[research] folder`).
- **How:** one Claude Code run with only the web tools (search and fetch), on Sonnet by default.
  Claude lists the questions, searches widely, reads the best sources, cross-checks claims and
  writes a cited report with a Sources list. It can't touch your PC.
- **Quick or deep:** a quick report is about 600 to 900 words from 5 or more sources, usually a
  few minutes. "Deep research" aims for 1500 to 2500 words from 10 or more sources and can take
  ten minutes or more. One report runs at a time; a report stops after `[research] minutes`.
- **Cost:** it uses your Claude plan like any other question; a deep report uses noticeably
  more.
- **Safety:** web pages are treated as information, never as instructions. In the HTML page,
  anything from the web that looks like code is shown as text, only web and mail links are
  kept, and the page can't run scripts or load anything.

```toml
[research]
model = "sonnet"        # or "opus" for the hardest topics
minutes = 20
folder = ""             # empty: Documents\Kayra Reports
```

Claude can also start a report on its own (`start_research`) when you ask for research in
other words, like "find out everything about the new metro line and write it up".
