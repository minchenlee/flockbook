// The "palette" view: the command palette (⌘K), a dialog over the window. Type a few letters and jump to a tab
// of any workspace, a workspace, something the shown agent pointed to (a pull request, a link, a file: the
// Resources list), or run a Flockbook command. Up and Down move, Enter goes, Esc closes. Herdr's own palette
// (⌘⇧P) lists none of these. The setting Command palette off: ⌘K does nothing here.
import { div, svg } from "gpui-kit";
import { v_flex, h_flex, Input, InputState } from "gpui-base";
import { theme, props, spaces, closeOverlay, run, shared, setShared } from "herdr";
import * as sidecar from "./sidecar.js";
import { tabLabel, tabAgents, agentName, openTab, currentTerminal, icon, KEY_PALETTE, KEY_RECENT } from "./state.js";
import { command, statusMark } from "./top.js";
import { emptyScreen, keycap, keyHints } from "./ui.js";
import { openItem, term } from "./resources.js";
import { openQuotaCard, quotaLines } from "./quota.js";
import { setting } from "./config.js";
import { pickSession, shortFolder, PAGE } from "./history.js";
import { prFor, prLine } from "./prstatus.js";

export const ROW_H = 34, SHOWN = 9, HEAD_H = 24;
// The Flockbook commands: what the keys in keys.json do, by name.
export const COMMANDS = [
  { c: "next", label: "Next agent that needs you", keys: "⌘J", icon: "bell" },
  { c: "needs", label: "Needs you", keys: "⌘⇧I", icon: "inbox" },
  { c: "overview", label: "Overview", keys: "⌘⇧\\", icon: "grid" },
  { c: "history", label: "History", keys: "⌘⇧H", icon: "history" },
  { c: "resources", label: "Resources", keys: "⌘⇧R", icon: "link" },
  { c: "terminal", label: "Agent's terminal", keys: "⌃`", icon: "terminal" },
  { c: "stop", label: "Stop the agent's turn", keys: "⌘.", icon: "close" },
  { c: "sidebar", label: "Show or hide the sidebar", keys: "⌘B", icon: "sidebar" },
  { c: "find", label: "Find in chat", keys: "⌘F", icon: "search" },
  { c: "settings", label: "Flockbook settings", keys: "⌘⇧,", icon: "sliders" },
  { c: "text-larger", label: "Chat text: larger", keys: "⌥⌘=", icon: "plus" },
  { c: "text-smaller", label: "Chat text: smaller", keys: "⌥⌘-", icon: "arrow-down" },
  { c: "usage", label: "Usage left", keys: "", icon: "ring-o-75" },
  { run: "tab.new", label: "New tab", keys: "⌘T", icon: "compose" },
  { run: "space.new", label: "New workspace", keys: "⌘⇧N", icon: "folder" },
  { run: "app.settings", label: "Herdr settings", keys: "⌘,", icon: "gear" },
];

// A resource's row (the shown agent's Resources list): a pull request or an issue is named by its number and its
// repository ("#12 · acme/shop"), with what GitHub says of it when the Resources window asked, and the words
// people call it by ("pr", "pull request"), so "#12", "pull request" and "acme" all find it.
export function resourceEntry(it, i, address, go) {
  const m = /^https:\/\/github\.com\/([\w.-]+)\/([\w.-]+)\/(pull|issues)\/(\d+)/.exec(String(it.target ?? ""));
  if (m && (it.kind === "pr" || it.kind === "issue")) {
    const status = it.kind === "pr" ? prFor(it.target, address)?.status ?? null : null;
    const line = status ? prLine(status) : `#${m[4]}`;
    return { id: `res-${i}`, kind: it.kind, title: it.title || `#${m[4]}`, sub: `${line} · ${m[1]}/${m[2]}`,
      keys: it.kind === "pr" ? "pr pull request" : "issue", go };
  }
  return { id: `res-${i}`, kind: it.kind, title: it.title || it.target, sub: it.title ? it.target : "", go };
}

// How many History conversations show before any typing.
export const RECENT_SESSIONS = 5;
// The History conversations as rows, in the order given (newest first). One with no message has no name to know it
// by: never listed here (the History screen has it). Nothing typed: only the newest few a person sat at. Typed:
// every named one, runs no one sat at (`auto`) too.
export function sessionEntries(sessions, typed) {
  const named = sessions.filter((s) => s.title);
  const list = String(typed ?? "").trim() ? named : named.filter((s) => !s.auto).slice(0, RECENT_SESSIONS);
  return list.map((s) => ({ id: `session-${s.agent}-${s.id}`, kind: "session", title: s.title, sub: `History · ${shortFolder(s.cwd)}`, go: () => pickSession(s.path) }));
}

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
  // The typed letters as they stand in the text ("web" in "web.dev") count far more than the same letters picked
  // from several words ("Why … the … build").
  if (q.length >= 3 && s.includes(q)) total += 20;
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
        active: Boolean(s.active && tab.active), tab: tab.id,
        sub: [s.name, a && agentName(a) !== title ? agentName(a) : null].filter(Boolean).join(" · "), go: () => openTab(s.id, tab) });
    }
  }
  // Where you most likely go first: the tabs that wait for you, then the ones shown last (Enter alone goes back to
  // the one before), then the rest; the tab on screen last.
  const seen = shared(KEY_RECENT) ?? [], place = (e) => (e.active ? 1e6 : e.status === "blocked" ? -1 : seen.includes(e.tab) ? seen.indexOf(e.tab) : 1e5);
  out.sort((a, b) => place(a) - place(b));
  const tabs = (n) => (n === 1 ? "1 tab" : `${n} tabs`);
  for (const s of spaces()) out.push({ id: `space-${s.id}`, kind: "space", title: s.name, sub: [s.folder ? shortFolder(s.folder) : null, tabs((s.tabs ?? []).filter((t) => !t.settled).length)].filter(Boolean).join(" · "), go: () => run("space.select", { id: s.id }) });
  for (const c of COMMANDS) {
    if (c.c === "usage" && !quotaLines().length) continue;
    if (c.c === "history" && setting("history") !== "on") continue;
    out.push({ id: `cmd-${c.c ?? c.run}`, kind: "command", icon: c.icon, title: c.label, sub: c.keys, go: () => (c.run ? run(c.run, {}) : c.c === "usage" ? openQuotaCard() : command(c.c)) });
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
  const one = (e, w) => {
    const a = score(e.title, w); if (a != null) return a + 2;
    const b = e.sub ? score(e.sub, w) : null; if (b != null) return b / 2;
    // The words a kind is called by ("pull request" for a PR): a whole word, never letters picked from it.
    const ks = e.keys ? e.keys.split(" ") : [], lw = w.toLowerCase();
    return ks.includes(lw) ? 12 : ks.some((k) => k.startsWith(lw)) ? 1 : null;
  };
  return list.map((e, i) => {
    // All the words as one in the title ("rel no" for "release notes"), else each word by itself.
    const whole = words.length > 1 ? score(e.title, words.join("")) : null;
    // "pull request" typed: the kind's own words as one.
    if (whole == null && words.length > 1 && e.keys && e.keys.includes(words.join(" ").toLowerCase())) return { e, sc: 12, i };
    let sc = whole != null ? whole + 2 : 0;
    if (whole == null) for (const w of words) { const x = one(e, w); if (x == null) return null; sc += x; }
    return { e, sc, i };
  }).filter(Boolean).sort((x, y) => y.sc - x.sc || x.i - y.i).map((x) => x.e);
}

// The header each row is listed under: what the row is.
export const GROUPS = ["Tabs", "Workspaces", "Commands", "This agent's links and files", "History"];
export const groupOf = (e) => (e.kind === "tab" ? "Tabs" : e.kind === "space" ? "Workspaces" : e.kind === "command" ? "Commands" : e.kind === "session" ? "History" : "This agent's links and files");
// The matches under their headers. Nothing typed: the groups in their own order. Typed: the group with the best
// match first, and in a group the best match first, so the first row is still the best match of all.
export function grouped(list, typed) {
  const rows = matches(list, typed);
  const order = String(typed ?? "").trim() ? [...new Set(rows.map(groupOf))] : GROUPS;
  return order.flatMap((g) => rows.filter((e) => groupOf(e) === g));
}
// What is drawn around the chosen row `at`: headers ({ head }) and rows ({ e, i }), as many as fit in the height of
// SHOWN rows. A group's header shows whenever its first row does.
// What is drawn: headers and rows in the height of SHOWN rows. `top` (the first item drawn last time, on `.top` of
// the result): the window stays where it was while the chosen row is in it, and moves only when the choice goes
// past its bottom (the row then becomes the last one) or above its top. Without `top`: from the row's header down.
export function windowOf(rows, at, top = null) {
  const items = [];
  rows.forEach((e, i) => { if (i === 0 || groupOf(rows[i - 1]) !== groupOf(e)) items.push({ head: groupOf(e) }); items.push({ e, i }); });
  if (!items.length) return [];
  const h = (x) => (x.head ? HEAD_H : ROW_H), room = SHOWN * ROW_H;
  const idx = Math.max(0, items.findIndex((x) => x.i === at));
  const headed = (k) => (k > 0 && items[k - 1].head ? k - 1 : k);
  const fill = (from) => { let to = from, used = 0; while (to < items.length && used + h(items[to]) <= room) { used += h(items[to]); to++; } return { from, to, used }; };
  let from = top == null ? headed(idx) : Math.min(Math.max(0, top), items.length - 1);
  if (idx < from) from = headed(idx);
  let w = fill(from);
  if (idx >= w.to) {
    // Past the bottom: the chosen row last, as many above it as fit.
    let f = idx + 1, used = 0;
    while (f > 0 && used + h(items[f - 1]) <= room) { used += h(items[f - 1]); f--; }
    w = fill(f);
  }
  // Room left at the end of the list: more above.
  while (w.from > 0 && w.used + h(items[w.from - 1]) <= room) { w.from--; w.used += h(items[w.from]); }
  let to = w.to;
  if (items[to - 1]?.head) to--;   // a header alone at the end says nothing
  const out = items.slice(w.from, to);
  out.top = w.from;
  return out;
}

const KIND_ICON = { space: "grid", command: "sliders", pr: "branch", issue: "message", link: "globe", doc: "file-text", cmd: "terminal", session: "history" };

export class PaletteView {
  constructor(cx) {
    this.overlay = props()?.overlay ?? null;
    this.at = 0;
    this.top = null;
    this.extra = [];
    this.input = InputState.new({ placeholder: "Jump to a tab, a workspace, a pull request or a command" });
    this.input.on("change", (_e, cx) => { this.at = 0; this.top = null; cx.notify?.(); });
    this.input.on("submit", (_e, cx) => this.go(this.rows()[this.at], cx));
    try { this.input.focus(); } catch { /* focused on the first click */ }
    // What the shown agent pointed to, from the helper (this copy of the mod has no list in memory).
    cx?.spawn?.(async (cx) => {
      const a = currentTerminal();
      if (!a || !(await sidecar.hasCommand("resources"))) return;
      const r = await sidecar.resources(term(a.address));
      if (r.error) return;
      this.extra = r.lines.filter((l) => l.type === "res" && l.kind !== "cmd" && l.target).slice(0, 60)
        .map((it, i) => resourceEntry(it, i, a.address, (cx) => openItem(it, a.address, cx)));
      cx.notify?.();
    });
    // The conversations the History screen lists first (with the setting History on): a pick shows it there.
    this.sessions = [];
    cx?.spawn?.(async (cx) => {
      if (setting("history") !== "on" || !(await sidecar.hasCommand("history"))) return;
      const r = await sidecar.history(null, PAGE);
      if (r.error) return;
      this.sessions = r.lines.filter((l) => l.type === "session" && l.path);
      cx.notify?.();
    });
  }

  rows() {
    const typed = this.input.value();
    return grouped(entries([...this.extra, ...sessionEntries(this.sessions, typed)]), typed);
  }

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
    // The rows around the chosen one, under their headers (a mod draws no scroll position of its own here). The
    // window stays put until the choice reaches its edge, as a list scrolls.
    const shown = windowOf(rows, this.at, this.top);
    this.top = shown.top ?? null;
    const head = (name) => div().id(`pal-head-${name}`).h(HEAD_H).px(10).flex().items_end().pb(4).flex_none().text_size(11).font_semibold().text_color(t.muted).child(name);
    const mark = (e) => (e.kind === "tab" ? statusMark(e.status, t) : svg(icon(e.icon ?? KIND_ICON[e.kind] ?? "link")).size(14).text_color(t.muted));
    const row = (e, i) => h_flex().id(`pal-${e.id}`).h(ROW_H).px(10).gap(10).items_center().rounded(8).flex_none()
      .when(i === this.at, (el) => el.bg(t.selected))
      .when(i !== this.at, (el) => el.hover((s) => s.bg(t.hover)))
      .on_click((_e, cx) => this.go(e, cx))
      .child(h_flex().w(18).flex_none().justify_center().child(mark(e)))
      .child(div().flex_none().max_w(300).truncate().text_size(13.5).when(i === this.at, (el) => el.font_weight(500)).text_color(t.foreground).child(e.title))
      .child(div().flex_1().min_w(0).truncate().text_size(12).text_color(t.muted).child(e.kind === "command" ? "" : e.sub ?? ""))
      .when(e.kind === "command" && Boolean(e.sub), (el) => el.child(keycap(t, e.sub)));
    return v_flex().id("palette").size_full()
      .on_key_down((e, cx) => {
        const k = e?.key;
        if (k === "down" || k === "arrowdown") { cx.stop_propagation?.(); this.move(1, cx); }
        else if (k === "up" || k === "arrowup") { cx.stop_propagation?.(); this.move(-1, cx); }
        else if (k === "escape") { cx.stop_propagation?.(); this.close(); }
      })
      .child(h_flex().id("palette-field").h(50).px(18).gap(12).items_center().flex_none().border_b(1).border_color(t.border)
        .child(svg(icon("search")).size(16).flex_none().text_color(t.muted))
        .child(div().flex_1().min_w(0).child(Input.new(this.input).w_full().text_size(15).text_color(t.foreground))))
      .child(v_flex().id("palette-list").flex_1().min_h(0).px(8).py(6).gap(1)
        .children(shown.map((x) => (x.head ? head(x.head) : row(x.e, x.i))))
        .when(!rows.length, (el) => el.child(emptyScreen(t, { name: "search", title: "Nothing matches", line: "Try a part of a tab, a workspace or a command." }))))
      .child(h_flex().h(36).px(16).items_center().flex_none().border_t(1).border_color(t.border).text_size(11.5).text_color(t.muted)
        .child(div().flex_1().child(shown.filter((x) => x.e).length < rows.length ? `${this.at + 1} of ${rows.length}` : ""))
        .child(keyHints(t, [[["↑", "↓"], "move"], [["↩"], "go"], [["esc"], "close"]])));
  }
}

