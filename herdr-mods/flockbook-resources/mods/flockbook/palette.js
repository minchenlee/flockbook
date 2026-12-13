// The "palette" view: the command palette (⌘K), a dialog over the window. Type a few letters and jump to a tab
// of any workspace, a workspace, something the shown agent pointed to (a pull request, a link, a file: the
// Resources list), or run a Flockbook command. Up and Down move, Enter goes, Esc closes. Herdr's own palette
// (⌘⇧P) lists none of these. The setting Command palette off: ⌘K does nothing here.
import { div, svg } from "gpui-kit";
import { v_flex, h_flex, Input, InputState } from "gpui-base";
import { theme, props, spaces, closeOverlay, run, shared, setShared } from "herdr";
import * as sidecar from "./sidecar.js";
import { tabLabel, tabAgents, agentName, openTab, currentTerminal, icon, KEY_PALETTE } from "./state.js";
import { command, statusMark } from "./top.js";
import { openItem, term } from "./resources.js";
import { openQuotaCard, quotaLines } from "./quota.js";
import { setting } from "./config.js";
import { pickSession, titleOf, shortFolder } from "./history.js";

export const ROW_H = 34, SHOWN = 9;
// The Flockbook commands: what the keys in keys.json do, by name.
export const COMMANDS = [
  { c: "needs", label: "Needs you", keys: "⌘⇧I" },
  { c: "overview", label: "Overview", keys: "⌘⇧\\" },
  { c: "history", label: "History", keys: "⌘⇧H" },
  { c: "resources", label: "Resources", keys: "⌘⇧R" },
  { c: "terminal", label: "Agent's terminal", keys: "⌃`" },
  { c: "sidebar", label: "Show or hide the sidebar", keys: "⌘B" },
  { c: "find", label: "Find in chat", keys: "⌘F" },
  { c: "settings", label: "Flockbook settings", keys: "⌘⇧," },
  { c: "text-larger", label: "Chat text: larger", keys: "⌥⌘=" },
  { c: "text-smaller", label: "Chat text: smaller", keys: "⌥⌘-" },
  { c: "usage", label: "Usage left", keys: "" },
  { run: "tab.new", label: "New tab", keys: "⌘T" },
  { run: "space.new", label: "New workspace", keys: "⌘⇧N" },
  { run: "app.settings", label: "Herdr settings", keys: "⌘," },
];

// How well `text` matches what was typed: null for no match, else higher is better. Every typed letter must be
// in the text in order (case ignored, spaces in the typed text skipped); a match at the start of the text or of
// a word, and letters side by side, count more.
export function score(text, typed) {
  const q = String(typed ?? "").toLowerCase().replace(/\s+/g, "");
  if (!q) return 0;
  const s = String(text ?? "").toLowerCase();
  let at = 0, total = 0, last = -2;
  for (const ch of q) {
    const i = s.indexOf(ch, at);
    if (i < 0) return null;
    total += 1;
    if (i === last + 1) total += 5;
    if (i === 0 || /[\s/\-_.·:#]/.test(s[i - 1])) total += 4;
    last = i; at = i + 1;
  }
  return total - s.length / 200;
}

// Everything the palette lists, before any typing: the tabs of every workspace (not the ones put away), the
// workspaces, the commands, then `extra` (the shown agent's resources). Each: { id, kind, title, sub, go }.
export function entries(extra = []) {
  const out = [];
  for (const s of spaces()) {
    for (const tab of (s.tabs ?? []).filter((t) => !t.settled)) {
      const a = tabAgents(tab.id)[0] ?? null;
      const title = tabLabel(tab);
      out.push({ id: `tab-${tab.id}`, kind: "tab", title, status: tab.status ?? null,
        sub: [s.name, a && agentName(a) !== title ? agentName(a) : null].filter(Boolean).join(" · "), go: () => openTab(s.id, tab) });
    }
  }
  for (const s of spaces()) out.push({ id: `space-${s.id}`, kind: "space", title: s.name, sub: "Workspace", go: () => run("space.select", { id: s.id }) });
  for (const c of COMMANDS) {
    if (c.c === "usage" && !quotaLines().length) continue;
    if (c.c === "history" && setting("history") !== "on") continue;
    out.push({ id: `cmd-${c.c ?? c.run}`, kind: "command", title: c.label, sub: c.keys, go: () => (c.run ? run(c.run, {}) : c.c === "usage" ? openQuotaCard() : command(c.c)) });
  }
  return [...out, ...extra];
}

// The rows for what was typed: nothing typed, everything in its order; else the matches, the best first. Each
// typed word must match the title, or else the small line under it (that counts half). A word's letters are never
// taken partly from the title and partly from the small line: such a match is by chance (a link listed for "new"
// because its title has an n and an e and its address a w).
export function matches(list, typed) {
  const words = String(typed ?? "").trim().split(/\s+/).filter(Boolean);
  if (!words.length) return list;
  const one = (e, w) => { const a = score(e.title, w); if (a != null) return a + 2; const b = e.sub ? score(e.sub, w) : null; return b != null ? b / 2 : null; };
  return list.map((e, i) => {
    // All the words as one in the title ("rel no" for "release notes"), else each word by itself.
    const whole = words.length > 1 ? score(e.title, words.join("")) : null;
    let sc = whole != null ? whole + 2 : 0;
    if (whole == null) for (const w of words) { const x = one(e, w); if (x == null) return null; sc += x; }
    return { e, sc, i };
  }).filter(Boolean).sort((x, y) => y.sc - x.sc || x.i - y.i).map((x) => x.e);
}

const KIND_ICON = { space: "grid", command: "sliders", pr: "branch", issue: "message", link: "globe", doc: "file-text", cmd: "terminal", session: "message" };

export class PaletteView {
  constructor(cx) {
    this.overlay = props()?.overlay ?? null;
    this.at = 0;
    this.extra = [];
    this.input = InputState.new({ placeholder: "Jump to a tab, a workspace, a pull request or a command" });
    this.input.on("change", (_e, cx) => { this.at = 0; cx.notify?.(); });
    this.input.on("submit", (_e, cx) => this.go(this.rows()[this.at], cx));
    try { this.input.focus(); } catch { /* focused on the first click */ }
    // What the shown agent pointed to, from the helper (this copy of the mod has no list in memory).
    cx?.spawn?.(async (cx) => {
      const a = currentTerminal();
      if (!a || !(await sidecar.hasCommand("resources"))) return;
      const r = await sidecar.resources(term(a.address));
      if (r.error) return;
      this.extra = r.lines.filter((l) => l.type === "res" && l.kind !== "cmd" && l.target).slice(0, 60).map((it, i) => ({
        id: `res-${i}`, kind: it.kind, title: it.title || it.target, sub: it.title ? it.target : "", go: (cx) => openItem(it, a.address, cx) }));
      cx.notify?.();
    });
    // The newest conversations of the History screen (with the setting History on): a pick shows it there.
    this.sessions = [];
    cx?.spawn?.(async (cx) => {
      if (setting("history") !== "on" || !(await sidecar.hasCommand("history"))) return;
      const r = await sidecar.history(null, 40);
      if (r.error) return;
      this.sessions = r.lines.filter((l) => l.type === "session" && l.path).map((s) => ({
        id: `session-${s.agent}-${s.id}`, kind: "session", title: titleOf(s), sub: `History · ${shortFolder(s.cwd)}`, go: () => pickSession(s.path) }));
      cx.notify?.();
    });
  }

  rows() { return matches(entries([...this.extra, ...this.sessions]), this.input.value()); }

  close() {
    if (shared(KEY_PALETTE) === this.overlay) setShared(KEY_PALETTE, null);
    if (this.overlay) closeOverlay(this.overlay);
  }

  go(entry, cx) {
    if (!entry) return;
    this.close();
    entry.go(cx);
  }

  move(by, cx) {
    const n = this.rows().length;
    if (!n) return;
    this.at = (this.at + by + n) % n;
    cx?.notify?.();
  }

  render(_cx) {
    const t = theme();
    const rows = this.rows();
    if (this.at >= rows.length) this.at = Math.max(0, rows.length - 1);
    // The window of rows around the chosen one (a mod draws no scroll position of its own here).
    const from = Math.max(0, Math.min(this.at - Math.floor(SHOWN / 2), rows.length - SHOWN));
    const mark = (e) => (e.kind === "tab" ? statusMark(e.status, t) : svg(icon(KIND_ICON[e.kind] ?? "link")).size(14).text_color(t.muted));
    const row = (e, i) => h_flex().id(`pal-${e.id}`).h(ROW_H).px(10).gap(10).items_center().rounded(8).flex_none()
      .when(i === this.at, (el) => el.bg(t.selected))
      .when(i !== this.at, (el) => el.hover((s) => s.bg(t.hover)))
      .on_click((_e, cx) => this.go(e, cx))
      .child(h_flex().w(18).flex_none().justify_center().child(mark(e)))
      .child(div().flex_none().max_w(300).truncate().text_size(13.5).text_color(t.foreground).child(e.title))
      .child(div().flex_1().min_w(0).truncate().text_size(12).text_color(t.muted).child(e.kind === "command" ? "" : e.sub ?? ""))
      .when(e.kind === "command" && Boolean(e.sub), (el) => el.child(div().flex_none().text_size(11.5).text_color(t.dim).child(e.sub)));
    return v_flex().id("palette").size_full().p(10).gap(8)
      .on_key_down((e, cx) => {
        const k = e?.key;
        if (k === "down" || k === "arrowdown") { cx.stop_propagation?.(); this.move(1, cx); }
        else if (k === "up" || k === "arrowup") { cx.stop_propagation?.(); this.move(-1, cx); }
        else if (k === "escape") { cx.stop_propagation?.(); this.close(); }
      })
      .child(h_flex().id("palette-field").h(38).px(12).gap(8).items_center().flex_none().rounded(10).bg(t.background).border(1).border_color(t.border)
        .child(svg(icon("search")).size(14).flex_none().text_color(t.muted))
        .child(div().flex_1().min_w(0).child(Input.new(this.input).w_full().text_size(14).text_color(t.foreground))))
      .child(v_flex().id("palette-list").flex_1().min_h(0).gap(1)
        .children(rows.slice(from, from + SHOWN).map((e, i) => row(e, from + i)))
        .when(!rows.length, (el) => el.child(div().p(12).text_size(13).text_color(t.muted).child("Nothing matches."))))
      .child(h_flex().h(20).px(6).flex_none().text_size(11.5).text_color(t.dim)
        .child(div().flex_1().child(rows.length > SHOWN ? `${this.at + 1} of ${rows.length}` : ""))
        .child("↑↓ move · Enter go · Esc close"));
  }
}

