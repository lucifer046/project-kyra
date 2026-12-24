# Screen reading

"What's on my screen?", "what does this error say?", "read this to me": Claude reads the
window you're using as text and answers. No picture leaves your PC.

- Kayra reads the window through **UI Automation**, the same view a screen reader uses: the
  title, text, buttons, links, tabs and what fields contain. Password fields are never read.
- If an app shows too little text that way (some games and custom-drawn apps), Windows' own
  offline **OCR** reads the window's pixels instead.
- "Click OK", "press Save": Claude can press a control by its name (`click_on_screen`), through
  UI Automation, never by guessing where to click. Buttons that delete, send or pay ask first,
  and shopping steps are refused, as everywhere in Kayra. For web pages in Chrome, the
  browser tools are used instead (`browser.md`).
- Screen text goes to Claude to answer you, but the action log keeps only its length.

Pending: sending a screenshot to Claude after you say yes, for things text can't describe.
