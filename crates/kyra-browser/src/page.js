// The functions Kyra runs inside a page, sent by commands.rs through Open Browser Use
// (Runtime.evaluate, in Kyra's own isolated world: they share the page's DOM, not its scripts).
// They never type into password, code or card fields.

function pageText(max) {
  const main = document.querySelector("main,[role=main]") || document.body;
  const text = (main ? main.innerText : document.body.innerText) || "";
  return {title: document.title, url: location.href, text: text.replace(/\n{3,}/g, "\n\n").slice(0, max)};
}

function pageClick(text, nth) {
  // Injected functions are serialised on their own, so helpers must live inside them.
  //
  // MATCHING, best first (the first tier with any hit wins):
  //   3   exact accessible name               "Sent" == "Sent"
  //   2.5 same words ignoring plurals         "all mails" == "All Mail"
  //   2   name starts with the words          "more" -> "More labels"
  //   1.5 every spoken word is in the name    "load more" ~ "Show more messages" (load=show)
  //   1   the words appear inside the name    "reply" in "Reply all"
  // and, when nothing named matches, a VISIBLE TEXT fallback: the smallest element whose own
  // text is the phrase, clicked through its nearest clickable ancestor (Gmail's spans).
  const SYN = {load: "show", view: "show", mails: "mail", emails: "mail", email: "mail",
               settings: "setting", options: "option", button: "", link: "", tab: "", icon: ""};
  const norm = (s) => String(s || "").toLowerCase().replace(/\(.*?\)/g, " ").replace(/[^\p{L}\p{N}]+/gu, " ").trim();
  const stem = (w) => (SYN[w] !== undefined ? SYN[w] : w).replace(/(ies)$/, "y").replace(/(?<=..)(es|s)$/, "");
  const words = (s) => norm(s).split(" ").map(stem).filter(Boolean);
  const want = norm(text);
  const wantWords = words(text);
  if (!want || !wantWords.length) return {clicked: false, reason: "nothing to click"};
  const sel = "button,a,[role=button],[role=link],[role=menuitem],[role=menuitemradio],[role=menuitemcheckbox]," +
    "[role=tab],[role=option],[role=checkbox],[role=switch],[role=radio],[role=treeitem],[role=row]," +
    "input[type=button],input[type=submit],input[type=checkbox],input[type=radio],summary,label," +
    "[aria-label],[data-tooltip],[jsname][tabindex],[tabindex='0'],[jsaction*='click']";
  const all = [];
  const walk = (root) => {
    root.querySelectorAll(sel).forEach((el) => all.push(el));
    root.querySelectorAll("*").forEach((el) => { if (el.shadowRoot) walk(el.shadowRoot); });
  };
  walk(document);
  const visible = (el) => {
    const r = el.getBoundingClientRect(); const st = getComputedStyle(el);
    return r.width > 1 && r.height > 1 && st.visibility !== "hidden" && st.display !== "none" && parseFloat(st.opacity || "1") > 0.05;
  };
  const scoreName = (raw) => {
    const n = norm(raw); if (!n) return 0;
    if (n === want) return 3;
    const nw = words(raw);
    if (nw.join(" ") === wantWords.join(" ")) return 2.5;
    if (n.startsWith(want + " ") || nw.slice(0, wantWords.length).join(" ") === wantWords.join(" ")) return 2;
    if (nw.length <= 8 && wantWords.every((w) => nw.includes(w))) return 1.5;
    if ((" " + n + " ").includes(" " + want + " ")) return 1;
    return 0;
  };
  // ORDER MATTERS FOR COST. Names are scored first and visibility is checked only for the
  // few elements that matched: `getComputedStyle` + a layout read on every candidate of a
  // Gmail- or YouTube-sized page was most of the time a click took. `innerText` also forces
  // layout, so it is read only for elements small enough to be a control at all.
  const scored = [];
  for (const el of all) {
    if (el.matches("input[type=password]")) continue;
    const raw = el.textContent || "";
    const text = raw.length <= 400 ? (el.innerText || "").trim() : "";
    const names = [el.getAttribute("aria-label"), el.getAttribute("data-tooltip"), el.getAttribute("title"),
                   el.value, text.length <= 80 ? text : "", el.getAttribute("alt")].filter(Boolean);
    let score = 0, label = names[0] || text;
    for (const n of names) { const sc = scoreName(n); if (sc > score) { score = sc; label = n; } }
    if (score && visible(el)) scored.push({el, score, label});
  }
  let top = [];
  if (scored.length) {
    const best = Math.max(...scored.map((s) => s.score));
    top = scored.filter((s) => s.score === best);
    // Innermost element wins among equals: a button inside a labelled container is the target.
    top = top.filter((s) => !top.some((o) => o !== s && s.el.contains(o.el)));
  } else {
    // Visible-text fallback.
    const it = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    let node;
    while ((node = it.nextNode())) {
      if (scoreName(node.textContent) < 2.5) continue;
      const el = node.parentElement;
      if (!el || !visible(el)) continue;
      const target = el.closest("a,button,[role],[tabindex],[jsaction]") || el;
      if (!top.some((t) => t.el === target)) top.push({el: target, score: 0.5, label: node.textContent.trim()});
    }
  }
  if (!top.length) return {clicked: false, reason: "not found"};
  const index = nth === -1 ? top.length - 1 : Math.min(Math.max(1, nth) - 1, top.length - 1);
  const pick = top[index];
  pick.el.scrollIntoView({block: "center", inline: "center"});
  const r = pick.el.getBoundingClientRect();
  const opts = {bubbles: true, cancelable: true, view: window, clientX: r.x + r.width / 2, clientY: r.y + r.height / 2, button: 0};
  for (const type of ["pointerdown", "mousedown", "pointerup", "mouseup"]) {
    pick.el.dispatchEvent(new (type.startsWith("pointer") ? PointerEvent : MouseEvent)(type, opts));
  }
  pick.el.click();
  return {clicked: true, label: String(pick.label).trim().slice(0, 80), matches: top.length,
          exact: pick.score >= 2.5};
}

function gmailOpen(which, nth, query) {
  // Gmail's message list: one <tr class="zA"> per conversation ("zE" = unread). Sender in an
  // element carrying an `email` attribute, subject in `.bog`, full timestamp in the date
  // cell's `title`. Opening = the same mouse sequence a click on the subject produces.
  const rows = Array.from(document.querySelectorAll("tr.zA")).filter((r) => {
    const b = r.getBoundingClientRect(); return b.width > 0 && b.height > 0;
  });
  if (!rows.length) return {opened: false, reason: "no emails visible"};
  const info = (r) => {
    const who = r.querySelector("[email]");
    const dateEl = r.querySelector(".xW span[title], td.xW [title], .apt [title]");
    const title = dateEl ? dateEl.getAttribute("title") : "";
    let ts = Date.parse(String(title).replace(/^[A-Za-z]{3},\s*/, "").replace(/\s+at\s+/, " "));
    return {name: who ? (who.getAttribute("name") || who.innerText) : "", email: who ? who.getAttribute("email") : "",
            subject: ((r.querySelector(".bog") || {}).innerText || "").trim(), title, ts: isNaN(ts) ? 0 : ts,
            unread: r.classList.contains("zE")};
  };
  let pool = rows.map((r, i) => ({r, i, info: info(r)}));
  const q = String(query || "").toLowerCase().trim();
  // 1.16.1: "iitm bs meet up team" finds "IITM BS Meetup Team" — spaces and punctuation are not
  // part of a name, and every spoken word being there (in any order) is a match too.
  const compact = (x) => String(x || "").toLowerCase().replace(/[^a-z0-9]+/g, "");
  const qWords = q.split(/\s+/).map(compact).filter((w) => w.length > 1);
  if (q) pool = pool.filter((p) => {
    const text = (p.info.name + " " + p.info.email + " " + p.info.subject).toLowerCase();
    const flat = compact(text);
    return text.includes(q) || (compact(q) && flat.includes(compact(q))) ||
      (qWords.length > 1 && qWords.every((w) => flat.includes(w)));
  });
  if (which === "unread") pool = pool.filter((p) => p.info.unread);
  if (!pool.length) return {opened: false, reason: q ? "no email matches " + q : "no matching email"};
  let pick;
  if (which === "latest") pick = pool.slice().sort((a, b) => b.info.ts - a.info.ts || a.i - b.i)[0];
  else if (which === "oldest") pick = pool.slice().sort((a, b) => a.info.ts - b.info.ts)[0];
  else if (which === "last") pick = pool[pool.length - 1];
  else pick = pool[Math.min(Math.max(1, nth || 1) - 1, pool.length - 1)];
  const target = pick.r.querySelector(".bog, .xT, .y6") || pick.r;
  target.scrollIntoView({block: "center"});
  const b = target.getBoundingClientRect();
  const opts = {bubbles: true, cancelable: true, view: window, clientX: b.x + 4, clientY: b.y + b.height / 2, button: 0};
  for (const type of ["mousedown", "mouseup", "click"]) target.dispatchEvent(new MouseEvent(type, opts));
  return {opened: true, from: pick.info.name || pick.info.email, subject: pick.info.subject, date: pick.info.title,
          count: pool.length};
}

function pageType(field, text, submit, clear) {
  const norm = (s) => String(s || "").toLowerCase().replace(/[^\p{L}\p{N}]+/gu, " ").trim();
  const want = norm(field);
  const inputs = Array.from(document.querySelectorAll("input,textarea,[contenteditable=true],[contenteditable=''],[role=textbox],[role=combobox]"))
    .filter((el) => { const r = el.getBoundingClientRect(); return r.width > 1 && r.height > 1; })
    .filter((el) => !["hidden", "submit", "button", "checkbox", "radio", "file"].includes((el.type || "").toLowerCase()));
  const labelOf = (el) => {
    const parts = [el.getAttribute("aria-label"), el.placeholder, el.name, el.id, el.title,
                   el.getAttribute("data-placeholder")];
    if (el.id) { const l = document.querySelector(`label[for="${CSS.escape(el.id)}"]`); if (l) parts.push(l.innerText); }
    const wrap = el.closest("label"); if (wrap) parts.push(wrap.innerText);
    return parts.filter(Boolean).map(norm);
  };
  let target = null;
  if (want) {
    target = inputs.find((el) => labelOf(el).some((n) => n === want)) ||
             inputs.find((el) => labelOf(el).some((n) => n.includes(want)));
  } else {
    target = inputs.includes(document.activeElement) ? document.activeElement : inputs[0];
  }
  if (!target) return {typed: false, reason: "field not found"};
  if ((target.type || "").toLowerCase() === "password" || /pass(word|code)|\bpin\b|cvv|card number/.test(labelOf(target).join(" ")))
    return {typed: false, reason: "password or payment field — Kyra never types into those"};
  target.focus();
  if (target.isContentEditable || target.getAttribute("role") === "textbox" && !("value" in target)) {
    if (clear) document.execCommand("selectAll", false);
    if (text) document.execCommand("insertText", false, text);
    else if (clear) document.execCommand("delete", false);
  } else {
    const proto = target.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    const setter = Object.getOwnPropertyDescriptor(proto, "value").set;
    setter.call(target, clear ? text : (target.value || "") + text);
    target.dispatchEvent(new Event("input", {bubbles: true}));
    target.dispatchEvent(new Event("change", {bubbles: true}));
  }
  if (submit) {
    const enter = {key: "Enter", code: "Enter", keyCode: 13, which: 13, bubbles: true};
    target.dispatchEvent(new KeyboardEvent("keydown", enter));
    target.dispatchEvent(new KeyboardEvent("keyup", enter));
    if (target.form && target.form.requestSubmit) { try { target.form.requestSubmit(); } catch (e) {} }
  }
  return {typed: true, field: labelOf(target)[0] || "field"};
}

// scrolls what the user is LOOKING at. Gmail, WhatsApp, Docs and most web apps never
// scroll the window: the mail, the chat or the list is a box inside the page, and
// window.scrollBy moved nothing while Kyra said "Done". The box is the scrollable ancestor of
// what sits in the middle of the view (or at the left edge for where = "side"), else the
// biggest scrollable box, else the page. `moved` is measured, never assumed.
function pageScroll(direction, until, where, amount) {
  if (until) {
    const want = String(until).toLowerCase();
    const it = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    let n; while ((n = it.nextNode())) {
      if ((n.textContent || "").toLowerCase().includes(want)) {
        const el = n.parentElement; const r = el.getBoundingClientRect();
        if (r.height > 0) { el.scrollIntoView({block: "center"}); return {found: true}; }
      }
    }
    return {found: false};
  }
  const page = document.scrollingElement || document.documentElement;
  const scrolls = (el) => {
    if (!el || el === document.body || el === document.documentElement || el === page) return false;
    const r = el.getBoundingClientRect();
    if (r.width < 60 || r.height < 60 || r.bottom <= 0 || r.top >= innerHeight) return false;
    return /(auto|scroll|overlay)/.test(getComputedStyle(el).overflowY) && el.scrollHeight > el.clientHeight + 8;
  };
  const above = (el) => {
    while (el && el !== document.body && el !== document.documentElement) {
      if (scrolls(el)) return el;
      el = el.parentElement || (el.getRootNode && el.getRootNode().host) || null;
    }
    return null;
  };
  const inside = (root) => {
    if (!root) return null;
    let best = null, area = 0;
    for (const el of [root, ...root.querySelectorAll("*")]) {
      if (!scrolls(el)) continue;
      const r = el.getBoundingClientRect(); const a = r.width * Math.min(r.height, innerHeight);
      if (a > area) { best = el; area = a; }
    }
    return best;
  };
  const at = (fx, fy) => above(document.elementFromPoint(innerWidth * fx, innerHeight * fy));
  const side = /^(side|sidebar|list|chats|chat list|menu)$/.test(String(where || ""));
  const pageScrolls = page.scrollHeight > innerHeight + 8;
  const boxes = [];
  if (location.hostname === "web.whatsapp.com") {
    const chats = document.querySelector("#pane-side");
    const main = document.querySelector("#main");
    boxes.push(side || !main ? above(chats) || inside(chats) : inside(main));
  } else if (side) {
    boxes.push(at(0.1, 0.5));
  } else {
    boxes.push(at(0.5, 0.5), at(0.5, 0.3), at(0.65, 0.65));
  }
  if (!pageScrolls) boxes.push(inside(document.body));
  const tried = new Set();
  const step = (direction === "up" ? -1 : 1) * 0.8 * (Number(amount) || 1);
  for (const box of [...boxes.filter(Boolean), null]) {
    if (tried.has(box)) continue;
    tried.add(box);
    if (!box && !pageScrolls) break;
    const get = () => (box ? box.scrollTop : (page.scrollTop || window.scrollY));
    const full = box ? box.scrollHeight : page.scrollHeight;
    const view = box ? box.clientHeight : innerHeight;
    const before = get();
    const top = direction === "top" ? 0 : direction === "bottom" ? full : before + step * view;
    (box || window).scrollTo({top, behavior: "instant"});
    const now = get();
    if (Math.abs(now - before) > 1)
      return {scrolled: true, moved: true, inner: !!box, atEnd: now + view >= full - 2, atStart: now <= 1};
  }
  // Nothing moved: already at that end, or the app draws on a canvas (Sheets) and has no box.
  const any = boxes.some(Boolean) || pageScrolls;
  return {scrolled: any, moved: false, canScroll: any};
}

// THE search box of the page in front, for every web app. It is found by what it is
// (type=search, role=searchbox, inside role=search, named "search"/"q"), not by one site's
// markup. When the box is hidden behind a magnifier button (YouTube narrow, Drive, Slack),
// that button is pressed first and the box waited for. Never a password or payment field.
async function pageSearch(text, submit) {
  const words = (el) => [el.getAttribute("aria-label"), el.getAttribute("placeholder"), el.getAttribute("name"), el.id,
                         el.getAttribute("title"), el.getAttribute("data-placeholder"), el.getAttribute("aria-placeholder"),
                         el.getAttribute("data-tooltip")].filter(Boolean).join(" ").toLowerCase();
  const shown = (el) => {
    const r = el.getBoundingClientRect(); const s = getComputedStyle(el);
    return r.width > 20 && r.height > 8 && s.visibility !== "hidden" && s.display !== "none";
  };
  const score = (el) => {
    const type = (el.type || "").toLowerCase();
    if (["hidden", "submit", "button", "checkbox", "radio", "file", "password"].includes(type)) return 0;
    const w = words(el);
    if (/pass(word|code)|\bpin\b|cvv|card number/.test(w)) return 0;
    let n = 0;
    if (type === "search" || el.getAttribute("role") === "searchbox") n = 5;
    else if (el.closest("[role=search], form[action*='search' i], form[role=search]")) n = 4;
    else if (/\bsearch|\bfind\b/.test(w) || /^(q|query|search_query|k|s)$/.test(el.getAttribute("name") || "")) n = 3;
    if (!n) return 0;
    const r = el.getBoundingClientRect();
    return n + (r.top >= 0 && r.top < innerHeight * 0.45 ? 1 : 0) + (el === document.activeElement ? 1 : 0);
  };
  const best = () => Array.from(document.querySelectorAll(
    "input,textarea,[contenteditable=true],[contenteditable=''],[role=textbox],[role=searchbox],[role=combobox]"))
    .filter(shown).map((el) => [score(el), el]).filter((p) => p[0] > 0).sort((a, b) => b[0] - a[0]).map((p) => p[1])[0] || null;
  let box = best(), opened = false;
  if (!box) {
    const opener = Array.from(document.querySelectorAll("button,[role=button],a[aria-label],[data-tooltip]")).filter(shown)
      .find((b) => /^(open |show )?search\b/.test(words(b) || (b.innerText || "").trim().toLowerCase()));
    if (opener) {
      opener.click(); opened = true;
      const deadline = Date.now() + 1500;
      while (!box && Date.now() < deadline) { await new Promise((r) => setTimeout(r, 80)); box = best(); }
    }
  }
  if (!box) return {searched: false, reason: "no search box"};
  const r = box.getBoundingClientRect();
  const opts = {bubbles: true, cancelable: true, view: window, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2};
  for (const type of ["mousedown", "mouseup", "click"]) box.dispatchEvent(new MouseEvent(type, opts));
  // The OLD text is replaced, never added to: the box's own content is selected first (a
  // Range, so it does not depend on the window having the keyboard focus) and what the box
  // holds afterwards is read back, so Kyra knows when a page refused the text.
  const editable = box.isContentEditable || (box.getAttribute("role") === "textbox" && !("value" in box));
  const valueOf = () => String(editable ? box.innerText || "" : box.value || "").replace(/\s+/g, " ").trim();
  const put = () => {
    box.focus();
    if (editable) {
      const range = document.createRange(); range.selectNodeContents(box);
      const sel = getSelection(); sel.removeAllRanges(); sel.addRange(range);
      if (valueOf()) document.execCommand("delete", false);
      if (text) document.execCommand("insertText", false, text);
    } else {
      const proto = box.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      Object.getOwnPropertyDescriptor(proto, "value").set.call(box, text);
      box.dispatchEvent(new Event("input", {bubbles: true}));
      box.dispatchEvent(new Event("change", {bubbles: true}));
    }
  };
  put();
  if (valueOf() !== String(text).replace(/\s+/g, " ").trim()) { await new Promise((r) => setTimeout(r, 120)); put(); }
  const value = valueOf();
  if (submit) {
    const enter = {key: "Enter", code: "Enter", keyCode: 13, which: 13, bubbles: true, cancelable: true};
    for (const type of ["keydown", "keypress", "keyup"]) box.dispatchEvent(new KeyboardEvent(type, enter));
    if (box.form && box.form.requestSubmit) { try { box.form.requestSubmit(); } catch (e) {} }
  }
  return {searched: true, opened, value, exact: value === String(text).replace(/\s+/g, " ").trim(),
          field: words(box).slice(0, 60) || "search"};
}

// Part 5 (H0.4): WhatsApp Web, by what a screen reader announces first (roles, titles,
// aria-labels), with the older class names only as a fallback. Rows are in WhatsApp's own
// order — most recent first — which the matcher uses to break ties.
function pageChatList(max) {
  const side = document.querySelector("#pane-side, [aria-label='Chat list'], [aria-label*='Chat list' i]");
  if (!side) return {ready: false, chats: []};
  const rows = Array.from(side.querySelectorAll("[role=listitem], [role=row]"))
    .filter((r) => !r.parentElement.closest("[role=listitem], [role=row]"));   // outermost rows only
  const chats = [];
  for (const row of rows) {
    const titled = Array.from(row.querySelectorAll("span[title], div[title]")).filter((e) => e.getAttribute("title").trim());
    if (!titled.length) continue;
    const name = titled[0].getAttribute("title").trim();
    const preview = titled.length > 1 ? titled[titled.length - 1].getAttribute("title").trim() : "";
    const badge = row.querySelector("[aria-label*='unread message' i], [aria-label*='unread' i]");
    const unread = badge ? parseInt((badge.getAttribute("aria-label").match(/\d+/) || ["1"])[0], 10) : 0;
    const when = Array.from(row.querySelectorAll("div, span")).map((e) => (e.childElementCount ? "" : e.textContent.trim()))
      .find((t) => /^(\d{1,2}:\d{2}(\s?[AP]M)?|yesterday|today|monday|tuesday|wednesday|thursday|friday|saturday|sunday|\d{1,2}\/\d{1,2}\/\d{2,4})$/i.test(t)) || "";
    const pinned = !!row.querySelector("[data-icon*='pin' i], [aria-label*='pinned' i]");
    chats.push({name, preview: preview === name ? "" : preview.slice(0, 160), unread, when, pinned});
    if (chats.length >= max) break;
  }
  return {ready: true, chats};
}

function pageChatOpen(name) {
  const side = document.querySelector("#pane-side, [aria-label='Chat list'], [aria-label*='Chat list' i]");
  if (!side) return {opened: false, reason: "no chat list"};
  const target = Array.from(side.querySelectorAll("span[title], div[title]"))
    .find((e) => e.getAttribute("title").trim() === name);
  if (!target) return {opened: false, reason: "not in the list"};
  const row = target.closest("[role=listitem], [role=row]") || target;
  const r = row.getBoundingClientRect();
  const opts = {bubbles: true, cancelable: true, view: window, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2};
  for (const type of ["pointerdown", "mousedown", "pointerup", "mouseup"]) {
    target.dispatchEvent(new (type.startsWith("pointer") ? PointerEvent : MouseEvent)(type, opts));
  }
  target.click();
  return {opened: true, name};
}

function pageChatMessages(limit) {
  const main = document.querySelector("#main");
  if (!main) return {chat: "", messages: []};
  const head = main.querySelector("header span[title], header [dir=auto]");
  const chat = head ? (head.getAttribute("title") || head.textContent).trim() : "";
  const out = [];
  for (const el of main.querySelectorAll("[data-pre-plain-text]")) {
    const meta = el.getAttribute("data-pre-plain-text") || "";          // "[10:21, 11/10/2026] Ana: "
    const m = meta.match(/^\[([^,\]]+),\s*([^\]]+)\]\s*(.*?):\s*$/);
    const text = (el.querySelector(".selectable-text, [dir]") || el).innerText.replace(/\s+/g, " ").trim();
    if (!text) continue;
    out.push({time: m ? m[1].trim() : "", date: m ? m[2].trim() : "", from: m ? m[3].trim() : "",
              text: text.slice(0, 1000), out: !!el.closest(".message-out, [class*='message-out']")});
  }
  return {chat, messages: out.slice(-limit)};
}

// WhatsApp's own search, typed AND waited for. The old flow typed and read the list
// in the same instant, before WhatsApp had filtered it: a chat that was not on screen was
// "not found" on the first try and found on the second (the audit log, 2026-11-11). The list
// is read until it has changed and then held still, or WhatsApp says nothing matches.
// text = "" empties the search and waits for the normal list to come back.
async function pageChatSearch(text, max, settleMs) {
  const pane = () => document.querySelector("#pane-side, [aria-label='Chat list'], [aria-label*='Chat list' i], [aria-label*='Search results' i]");
  const read = () => {
    const side = pane(); const chats = [];
    if (!side) return chats;
    const rows = Array.from(side.querySelectorAll("[role=listitem], [role=row]"))
      .filter((r) => !r.parentElement.closest("[role=listitem], [role=row]"));
    for (const row of rows) {
      const titled = Array.from(row.querySelectorAll("span[title], div[title]")).filter((e) => e.getAttribute("title").trim());
      if (!titled.length) continue;
      const name = titled[0].getAttribute("title").trim();
      if (chats.some((c) => c.name === name)) continue;        // a chat AND a message hit in it: once
      const badge = row.querySelector("[aria-label*='unread message' i], [aria-label*='unread' i]");
      chats.push({name, preview: "", when: "", unread: badge ? parseInt((badge.getAttribute("aria-label").match(/\d+/) || ["1"])[0], 10) : 0,
                  pinned: !!row.querySelector("[data-icon*='pin' i], [aria-label*='pinned' i]")});
      if (chats.length >= max) break;
    }
    return chats;
  };
  const shown = (el) => { const r = el.getBoundingClientRect(); return r.width > 20 && r.height > 8; };
  const label = (el) => [el.getAttribute("aria-label"), el.getAttribute("placeholder"), el.getAttribute("title"),
                         el.getAttribute("data-placeholder"), el.getAttribute("aria-placeholder")].filter(Boolean).join(" ").toLowerCase();
  const fields = Array.from(document.querySelectorAll("input,[contenteditable=true],[contenteditable=''],[role=textbox],[role=searchbox]"))
    .filter(shown).filter((el) => !el.closest("#main, footer"));
  const box = fields.find((el) => /\bsearch/.test(label(el))) || fields.find((el) => el.closest("#side"));
  if (!pane()) return {ready: false, searched: false, chats: []};
  if (!box) return {ready: true, searched: false, chats: read(), reason: "no search box"};
  const editable = box.isContentEditable || !("value" in box);
  const valueOf = () => String(editable ? box.innerText || "" : box.value || "").replace(/\s+/g, " ").trim();
  const want = String(text).replace(/\s+/g, " ").trim();
  const none = () => /no (chats|results|contacts|messages)[^.\n]{0,60}found|no results/i
    .test(((document.querySelector("#side") || pane()).innerText || "").slice(0, 4000));
  // What the list SAYS: its names, or "nothing found". A stale "nothing found" from the search
  // before is the state to move away from, exactly like a stale list.
  const sig = (list) => (list.length ? list.map((c) => c.name).join("|") : none() ? "<none>" : "");
  const before = sig(read());
  const put = () => {
    box.focus();
    if (editable) {
      const range = document.createRange(); range.selectNodeContents(box);
      const sel = getSelection(); sel.removeAllRanges(); sel.addRange(range);
      if (valueOf()) document.execCommand("delete", false);
      if (want) document.execCommand("insertText", false, want);
    } else {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(box, want);
      box.dispatchEvent(new Event("input", {bubbles: true}));
    }
  };
  const same = valueOf() === want;
  if (!same) { put(); if (valueOf() !== want) { await new Promise((r) => setTimeout(r, 150)); put(); } }
  const typed = valueOf() === want;
  const start = Date.now(); const limit = Math.min(Math.max(settleMs || 4000, 500), 8000);
  let last = null, since = start, chats = read(), empty = false;
  while (typed && !same && Date.now() - start < limit) {
    await new Promise((r) => setTimeout(r, 110));
    chats = read();
    const now = sig(chats);
    const words = ((document.querySelector("#side") || pane()).innerText || "").slice(0, 4000);
    if (/looking for|searching/i.test(words)) { last = null; since = Date.now(); continue; }
    empty = now === "<none>";
    if (now !== last) { last = now; since = Date.now(); continue; }
    const still = Date.now() - since;
    if (now !== before && still >= 350) break;                    // filtered, and holding still
    if (now === before && Date.now() - start >= 1600 && still >= 350) break;   // the same list IS the answer
  }
  return {ready: true, searched: true, typed, empty, text: valueOf(), chats};
}

function pageChatComposer() {
  const box = document.querySelector("footer [contenteditable=true], #main [contenteditable=true][role=textbox]");
  const head = document.querySelector("#main header span[title], #main header [dir=auto]");
  return {found: !!box, text: box ? box.innerText.trim() : "",
          chat: head ? (head.getAttribute("title") || head.textContent).trim() : ""};
}

// what the page agent SEES. Every visible thing a person can act on, with a stable
// id (`data-kyra-id`, kept across snapshots so "click 7" still means the same element), its role,
// the name a screen reader announces, its value, and whether it is a secret field. Secret values
// are never returned; codes near "OTP / code / PIN" in the text are masked. Plus a little of the
// page's own text (headings first) so the model knows where it is.
function pageSnapshot(max, textMax) {
  const clean = (s) => String(s || "").replace(/\s+/g, " ").trim();
  const visible = (el) => { const r = el.getBoundingClientRect(); const st = getComputedStyle(el);
    return r.width > 1 && r.height > 1 && st.visibility !== "hidden" && st.display !== "none"; };
  const SEL = "a[href],button,input,textarea,select,summary,[contenteditable=true],[contenteditable=''],[role=button],[role=link]," +
    "[role=checkbox],[role=radio],[role=tab],[role=menuitem],[role=option],[role=switch],[role=textbox],[role=combobox]," +
    "[role=searchbox],[role=listitem][tabindex],[role=row][tabindex],[role=gridcell][tabindex]";
  const textOf = (id) => { const e = id && document.getElementById(id); return e ? e.innerText || e.textContent : ""; };
  const nameOf = (el) => {
    const lb = el.getAttribute("aria-labelledby");
    let n = el.getAttribute("aria-label") || (lb && lb.split(/\s+/).map(textOf).join(" ")) || "";
    if (!n && el.id) { const l = document.querySelector(`label[for="${CSS.escape(el.id)}"]`); if (l) n = l.innerText; }
    if (!n) { const wrap = el.closest("label"); if (wrap && wrap !== el) n = wrap.innerText; }
    n = n || el.getAttribute("title") || el.getAttribute("placeholder") || el.getAttribute("data-placeholder") ||
      el.getAttribute("alt") || (["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName) ? "" : el.innerText) || el.value || el.name || "";
    return clean(n).slice(0, 80);
  };
  const roleOf = (el) => el.getAttribute("role") || ({A: "link", BUTTON: "button", SELECT: "select", TEXTAREA: "textbox", SUMMARY: "button"}[el.tagName]
    || (el.tagName === "INPUT" ? ({checkbox: "checkbox", radio: "radio", submit: "button", button: "button", search: "searchbox"}[(el.type || "").toLowerCase()] || "textbox") : "")
    || (el.isContentEditable ? "textbox" : "element"));
  const SECRET = /pass ?(word|code|phrase)|\bcvv\b|\bcvc\b|card ?(number|no)|\botp\b|one.time|\bpin\b|security code|aadhaa?r/i;
  // Numbers stay unique even when Kyra's world is new but the page was numbered before, or the
  // page copied a numbered element: a click must never land on another element's number.
  let next = 1;
  for (const el of document.querySelectorAll("[data-kyra-id]")) next = Math.max(next, (Number(el.getAttribute("data-kyra-id")) || 0) + 1);
  const taken = new Set();
  const items = [];
  for (const el of document.querySelectorAll(SEL)) {
    if (!visible(el) || el.closest("[aria-hidden=true]")) continue;
    if (el.parentElement && el.parentElement.closest("a[href],button,[role=button],[role=link]") && !["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName)) continue;
    let id = el.getAttribute("data-kyra-id");
    if (!/^\d+$/.test(id || "") || taken.has(id)) { id = String(next++); el.setAttribute("data-kyra-id", id); }
    taken.add(id);
    const name = nameOf(el);
    const sensitive = (el.type || "").toLowerCase() === "password" || /^cc-|one-time-code|password/.test(el.getAttribute("autocomplete") || "") || SECRET.test(name);
    const value = ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName) ? (el.type === "checkbox" || el.type === "radio" ? "" : el.value)
      : el.isContentEditable ? el.innerText : "";
    const item = {id: Number(id), role: roleOf(el), name};
    if (value) item.value = sensitive ? "(hidden)" : clean(value).slice(0, 60);
    if (sensitive) item.sensitive = true;
    if (el.disabled || el.getAttribute("aria-disabled") === "true") item.disabled = true;
    const checked = el.checked !== undefined && (el.type === "checkbox" || el.type === "radio") ? el.checked : el.getAttribute("aria-checked");
    if (checked === true || checked === "true") item.checked = true;
    if (el.tagName === "SELECT") item.options = Array.from(el.options).map((o) => clean(o.text)).slice(0, 12);
    if (!name && !item.value && item.role !== "textbox") continue;
    items.push(item);
    if (items.length >= max) break;
  }
  const heads = Array.from(document.querySelectorAll("h1,h2,h3,[role=heading]")).filter(visible).map((h) => clean(h.innerText)).filter(Boolean).slice(0, 8);
  const main = document.querySelector("main,[role=main]") || document.body;
  let text = clean([heads.join(" | "), main.innerText].join("\n")).slice(0, textMax);
  text = text.replace(/((?:otp|code|pin|password)[^.\n]{0,24}?)\b\d{4,8}\b/gi, "$1••••");
  return {url: location.href, title: document.title, items, text};
}

// the page agent's hands — ONE action on the element with that id. Secret fields
// are refused here as well as in Kyra. ops: click | type {text, clear} | select {text} | check
// {state} | press {key} | scroll {direction}.
async function pageAct(op, args) {
  args = args || {};
  const el = args.id !== undefined && args.id !== null ? document.querySelector(`[data-kyra-id="${Number(args.id)}"]`) : null;
  const clean = (s) => String(s || "").replace(/\s+/g, " ").trim();
  if (op === "scroll") {
    const amount = Math.round(window.innerHeight * 0.8) * (args.direction === "up" ? -1 : 1);
    const before = window.scrollY; window.scrollBy(0, amount);
    if (window.scrollY === before) {
      const box = Array.from(document.querySelectorAll("*")).find((b) => b.scrollHeight > b.clientHeight + 40 &&
        /(auto|scroll)/.test(getComputedStyle(b).overflowY) && b.clientHeight > 150);
      if (box) { const t = box.scrollTop; box.scrollTop += amount; return {ok: box.scrollTop !== t}; }
    }
    return {ok: window.scrollY !== before};
  }
  if (op === "press") {
    const target = el || document.activeElement || document.body;
    const key = String(args.key || "Enter");
    const code = {Enter: 13, Escape: 27, Tab: 9, ArrowDown: 40, ArrowUp: 38}[key] || 0;
    for (const type of ["keydown", "keyup"]) target.dispatchEvent(new KeyboardEvent(type, {key, code: key, keyCode: code, which: code, bubbles: true, cancelable: true}));
    if (key === "Enter" && target.form && target.form.requestSubmit && target.tagName === "INPUT") { try { target.form.requestSubmit(); } catch (e) {} }
    return {ok: true, key};
  }
  if (!el) return {ok: false, reason: "no such element"};
  const name = clean(el.getAttribute("aria-label") || el.innerText || el.value || el.getAttribute("placeholder") || "").slice(0, 80);
  const secret = (el.type || "").toLowerCase() === "password" || /^cc-|one-time-code|password/.test(el.getAttribute("autocomplete") || "") ||
    /pass ?(word|code)|\bcvv\b|card ?number|\botp\b|\bpin\b/i.test(name + " " + (el.getAttribute("placeholder") || ""));
  el.scrollIntoView({block: "center"});
  if (op === "click") {
    const r = el.getBoundingClientRect();
    const opts = {bubbles: true, cancelable: true, view: window, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2};
    for (const type of ["pointerdown", "mousedown", "pointerup", "mouseup"]) el.dispatchEvent(new (type.startsWith("pointer") ? PointerEvent : MouseEvent)(type, opts));
    el.click();
    return {ok: true, name};
  }
  if (op === "type") {
    if (secret) return {ok: false, reason: "secret field", name};
    el.focus();
    if (el.isContentEditable || !("value" in el)) {
      if (args.clear !== false) { const range = document.createRange(); range.selectNodeContents(el); const sel = getSelection(); sel.removeAllRanges(); sel.addRange(range); }
      document.execCommand("insertText", false, String(args.text || ""));
    } else {
      const proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      Object.getOwnPropertyDescriptor(proto, "value").set.call(el, (args.clear === false ? el.value : "") + String(args.text || ""));
      el.dispatchEvent(new Event("input", {bubbles: true}));
      el.dispatchEvent(new Event("change", {bubbles: true}));
    }
    const now = el.isContentEditable || !("value" in el) ? el.innerText : el.value;
    return {ok: clean(now).includes(clean(args.text || "")), name};
  }
  if (op === "select") {
    if (el.tagName !== "SELECT") return {ok: false, reason: "not a drop-down", name};
    const want = clean(args.text).toLowerCase();
    const opt = Array.from(el.options).find((o) => clean(o.text).toLowerCase() === want) || Array.from(el.options).find((o) => clean(o.text).toLowerCase().includes(want));
    if (!opt) return {ok: false, reason: "no option", options: Array.from(el.options).map((o) => clean(o.text)).slice(0, 12), name};
    el.value = opt.value; el.dispatchEvent(new Event("change", {bubbles: true}));
    return {ok: true, name, option: clean(opt.text)};
  }
  if (op === "check") {
    const now = el.checked !== undefined ? el.checked : el.getAttribute("aria-checked") === "true";
    if (now !== (args.state !== false)) el.click();
    return {ok: true, name, checked: el.checked !== undefined ? el.checked : el.getAttribute("aria-checked") === "true"};
  }
  return {ok: false, reason: "unknown op"};
}

// WhatsApp's own menus, by what they announce. ops:
//   last                     the newest message in the open chat {from, text, out}
//   menu {scope, name, labels, choose, press}
//        scope "chat"    — the chat ROW's menu (Mute notifications, Pin chat, Archive chat, Mark as read…)
//        scope "message" — the newest incoming (or any, `any`) message's menu (Reply, Forward, Star…)
//        scope "header"  — the open chat's menu
//        then optionally a dialog: tick `choose` ("8 hours") and press one of `press` ("Mute")
//   react {emoji}            a reaction on the newest incoming message
//   forward {name}           after menu Forward: select messages bar -> Forward -> pick `name`
//   forwardSend              the forward dialog's Send
//   call {kind}              the header's Voice call / Video call button
async function pageWa(op, args) {
  args = args || {};
  const clean = (s) => String(s || "").replace(/\s+/g, " ").trim();
  const low = (s) => clean(s).toLowerCase();
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const visible = (el) => { if (!el) return false; const r = el.getBoundingClientRect(); return r.width > 1 && r.height > 1; };
  const nameOf = (el) => low([el.getAttribute("aria-label"), el.getAttribute("title"), el.getAttribute("data-icon"),
    (el.querySelector("[data-icon]") || {getAttribute: () => ""}).getAttribute("data-icon"), el.childElementCount ? "" : el.textContent].filter(Boolean).join(" "));
  const hover = (el) => { for (const t of ["pointerover", "pointerenter", "mouseover", "mouseenter", "mousemove"]) el.dispatchEvent(new MouseEvent(t, {bubbles: true})); };
  const press = (el) => {
    const r = el.getBoundingClientRect();
    const o = {bubbles: true, cancelable: true, view: window, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2};
    for (const t of ["pointerdown", "mousedown", "pointerup", "mouseup"]) el.dispatchEvent(new (t.startsWith("pointer") ? PointerEvent : MouseEvent)(t, o));
    el.click();
  };
  const until = async (fn, ms) => { const end = Date.now() + (ms || 1500); let v; while (!(v = fn()) && Date.now() < end) await sleep(80); return v; };
  const head = document.querySelector("#main header span[title], #main header [dir=auto]");
  const chat = head ? clean(head.getAttribute("title") || head.textContent) : "";
  const bubbles = () => Array.from(document.querySelectorAll("#main [data-pre-plain-text]")).map((el) => {
    const box = el.closest(".message-in, .message-out, [class*='message-in'], [class*='message-out'], [role=row]") || el;
    const meta = el.getAttribute("data-pre-plain-text") || "";
    const m = meta.match(/^\[([^,\]]+),\s*([^\]]+)\]\s*(.*?):\s*$/);
    return {el, box, out: !!el.closest(".message-out, [class*='message-out']"), from: m ? m[3].trim() : "",
            text: clean((el.querySelector(".selectable-text, [dir]") || el).innerText).slice(0, 300)};
  });
  const newest = (any) => { const list = bubbles().filter((b) => any || !b.out); return list[list.length - 1] || null; };
  const menuItems = () => Array.from(document.querySelectorAll("[role=application] li, [role=menu] [role=menuitem], [role=menu] li, li[role=button], div[role=button][data-kyra-menu]"))
    .filter(visible);
  const itemName = (el) => clean(el.getAttribute("aria-label") || el.innerText || el.textContent);

  if (op === "last") { const b = newest(!!args.any); return {chat, found: !!b, from: b ? b.from : "", text: b ? b.text : "", out: b ? b.out : false}; }
  if (op === "menu") {
    let trigger = null;
    if (args.scope === "chat") {
      const side = document.querySelector("#pane-side, [aria-label='Chat list'], [aria-label*='Chat list' i]");
      const title = side && Array.from(side.querySelectorAll("span[title], div[title]")).find((e) => clean(e.getAttribute("title")) === clean(args.name));
      if (!title) return {ok: false, reason: "chat not in the list"};
      const row = title.closest("[role=listitem], [role=row]") || title.parentElement;
      hover(row); await sleep(120);
      trigger = Array.from(row.querySelectorAll("[role=button], button, span[data-icon]")).filter(visible)
        .find((b) => /context menu|open chat|chevron|\bdown\b|more/.test(nameOf(b)));
    } else if (args.scope === "message") {
      const b = newest(!!args.any);
      if (!b) return {ok: false, reason: "no message"};
      hover(b.box); hover(b.el); await sleep(120);
      trigger = Array.from(b.box.querySelectorAll("[role=button], button, span[data-icon]")).filter(visible)
        .find((x) => /context menu|down-context|\bmenu\b|more/.test(nameOf(x)));
    } else {
      trigger = Array.from(document.querySelectorAll("#main header [role=button], #main header button")).filter(visible)
        .find((b) => /\bmenu\b|more options/.test(nameOf(b)));
    }
    if (!trigger) return {ok: false, reason: "no menu button"};
    press(trigger.closest("[role=button], button") || trigger);
    const want = (args.labels || []).map(low);
    const item = await until(() => menuItems().find((el) => want.some((w) => low(itemName(el)).startsWith(w))), 1500);
    if (!item) return {ok: false, reason: "no such item", items: menuItems().map(itemName).filter(Boolean).slice(0, 12)};
    const label = itemName(item);
    press(item);
    if (args.choose || (args.press && args.press.length)) {
      const dialog = await until(() => Array.from(document.querySelectorAll("[role=dialog], [data-animate-modal-popup]")).find(visible), 1500);
      if (!dialog) return {ok: true, item: label, dialog: false};
      if (args.choose) {
        const opt = Array.from(dialog.querySelectorAll("label, [role=radio], input[type=radio]"))
          .find((el) => low(el.innerText || el.getAttribute("aria-label") || (el.labels && el.labels[0] && el.labels[0].innerText)).includes(low(args.choose)));
        if (opt) press(opt);
      }
      const btn = Array.from(dialog.querySelectorAll("button, [role=button]")).filter(visible)
        .find((b) => (args.press || []).map(low).includes(low(b.innerText || b.getAttribute("aria-label"))));
      if (btn) press(btn);
      return {ok: !!btn || !(args.press || []).length, item: label, dialog: true};
    }
    return {ok: true, item: label};
  }
  if (op === "react") {
    const b = newest(false);
    if (!b) return {ok: false, reason: "no message"};
    hover(b.box); hover(b.el); await sleep(120);
    const open = Array.from(b.box.querySelectorAll("[role=button], button")).filter(visible).find((x) => /\breact/.test(nameOf(x)));
    if (open) press(open);
    const emoji = String(args.emoji || "👍");
    const pick = await until(() => Array.from(document.querySelectorAll("[role=dialog] [role=button], [role=dialog] button, [role=menu] [role=button], [aria-label*='reaction' i] [role=button], [role=button][aria-label]"))
      .filter(visible).find((x) => (x.getAttribute("aria-label") || x.textContent || "").includes(emoji)), 1500);
    if (!pick) return {ok: false, reason: "no reaction picker"};
    press(pick);
    return {ok: true, emoji, to: b.text};
  }
  if (op === "forward") {
    const bar = await until(() => Array.from(document.querySelectorAll("#main [role=button], #main button, footer [role=button], [role=button]")).filter(visible)
      .find((x) => /^forward\b|forward message/.test(nameOf(x)) && !x.closest("[role=application]")), 1500);
    if (bar) press(bar);
    const dialog = await until(() => Array.from(document.querySelectorAll("[role=dialog], [data-animate-modal-popup]")).find(visible), 2000);
    if (!dialog) return {ok: false, reason: "no forward dialog"};
    const box = dialog.querySelector("input, [contenteditable=true], [role=textbox]");
    if (box) {
      box.focus();
      if (box.isContentEditable || !("value" in box)) document.execCommand("insertText", false, String(args.name || ""));
      else { Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(box, String(args.name || "")); box.dispatchEvent(new Event("input", {bubbles: true})); }
    }
    const row = await until(() => Array.from(dialog.querySelectorAll("span[title], div[title]")).filter(visible)
      .find((e) => clean(e.getAttribute("title")) === clean(args.name)), 2500);
    if (!row) return {ok: false, reason: "no such chat", shown: Array.from(dialog.querySelectorAll("span[title]")).map((e) => e.getAttribute("title")).slice(0, 6)};
    press(row.closest("[role=listitem], [role=row], [role=checkbox], label") || row);
    return {ok: true, picked: clean(args.name)};
  }
  if (op === "forwardSend") {
    const dialog = Array.from(document.querySelectorAll("[role=dialog], [data-animate-modal-popup]")).find(visible) || document;
    const send = Array.from(dialog.querySelectorAll("[role=button], button")).filter(visible).find((x) => /^send\b/.test(nameOf(x)));
    if (!send) return {ok: false, reason: "no send button"};
    press(send);
    return {ok: true};
  }
  if (op === "call") {
    const want = args.kind === "video" ? /video call/ : /voice call|audio call/;
    const btn = Array.from(document.querySelectorAll("#main header [role=button], #main header button")).filter(visible).find((b) => want.test(nameOf(b)));
    if (!btn) return {ok: false, reason: "no call button", chat};
    press(btn);
    return {ok: true, chat};
  }
  return {error: "unknown op"};
}

// Google Meet in-call, by Meet's own accessible names. ops:
//   people          who is in the call (the People panel, else the video tiles' names)
//   react {emoji}   "Send a reaction" -> the emoji
//   chat {text}     the in-call chat: open it, type, press Send (Kyra asks first)
//   pin {name}      "More options for <name>" -> Pin
async function pageMeet(op, args) {
  args = args || {};
  const clean = (s) => String(s || "").replace(/\s+/g, " ").trim();
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const visible = (el) => { if (!el) return false; const r = el.getBoundingClientRect(); return r.width > 1 && r.height > 1; };
  const label = (el) => clean(el.getAttribute("aria-label") || el.getAttribute("data-tooltip") || el.innerText || "");
  const buttons = () => Array.from(document.querySelectorAll("button, [role=button], [role=menuitem]")).filter(visible);
  const find = (re) => buttons().find((b) => re.test(label(b)));
  const until = async (fn, ms) => { const end = Date.now() + (ms || 1500); let v; while (!(v = fn()) && Date.now() < end) await sleep(80); return v; };
  if (op === "people") {
    let list = Array.from(document.querySelectorAll("[role=list][aria-label*='participant' i] [role=listitem], [aria-label='Participants'] [role=listitem]"));
    if (!list.length) {
      const open = find(/^(show everyone|people)\b/i);
      if (open) { open.click(); list = await until(() => { const l = Array.from(document.querySelectorAll("[role=list][aria-label*='participant' i] [role=listitem], [aria-label='Participants'] [role=listitem]")); return l.length ? l : null; }, 2000) || []; }
    }
    let names = list.map((li) => clean(li.getAttribute("aria-label") || (li.innerText || "").split("\n")[0]));
    if (!names.length) names = Array.from(document.querySelectorAll("[data-self-name], [data-participant-id] [data-tooltip], [data-participant-id] span"))
      .map((e) => clean(e.getAttribute("data-self-name") || e.textContent)).filter((t) => t && t.length < 60);
    return {ok: names.length > 0, people: Array.from(new Set(names.filter(Boolean))).slice(0, 40)};
  }
  if (op === "react") {
    const open = find(/^send a reaction|^reactions?\b/i);
    if (open && !find(new RegExp(String(args.emoji || "👍")))) { open.click(); await sleep(150); }
    const emoji = await until(() => buttons().find((b) => label(b).includes(String(args.emoji || "👍")) || (args.word && new RegExp("\\b" + args.word + "\\b", "i").test(label(b)))), 1500);
    if (!emoji) return {ok: false, reason: "no reactions here"};
    emoji.click();
    return {ok: true, emoji: label(emoji)};
  }
  if (op === "chat") {
    let box = document.querySelector("textarea[aria-label*='message' i], [contenteditable=true][aria-label*='message' i]");
    if (!box || !visible(box)) { const open = find(/^chat with everyone|^open chat|^chat\b/i); if (open) open.click(); box = await until(() => { const b = document.querySelector("textarea[aria-label*='message' i], [contenteditable=true][aria-label*='message' i]"); return b && visible(b) ? b : null; }, 2000); }
    if (!box) return {ok: false, reason: "no chat box"};
    box.focus();
    if (box.tagName === "TEXTAREA") { Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(box, String(args.text || "")); box.dispatchEvent(new Event("input", {bubbles: true})); }
    else document.execCommand("insertText", false, String(args.text || ""));
    const send = await until(() => buttons().find((b) => /^send( a)? message$|^send$/i.test(label(b)) && !b.disabled && b.getAttribute("aria-disabled") !== "true"), 1500);
    if (!send) return {ok: false, reason: "no send button"};
    send.click();
    return {ok: true};
  }
  if (op === "captions") {
    // 1.16.0 (M4.3): the live captions on screen, as "speaker: text" lines (Meet's captions region).
    const region = document.querySelector("[role=region][aria-label*='aption' i], [aria-label='Captions'], .a4cQT, [jsname=dsyhDe]");
    if (!region || !visible(region)) return {ok: false, on: false, lines: []};
    const lines = [];
    const blocks = Array.from(region.querySelectorAll("[data-participant-id], .nMcdL, .TBMuR, :scope > div > div"));
    for (const b of (blocks.length ? blocks : [region])) {
      const who = b.querySelector("img[alt], .zs7s8d, .KcIKyf, [data-sender-name]");
      const name = who ? clean(who.getAttribute("alt") || who.getAttribute("data-sender-name") || who.textContent) : "";
      const text = clean((b.innerText || "").replace(name, ""));
      if (text) lines.push(name ? `${name}: ${text}` : text);
    }
    return {ok: true, on: true, lines: Array.from(new Set(lines)).slice(-30)};
  }
  if (op === "pin") {
    const more = find(new RegExp("^more options for " + String(args.name || "").replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "i"));
    if (!more) return {ok: false, reason: "no such person", people: buttons().map(label).filter((l) => /^more options for /i.test(l)).map((l) => l.slice(17)).slice(0, 10)};
    more.click();
    const pin = await until(() => buttons().find((b) => /^pin\b/i.test(label(b))), 1500);
    if (!pin) return {ok: false, reason: "no pin item"};
    pin.click();
    return {ok: true, name: args.name};
  }
  return {error: "unknown op"};
}

function pageControls(limit) {
  const _kyraCandidates = () => {
    const sel = "button,a,[role=button],[role=link],[role=menuitem],[role=menuitemradio],[role=tab]," +
      "[role=option],[role=checkbox],[role=switch],[role=radio],input[type=button],input[type=submit]," +
      "input[type=checkbox],input[type=radio],summary,label,[aria-label],[data-tooltip],[jsname][tabindex]";
    const out = [];
    const walk = (root) => {
      root.querySelectorAll(sel).forEach((el) => out.push(el));
      root.querySelectorAll("*").forEach((el) => { if (el.shadowRoot) walk(el.shadowRoot); });
    };
    walk(document);
    return out;
    };
  const seen = new Set(); const out = [];
  for (const el of _kyraCandidates()) {
    const r = el.getBoundingClientRect();
    if (r.width < 2 || r.height < 2) continue;
    const name = (el.getAttribute("aria-label") || el.getAttribute("data-tooltip") || el.innerText || "").trim().replace(/\s+/g, " ");
    if (!name || name.length > 60 || seen.has(name)) continue;
    seen.add(name); out.push({name, pressed: el.getAttribute("aria-pressed")});
    if (out.length >= limit) break;
  }
  return out;
}
