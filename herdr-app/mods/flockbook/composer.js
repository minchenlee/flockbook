// Under the chat: the status tag row (model, effort, context, cost, folder, branch, agent) and the
// box to reply in. Enter sends through the sidecar's `send`; "+" or a drop attaches files.
import { div, svg } from "gpui-kit";
import { v_flex, h_flex, Textarea, TextareaState } from "gpui-base";
import { theme, panes, home, appHome, exec, window } from "herdr";
import { agentName, icon, SPIN_MS } from "./state.js";
import * as sidecar from "./sidecar.js";
import { fill, on as onColor } from "./ui.js";
import { setting } from "./config.js";
import { takeFill } from "./prstatus.js";
import { Drafts } from "./drafts.js";
import { Outbox, isCommand } from "./outbox.js";

export const STATUS_MS = 5000;

// The pane of a terminal address: its folder and branch.
export function paneOf(address) {
  return panes().find((p) => p.terminal === address) ?? null;
}

// A folder's last part ("app"), or "~" for home: the full path is too long for a tag.
export function shortPath(path) {
  if (!path) return "";
  if (path === home()) return "~";
  return path.replace(/\/+$/, "").split("/").pop() || "/";
}

// The tags to show, in order: the sidecar's (model, effort, context, cost), then folder, branch, agent.
// The sidecar's model, effort, context and cost (its other tags repeat what is added here),
// then the folder, the branch and the agent. A text shown twice is shown once.
const FROM_SIDECAR = ["model", "effort", "context", "cost"];
export function tagsFor(agent, status) {
  const out = (status?.tags ?? []).filter((t) => FROM_SIDECAR.includes(t.kind))
    .map((t) => ({ kind: t.kind, text: t.text, warn: Boolean(t.warn) }));
  const pane = agent ? paneOf(agent.address) : null;
  if (pane?.cwd) out.push({ kind: "cwd", text: shortPath(pane.cwd), warn: false });
  if (pane?.branch) out.push({ kind: "branch", text: pane.branch, warn: false });
  if (agent) out.push({ kind: "agent", text: agentName(agent), warn: false });
  const seen = new Set();
  return out.filter((t) => t.text && !seen.has(t.text) && seen.add(t.text));
}

// The "+" button opens the macOS file dialog through osascript (a mod has no file picker of its own), so it
// shows on macOS only. Elsewhere, drop files on the chat or paste an image.
export const canPick = () => (window()?.platform ?? "macos") === "macos";

// The macOS file dialog, through osascript. exec stops after 30 s.
export async function chooseFiles() {
  // osascript runs in the background: without "activate" the dialog can open behind the Herdr window (#61).
  const script = ["activate", 'set l to choose file with prompt "Attach files" with multiple selections allowed',
    'set o to ""', "repeat with f in l", "set o to o & POSIX path of f & linefeed", "end repeat", "return o"];
  try {
    const r = await exec("osascript", script.flatMap((s) => ["-e", s]));
    if (r.code !== 0) return { files: [], error: /-128/.test(r.stderr) ? null : "The file dialog did not open. Drop the files on the chat instead." };
    return { files: r.stdout.split("\n").map((s) => s.trim()).filter(Boolean), error: null };
  } catch {
    return { files: [], error: "The file dialog closes after 30 seconds. Drop the files on the chat instead." };
  }
}

const base = (p) => p.split("/").pop();

// A path as the agent reads it: in single quotes when it has a space or a shell character.
export function quoted(path) {
  return /^[A-Za-z0-9_\/.,:@%+=~-]+$/.test(path) ? path : "'" + path.replace(/'/g, "'\\''") + "'";
}

// The text to send: the typed text, then each attached file's path. The sidecar's `send --file`
// expects the text to name every file (docs/protocol.md).
export function withFiles(text, files) {
  if (!files.length) return text;
  const paths = files.map(quoted).join(" ");
  return text ? `${text} ${paths}` : paths;
}

// ⌘V in the box (Ctrl+V on Linux). The box's own paste runs before any key handler and types the clipboard's
// text, so a file copied in Finder came in as its name. The mod binds the chord under its own key context
// instead (the keymap is the app's; the context keeps it to this box) and asks the sidecar first.
export const PASTE_ACTION = "flockbook_paste";
export const PASTE_CONTEXT = "FlockbookComposer";
let pasteBound = false;
function bindPaste(cx) {
  if (pasteBound || typeof cx?.bind_keys !== "function") return;
  try {
    cx.bind_keys([{ keystroke: "secondary-v", action: PASTE_ACTION, context: `${PASTE_CONTEXT} > Input` }]);
    pasteBound = true;
  } catch { /* the box's own paste stays, and paste_other still attaches an image */ }
}

// "/" commands (docs/protocol.md, commands; the helper lists them for Claude Code, Codex, pi and agy, and none for
// other agents): while the text is "/" and a name with no space, a
// list of the agent's commands shows above the box; after "/model " (a built-in with values) its values. All the
// matches are in the list; SLASH_ROWS show at a time, and the window follows the pick (↑ ↓ stop at the ends, no
// wrap) or the wheel. Tab or Enter completes, Esc closes.
// The box takes ↑ ↓ and Tab itself (as ⌘V), so they are bound under a key context the box's wrapper has only while
// the list shows: without the list they move the cursor as before. Only full names go out: Claude Code's own "/"
// menu takes the Enter of a part of a name and runs its first match.
export const SLASH_CONTEXT = "FlockbookSlash";
export const SLASH = { up: "flockbook_slash_up", down: "flockbook_slash_down", complete: "flockbook_slash_complete", close: "flockbook_slash_close" };
export const SLASH_ROWS = 8;
const CMDS_MS = 30000;   // the list is asked again after this long
let slashBound = false;
function bindSlash(cx) {
  if (slashBound || typeof cx?.bind_keys !== "function") return;
  try {
    cx.bind_keys([["up", SLASH.up], ["down", SLASH.down], ["tab", SLASH.complete], ["escape", SLASH.close]]
      .map(([keystroke, action]) => ({ keystroke, action, context: `${SLASH_CONTEXT} > Input` })));
    slashBound = true;
  } catch { /* no keys for the list: a click on a row and Enter still complete */ }
}

// ↑ in an empty box brings back what you sent before in this conversation, as a shell does; ↑ again goes further back,
// ↓ comes forward, and past the newest the box is empty again. Only while the box is empty or holds a recalled text
// as it was: in a text of your own the arrows move the cursor.
export const RECALL_CONTEXT = "FlockbookRecall";
export const RECALL = { up: "flockbook_recall_up", down: "flockbook_recall_down" };
let recallBound = false;
function bindRecall(cx) {
  if (recallBound || typeof cx?.bind_keys !== "function") return;
  try {
    cx.bind_keys([["up", RECALL.up], ["down", RECALL.down]].map(([keystroke, action]) => ({ keystroke, action, context: `${RECALL_CONTEXT} > Input` })));
    recallBound = true;
  } catch { /* no keys: the arrows move the cursor as before */ }
}
const CUT = 20000;   // the helper cuts a row's text there: such a text is not whole
// Your messages in `rows`, newest first, each once.
export function sentTexts(rows) {
  const out = [];
  for (const r of (rows ?? []).slice().reverse()) {
    const text = r.k === "user" && r.from == null ? String(r.text ?? "") : "";
    if (text.trim() && text.length < CUT && !out.includes(text)) out.push(text);
  }
  return out;
}

// The agents one Escape stops (the helper's interrupt.rs).
export const STOPS = ["claude", "codex", "pi", "omp"];
const STOPPING_MS = 6000;
const PASTE_KEEP_MS = 24 * 3600000;   // the helper removes pasted pictures after a day

// The name being typed after a leading "/", or null: the text has a space (or is not a "/" name).
export function slashQuery(text) {
  const m = /^\/([^\s]*)$/.exec(String(text ?? ""));
  return m ? m[1] : null;
}

// The commands whose name starts with `query` (any case), in the list's order. All of them: the list scrolls.
export function matchCommands(list, query) {
  const q = String(query ?? "").toLowerCase();
  return (list ?? []).filter((c) => String(c.name).toLowerCase().startsWith(q));
}

// A command's values as list items: { name: value, description: label }. A value is a string, or
// { value, label } (the helper's /model lists).
export function argItems(args) {
  return (Array.isArray(args) ? args : []).map((x) => (x && typeof x === "object"
    ? { name: String(x.value ?? ""), description: x.label ? String(x.label) : "" }
    : { name: String(x) })).filter((x) => x.name);
}

// The values that have `query` in their value or label (any case), in the list's order: a model can be found by a
// part of its name ("sonnet", "flash").
export function matchArgs(items, query) {
  const q = String(query ?? "").toLowerCase();
  return items.filter((x) => x.name.toLowerCase().includes(q) || (x.description ?? "").toLowerCase().includes(q));
}

// "/<name> <part>" (one space, no other): the command and the part of a value typed after it; else null.
export function argQuery(text) {
  const m = /^\/([^\s]+) ([^\s]*)$/.exec(String(text ?? ""));
  return m ? { name: m[1], query: m[2] } : null;
}

// A screen command sent bare ("/model", spaces trimmed) opens a screen in the terminal the chat cannot show: why it is
// not sent, or null. `list`: the agent's commands (a listed screen takes a value); `screens`: the names the helper
// left out (they take none). The helper's `send` checks the same and builds the same text (commands.rs).
export function screenNote(list, screens, text) {
  const m = /^\/(\S+)$/.exec(String(text ?? "").trim());
  if (!m) return null;
  const name = m[1];
  if ((screens ?? []).includes(name)) return `/${name} opens a screen in the terminal. Use it there.`;
  const c = (list ?? []).find((x) => x.name === name && x.screen);
  if (!c) return null;
  const example = argItems(c.args)[0]?.name || c.hint || "";
  return `/${name} opens a menu in the terminal. Add a value, like /${name} ${example}.`;
}

// The first shown row so that `pick` is shown, from the window's last top. Keeps the window still while it can.
export function windowTop(top, pick, n, rows = SLASH_ROWS) {
  let t = Math.max(0, Math.min(top, Math.max(0, n - rows)));
  if (pick < t) t = pick;
  else if (pick >= t + rows) t = pick - rows + 1;
  return t;
}
const ROW_PX = 30;   // a list row; the wheel moves the window a row per ROW_PX


// What `paste-image` found to attach: copied files, else the saved image. Empty: paste the text.
export function pastedFiles(lines) {
  const files = lines.find((l) => l.type === "files")?.paths;
  if (Array.isArray(files) && files.some(Boolean)) return files.filter((p) => typeof p === "string" && p);
  const image = lines.find((l) => l.type === "image")?.path;
  return image ? [image] : [];
}

// Enter in the box puts a new line at the cursor (over a selection) before it reports the submit, so in the
// middle of the text that line went out. `before` is the text just before the key: when `now` is `before` with
// one span turned into "\n", the text to send is `before`. Anything else is sent as it is.
export function withoutEnter(now, before) {
  if (typeof before !== "string" || now === before) return now;
  let i = 0;
  while (i < now.length && i < before.length && now[i] === before[i]) i++;
  let j = 0;
  while (j < now.length - i && j < before.length - i && now[now.length - 1 - j] === before[before.length - 1 - j]) j++;
  return now.slice(i, now.length - j) === "\n" ? before : now;
}

export class Composer {
  // One input box, made here: herdr-app does not let a view make input state while it draws.
  // Each agent's unsent text and files are kept in `drafts` and swapped in when the agent changes.
  constructor(_cx) {
    this.input = TextareaState.new({ placeholder: "Reply to the agent", rows: 1 });
    this.input.set_auto_grow?.(1, 8);
    bindPaste(_cx);
    bindSlash(_cx);
    bindRecall(_cx);
    // A paste that found no text, when the binding above is missing: the clipboard's image, if any.
    this.input.on("paste_other", (_e, cx) => cx.spawn((cx) => this.paste(cx, undefined)));
    // Enter sends. On Shift+Enter the box puts the new line in itself (at the cursor, over a selection);
    // the submit with shift only reports it, so do nothing here. Adding "\n" here gives two new lines.
    this.input.on("submit", (e, cx) => {
      if (e?.shift) return;
      cx.spawn((cx) => this.submit(cx));
    });
    this.empty = true;
    // The last two texts the box reported, so a submit knows the text before Enter's new line (the box
    // reports that line's change before or after the submit).
    this.typed = ["", ""];
    this.input.on("change", (_e, cx) => {
      const v = this.input.value();
      if (v !== this.typed[1]) this.typed = [this.typed[1], v];
      const e = !v.trim(); if (e !== this.empty) { this.empty = e; cx.notify(); }
      if (this.slashClosed !== null && v !== this.slashClosed) this.slashClosed = null;
      this.pick = 0; this.top = 0; this.wheel = 0;
      if (slashQuery(v) !== null || argQuery(v) !== null) cx.spawn((cx) => this.loadCommands(cx));
      cx.notify();
    });
    this.cmds = new Map();      // address → { at, list } of a Claude Code agent's "/" commands
    this.cmdsBusy = false;
    this.agent = null;          // the agent the box is for (its kind decides the list)
    this.pick = 0;              // the chosen match of the list
    this.top = 0;               // the first shown match
    this.wheel = 0;             // wheel pixels not yet a whole row
    this.slashClosed = null;    // the text Esc closed the list at
    this.drafts = new Map();   // address → { text, files } of agents not shown
    this.address = null;
    // address → { agent, path } the chat showed last (set by the chat); send is bound to it.
    this.seen = null;
    // (address, cx): the send found a new conversation of the same agent; the chat reads its feed again (set by the chat).
    this.onNewConversation = null;
    this.rows = () => [];        // (address) → the chat's rows (set by the chat)
    this.outbox = new Outbox();  // sent, and not in the log yet
    this.kept = new Drafts();    // the drafts file
    this.keptPath = new Map();   // address → the conversation its draft is kept under
    this.recalled = null;        // { list, i, text } while the box holds a recalled message
    this.canStop = false;        // the helper has `interrupt`
    this.stopping = null;        // { address, at } after a press on Stop
    this.onSend = null;          // (address, cx): a message goes out (the chat leaves a jump window)
    this.files = [];
    this.sending = false;
    this.note = null;          // { text, bad } under the box, after a send
    this.status = new Map();   // address → status line
    this.statusAt = 0;
    this.statusBusy = false;
  }

  // Sets the box's text from here (no change report counts on it).
  setText(v) { this.input.set_value(v); this.typed = [v, v]; }

  // Shows `agent`'s draft in the box. Safe while drawing: it only sets values.
  box(agent) {
    this.agent = agent ?? null;
    const a = agent?.address ?? null;
    if (a !== this.address) {
      this.keepDraft();
      if (this.address) this.drafts.set(this.address, { text: this.input.value(), files: this.files });
      const d = (a && this.drafts.get(a)) || { text: "", files: [] };
      this.drafts.delete(a);
      this.setText(d.text); this.files = d.files; this.empty = !d.text.trim();
      this.address = a; this.note = null; this.statusAt = 0;
    }
    // A text another view handed over ("Hand to agent" on a pull request): after what is typed; not sent.
    const fill = takeFill(a);
    if (fill) { const cur = this.input.value(); this.setText(cur.trim() ? `${cur.replace(/\s+$/, "")}\n\n${fill}` : fill); this.empty = false; }
    return a ? this : null;
  }

  // Keeps the shown agent's text under its conversation. The first time that conversation is known, a text kept from
  // before a restart comes back, if the box is empty.
  keepDraft() {
    const a = this.address, path = a ? this.seen?.(a)?.path ?? null : null;
    if (!path || !this.kept.loaded || this.sending) return false;
    const was = this.keptPath.get(a);
    let back = false;
    if (was !== path) {
      if (was) this.kept.set(was, "", []);   // a new conversation here (`/clear`): the text goes with the box
      this.keptPath.set(a, path);
      const d = this.kept.get(path);
      if (d && !this.input.value().trim() && !this.files.length) {
        const pasted = `${appHome()}/flockbook/paste/`, old = Date.now() - d.at > PASTE_KEEP_MS;
        this.setText(d.text); this.files = d.files.filter((f) => !(old && f.startsWith(pasted)));
        this.empty = !d.text.trim(); this.slashClosed = d.text; back = true;
      }
    }
    this.kept.set(path, this.input.value(), this.files);
    return back;
  }

  // On the chat's tick: the drafts file, and the messages on their way.
  async tick(cx) {
    await this.kept.load();
    if (this.keepDraft()) cx.notify();
    const a = this.address, working = this.agent?.status === "working";
    if (this.stopping && (this.stopping.address !== a || !working || Date.now() - this.stopping.at > STOPPING_MS)) { this.stopping = null; cx.notify(); }
    if (a && this.outbox.of(a).length) {
      if (this.outbox.settle(a, this.rows(a), { working, kind: this.seen?.(a)?.agent })) cx.notify();
      await this.outbox.poll(cx, a, working);
    }
    await this.kept.save();
  }

  // Whether ↑ and ↓ recall now.
  recalling() {
    const v = this.input.value();
    return v === "" ? !this.files.length : this.recalled?.text === v;
  }
  recallKey(by, cx) {
    if (!this.recalling()) return;
    if (this.input.value() === "" || !this.recalled) {
      if (by < 0) return;
      const list = sentTexts(this.rows(this.address));
      this.recalled = { list, i: -1, text: "" };
    }
    const r = this.recalled, i = Math.max(-1, Math.min(r.list.length - 1, r.i + by));
    if (i === r.i) return;
    r.i = i; r.text = i < 0 ? "" : r.list[i];
    this.setText(r.text); this.empty = !r.text.trim(); this.slashClosed = r.text;
    if (i < 0) this.recalled = null;
    cx.notify();
  }

  stoppable() { return this.canStop && this.agent?.status === "working" && STOPS.includes(this.seen?.(this.address)?.agent); }

  // Stops the turn the agent works on. The helper checks once more that it is this agent and that it works.
  // `only`: the agent it is meant for (⌘.), when the box may show another by now.
  async stop(cx, only = this.address) {
    const a = this.address;
    if (!a || a !== only || !this.stoppable() || this.stopping) return;
    this.stopping = { address: a, at: Date.now() }; this.note = null; cx.notify();
    const r = await sidecar.interrupt(a, this.seen?.(a) ?? null);
    const done = r.lines.find((l) => l.type === "done");
    if (this.address !== a) return;
    if (r.error || (done?.result !== "sent" && done?.result !== "unconfirmed")) {
      this.stopping = null;
      if (done?.result !== "not-working") this.note = { text: r.error?.message ?? done?.message ?? "The agent was not stopped.", bad: true };
    }
    cx.notify();
  }

  // Asks the helper for the shown agent's commands (at most every CMDS_MS), if it has `commands`. An agent it lists
  // none for gets an empty list: no list shows.
  async loadCommands(cx) {
    const a = this.address;
    if (!a || !this.agent || this.cmdsBusy) return;
    const had = this.cmds.get(a);
    if (had && Date.now() - had.at < CMDS_MS) return;
    this.cmdsBusy = true;
    try {
      if (!(await sidecar.hasCommand("commands"))) return;
      const r = await sidecar.commands(a);
      const line = r.error ? null : r.lines.find((l) => l.type === "commands");
      const list = r.error ? had?.list ?? [] : (line?.commands ?? []);
      const screens = r.error ? had?.screens ?? [] : (line?.screens ?? []);
      this.cmds.set(a, { at: Date.now(), list, screens });
      cx.notify();
    } finally { this.cmdsBusy = false; }
  }

  // The list to show now: { kind, query, items, pick, top, cmd } or null. `kind` "cmd": commands for "/<part>";
  // "arg": the values of `cmd` for "/<cmd> <part>" (items are { name: value, description: label }).
  slash() {
    const v = this.input.value();
    return v === this.slashClosed ? null : this.slashFor(v);
  }

  slashFor(v) {
    if (!this.agent || !this.address) return null;
    const list = this.cmds.get(this.address)?.list ?? [];
    let kind = "cmd", query = slashQuery(v), items, cmd = null;
    if (query !== null) items = matchCommands(list, query);
    else {
      const a = argQuery(v);
      cmd = a && list.find((c) => c.name === a.name && Array.isArray(c.args) && c.args.length);
      if (!cmd) return null;
      kind = "arg"; query = a.query;
      items = matchArgs(argItems(cmd.args), query);
    }
    if (!items.length) return null;
    const pick = Math.min(this.pick, items.length - 1);
    return { kind, query, items, pick, top: windowTop(this.top, pick, items.length), cmd };
  }

  // A command: "/<name> " (whole, and the space closes the list or opens its values). A value: "/<cmd> <value>".
  complete(s, item, cx) {
    this.setText(s.kind === "arg" ? `/${s.cmd.name} ${item.name}` : `/${item.name} `);
    this.empty = false; this.pick = 0; this.top = 0; this.wheel = 0; this.slashClosed = null;
    cx?.notify?.();
  }

  slashKey(what, cx) {
    const s = this.slash();
    if (!s) return;
    if (what === "up") this.pick = Math.max(0, s.pick - 1);
    else if (what === "down") this.pick = Math.min(s.items.length - 1, s.pick + 1);
    else if (what === "complete") return this.complete(s, s.items[s.pick], cx);
    else if (what === "close") this.slashClosed = this.input.value();
    this.top = windowTop(s.top, this.pick, s.items.length);
    cx.notify();
  }

  // Wheel or trackpad over the list: the window moves a row per ROW_PX (small steps add up), and the pick stays on
  // a shown row.
  slashWheel(e, cx) {
    const s = this.slash();
    if (!s || s.items.length <= SLASH_ROWS) return;
    this.wheel -= Number(e?.delta?.y) || 0;   // y > 0: up
    const rows = Math.trunc(this.wheel / ROW_PX);
    if (!rows) return;
    this.wheel -= rows * ROW_PX;
    this.top = Math.max(0, Math.min(s.items.length - SLASH_ROWS, s.top + rows));
    this.pick = Math.max(this.top, Math.min(this.top + SLASH_ROWS - 1, s.pick));
    cx.notify();
  }

  async pollStatus(cx) {
    const a = this.address;
    if (!a || this.statusBusy || Date.now() - this.statusAt < STATUS_MS) return;
    this.statusBusy = true; this.statusAt = Date.now();
    try {
      const r = await sidecar.status(a);
      const line = r.error ? null : r.lines.find((l) => l.type === "status") ?? null;
      const before = JSON.stringify(this.status.get(a) ?? null);
      this.status.set(a, line);
      if (JSON.stringify(line) !== before) cx.notify();
      const can = await sidecar.hasCommand("interrupt");
      if (can !== this.canStop) { this.canStop = can; cx.notify(); }
    } finally { this.statusBusy = false; }
  }

  addFiles(paths, cx) {
    const add = [...new Set(paths || [])].filter((p) => p && !this.files.includes(p));
    if (!add.length) return;
    this.files = this.files.concat(add); this.note = null; cx.notify();
  }

  // ⌘V: copied files (Finder) are attached like picked files; plain text is typed at the cursor, also with a
  // picture beside it (spreadsheet cells); an image alone (a screenshot, a browser's Copy Image) is attached.
  // The sidecar decides (paste-image). `text` is the clipboard's text when the key was pressed. A broken
  // sidecar still lets text paste.
  async paste(cx, text) {
    const a = this.address;
    const r = await sidecar.pasteImage();
    if (this.address !== a) return;
    const files = r.error ? [] : pastedFiles(r.lines);
    if (files.length) return this.addFiles(files, cx);
    if (text) { this.input.replace(text); const v = this.input.value(); this.typed = [v, v]; this.empty = !v.trim(); }
    else if (r.error) this.note = { text: r.error.message, bad: true };
    cx.notify();
  }

  // Not `pick`: that name is the slash list's chosen row (a number), which hid this method (#60, #61).
  async pickFiles(cx) {
    const r = await chooseFiles();
    if (r.error) this.note = { text: r.error, bad: true };
    this.addFiles(r.files, cx);
    cx.notify();
  }

  async submit(cx) {
    const a = this.address, b = this;
    if (this.sending || !a) return;
    const now = b.input.value();
    const text = withoutEnter(now, now === this.typed[1] ? this.typed[0] : this.typed[1]).replace(/\s+$/, "");
    if (!text.trim() && !b.files.length) { b.setText(""); return; }
    // A screen command alone ("/model", "/status"): not sent; the text stays for a value to be added.
    const had = this.cmds.get(a);
    const blocked = b.files.length ? null : screenNote(had?.list, had?.screens, text);
    if (blocked) { b.setText(text); this.note = { text: blocked, bad: true }; cx.notify(); return; }
    // The list shows and the name is not whole yet: Enter completes it (a part of a name would run another command).
    const s = text !== this.slashClosed ? this.slashFor(text) : null;
    if (s && !s.items.some((c) => c.name === s.query)) return this.complete(s, s.items[s.pick], cx);
    const files = b.files;
    this.sending = true; this.note = null; this.recalled = null;
    const out = isCommand(text) ? null : this.outbox.add(a, text, withFiles(text, files), this.rows(a));
    this.onSend?.(a, cx);
    b.setText(""); b.files = [];
    cx.notify();
    try {
      const r = await sidecar.send(a, withFiles(text, files), files, this.seen?.(a) ?? null);
      const done = r.lines.find((l) => l.type === "done");
      const moved = sidecar.agentChanged(done), fresh = sidecar.newConversation(done);
      // Only "sent" and "unconfirmed" (it may still arrive) mean the text went out; any other result did not send.
      if (r.error || !done || (done.result !== "sent" && done.result !== "unconfirmed")) {
        if (out) this.outbox.drop(out);
        // Put the text back, unless the box moved to another agent or something new was typed.
        if (this.address === a && !b.input.value()) { b.setText(text); b.files = files; }
        else if (this.address !== a) this.drafts.set(a, { text, files });
        this.note = { text: fresh ? sidecar.NEW_CONVERSATION : moved ? sidecar.AGENT_CHANGED : (r.error?.message ?? done?.message) || "The message was not sent.", bad: true };
        if (fresh) this.onNewConversation?.(a, cx);
      } else {
        if (out) this.outbox.sent(out);
        // Another agent came into the box meanwhile: the draft on file is the sent text, or what was typed after it.
        const path = this.address !== a ? this.keptPath.get(a) : null;
        if (path) { const d = this.drafts.get(a); this.kept.set(path, d?.text ?? "", d?.files ?? []); }
        if (done.result === "unconfirmed") this.note = { text: "Sent. The agent did not confirm it yet.", bad: false };
        this.onSent?.(a);
      }
    } finally { this.sending = false; cx.notify(); }
  }

  // Beside Send, not in its place: a message can still go out while the agent works.
  stopButton(t) {
    const busy = Boolean(this.stopping);
    return h_flex().id("stop").tooltip("Stop this turn (⌘.)").h(30).px(12).gap(6).items_center().flex_none().rounded(15).text_size(12.5).font_weight(500)
      .bg(fill(t, busy ? 1 : 2)).text_color(busy ? t.dim : t.foreground)
      .when(!busy, (el) => el.hover((s) => s.bg(fill(t, 3))).on_click((_e, cx) => cx.spawn((cx) => this.stop(cx))))
      .child(div().size(9).flex_none().rounded(2).bg(busy ? t.dim : t.foreground))
      .child(busy ? "Stopping…" : "Stop");
  }

  render(agent, t) {
    const tags = tagsFor(agent, agent ? this.status.get(agent.address) : null);
    const branch = tags.find((x) => x.kind === "branch");
    const b = this.box(agent);
    if (!b) return div();
    const s = this.slash();
    const shown = s ? s.items.slice(s.top, s.top + SLASH_ROWS) : [];
    const row = (c, j) => h_flex().id(`slash-${s.top + j}`).w_full().h(ROW_PX).px(10).gap(10).items_center().rounded(8)
      .when(s.top + j === s.pick, (el) => el.bg(t.selected))
      .hover((st) => st.bg(t.hover))
      .on_click((_e, cx) => this.complete(s, c, cx))
      .child(div().flex_none().text_size(13).font_weight(500).text_color(t.foreground).child(s.kind === "arg" ? c.name : `/${c.name}`))
      .when(Boolean(c.hint), (el) => el.child(div().flex_none().text_size(12).text_color(t.dim).child(c.hint)))
      .child(div().flex_1().min_w(0).truncate().text_size(12).text_color(t.muted).child(c.description || ""))
      // Sent bare, it opens a screen in the terminal (a picker, settings): it goes out only with a value.
      .when(Boolean(c.screen), (el) => el.child(div().flex_none().text_size(11).text_color(t.dim).child("needs a value")));
    const more = s && s.items.length > SLASH_ROWS
      ? div().id("slash-more").w_full().px(10).pt(2).text_size(11).text_color(t.dim)
        .child(`${s.top + 1}–${s.top + shown.length} of ${s.items.length}`)
      : null;
    const empty = !b.input.value().trim() && !b.files.length;
    const tag = (x) => h_flex().h(22).px(8).gap(5).items_center().rounded(7).flex_none().text_size(11.5)
      .bg(x.warn ? t.blocked : fill(t, 1)).text_color(x.warn ? onColor(t.blocked, t) : t.muted)
      .when(x.kind === "branch", (el) => el.child(svg(icon("branch")).size(11)))
      .when(x.kind === "cwd", (el) => el.child(svg(icon("folder")).size(11)))
      .child(div().max_w(220).truncate().child(x.text));
    const fileChip = (p, i) => h_flex().id(`file-${i}`).h(26).pl(8).pr(4).gap(6).items_center().rounded(8).bg(fill(t, 2)).text_size(12).text_color(t.foreground)
      .child(svg(icon("doc")).size(12).flex_none().text_color(t.muted))
      .child(div().max_w(180).truncate().child(base(p)))
      .child(div().id(`file-x-${i}`).size(16).flex().items_center().justify_center().rounded(4).text_color(t.muted).hover((s) => s.bg(t.hover))
        .on_click((_e, cx) => { this.files = this.files.filter((f) => f !== p); cx.notify(); }).child(svg(icon("close")).size(10)));
    return v_flex().id("composer").w_full().px(16).pb(14).pt(10).gap(8).items_center()
      .key_context(PASTE_CONTEXT)
      .on_action(PASTE_ACTION, (_e, cx) => { const text = cx.read_from_clipboard?.(); cx.spawn((cx) => this.paste(cx, text)); })
      .when(setting("status_row") !== "hide", (el) => el.child(h_flex().id("tags").w_full().max_w(800).gap(5).items_center().overflow_x_scroll().children(tags.map(tag))))
      .when(Boolean(s), (el) => el.child(v_flex().id("slash").w_full().max_w(800).p(5).gap(0).rounded(13).bg(t.raised)
        .border(1).border_color(t.border).shadow_sm().on_scroll_wheel((e, cx) => this.slashWheel(e, cx))
        .children(shown.map(row)).when(Boolean(more), (l) => l.child(more))))
      .child(v_flex().id("box").w_full().max_w(800).rounded(18).bg(t.raised).border(1).border_color(t.border).shadow_sm().px(12).pt(12).pb(10).gap(8)
        .when(this.files.length > 0, (el) => el.child(h_flex().gap(6).flex_wrap().children(this.files.map(fileChip))))
        .child(div().id("slash-keys").w_full()
          .when(Boolean(s), (el) => el.key_context(SLASH_CONTEXT))
          .when(!s && this.recalling(), (el) => el.key_context(RECALL_CONTEXT))
          .on_action(RECALL.up, (_e, cx) => this.recallKey(1, cx))
          .on_action(RECALL.down, (_e, cx) => this.recallKey(-1, cx))
          .on_action(SLASH.up, (_e, cx) => this.slashKey("up", cx))
          .on_action(SLASH.down, (_e, cx) => this.slashKey("down", cx))
          .on_action(SLASH.complete, (_e, cx) => this.slashKey("complete", cx))
          .on_action(SLASH.close, (_e, cx) => this.slashKey("close", cx))
          .child(Textarea.new(b.input).w_full()))
        .child(h_flex().gap(8).items_center()
          .when(canPick(), (el) => el.child(div().id("attach").size(28).flex_none().flex().items_center().justify_center().rounded(14).text_color(t.muted)
            .hover((s) => s.bg(t.hover).text_color(t.foreground))
            .on_click((_e, cx) => cx.spawn((cx) => this.pickFiles(cx))).child(svg(icon("plus")).size(15))))
          .child(div().flex_1())
          // The tag row names the branch; without that row it is here.
          .when(Boolean(branch) && setting("status_row") === "hide", (el) => el.child(h_flex().gap(4).items_center().text_size(12).text_color(t.muted)
            .child(svg(icon("branch")).size(12)).child(div().max_w(200).truncate().child(branch.text))))
          .when(this.stoppable(), (el) => el.child(this.stopButton(t)))
          .child(div().id("send").size(30).flex_none().flex().items_center().justify_center().rounded(15)
            .bg(empty || this.sending ? fill(t, 2) : t.accent).text_color(empty || this.sending ? t.dim : onColor(t.accent, t))
            .when(!empty && !this.sending, (el) => el.hover((s) => s.opacity(0.88)))
            .on_click((_e, cx) => cx.spawn((cx) => this.submit(cx)))
            .child(this.sending ? svg(icon("spinner")).size(13).spin(SPIN_MS) : svg(icon("send")).size(15)))))
      .when(Boolean(this.note), (el) => el.child(div().id("send-note").w_full().max_w(800).text_size(12)
        .text_color(this.note.bad ? t.blocked : t.muted).child(this.note.text)));
  }
}
