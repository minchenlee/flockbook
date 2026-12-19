// The "history" view: the conversations Claude Code and Codex kept on this computer (the helper's `history`,
// docs/protocol.md). The list on the left (a search field, this folder or all, by day), the picked one on the
// right: its last messages, read only, with Resume (a new tab that runs the agent's own resume command in the
// conversation's folder), Fork (Claude Code: a new conversation from this one) and Copy ID. Nothing is read
// while the screen is not shown, and nothing at all with the setting History off.
import { div, svg } from "gpui-kit";
import { v_flex, h_flex, Input, InputState } from "gpui-base";
import { theme, spaces, agents, run, notify, shared, setShared } from "herdr";
import * as sidecar from "./sidecar.js";
import { setting } from "./config.js";
import { icon, watchEdge, noteWindowHeight, viewOnScreen, windowUp, showScreen, openTab, tabLabel } from "./state.js";
import { startTop, BAR_H } from "./top.js";
import { markdownView } from "./mdblocks.js";

const NAMES = { claude: "Claude Code", codex: "Codex" };
export const LIST_W = 340, ROW_H = 52, RELOAD_MS = 30_000;
// Typing waits this long before the helper searches the messages (each key does not start a search).
export const SEARCH_MS = 350;
// The preview's text size over the chat's default 16 px.
export const PREVIEW_K = 13.5 / 16;
export const historyOn = () => setting("history") === "on";

// "Today", "Yesterday", else "Mon 12 Jan" (with the year when it is another one).
export function dayOf(ms, now = Date.now()) {
  const d = new Date(ms), n = new Date(now);
  const day = (x) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const diff = Math.round((day(n) - day(d)) / 86_400_000);
  if (diff <= 0) return "Today";
  if (diff === 1) return "Yesterday";
  return d.toLocaleDateString("en-GB", { weekday: "short", day: "numeric", month: "short", ...(d.getFullYear() === n.getFullYear() ? {} : { year: "numeric" }) });
}
// "14:05".
export const timeOf = (ms) => { const d = new Date(ms); return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`; };
// "~/w/app" for a path under the home folder (as far as the path itself shows it), and only its end when long.
export function shortFolder(path) {
  const p = String(path ?? "").replace(/^\/(Users|home)\/[^/]+/, "~");
  return p.length > 40 ? `…${p.slice(-39)}` : p;
}
export const titleOf = (s) => s.title || `(no message) ${String(s.id).slice(0, 8)}`;

// The conversations open in a tab now: { path → terminal } from the helper's `glance` (each agent's log on this
// computer), and the tab that terminal is in. Resume on one of them would start a second agent on the same log.
export function openMap(glanceLines) {
  const m = new Map();
  for (const l of glanceLines ?? []) if (l.type === "glance" && l.path && l.terminal) m.set(l.path, l.terminal);
  return m;
}
export function openTabOf(session, open) {
  const terminal = open?.get(session?.path);
  if (!terminal) return null;
  const a = agents().find((x) => String(x.address ?? "").replace(/^hc:/, "") === terminal);
  if (!a) return null;
  for (const sp of spaces()) {
    const tab = (sp.tabs ?? []).find((t) => t.id === a.tab);
    if (tab) return { space: sp.id, tab, name: tabLabel(tab) };
  }
  return null;
}

// The sessions to list: those whose title, folder or id has every typed word (case ignored).
export function filtered(sessions, typed) {
  const words = String(typed ?? "").toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return sessions;
  return sessions.filter((s) => { const hay = `${s.title ?? ""} ${s.cwd ?? ""} ${s.id} ${NAMES[s.agent] ?? s.agent}`.toLowerCase(); return words.every((w) => hay.includes(w)); });
}
// [{ day, items }] in the order given (newest first).
export function byDay(sessions, now = Date.now()) {
  const out = [];
  for (const s of sessions) {
    const day = dayOf(s.at, now);
    if (out.at(-1)?.day !== day) out.push({ day, items: [] });
    out.at(-1).items.push(s);
  }
  return out;
}
// The folder "This folder" means: the shown workspace's.
export const thisFolder = () => spaces().find((s) => s.active)?.folder ?? null;

// The palette's pick of a conversation: the History screen shows it (another copy of this mod reads it there).
const KEY_PICK = "flockbook.history.pick";
export function pickSession(path) { setShared(KEY_PICK, path); showScreen("history"); }

// A new tab that runs `argv` (the agent's own command) in the conversation's folder. False when there is none.
export function openIn(session, argv) {
  if (!Array.isArray(argv) || !argv.length) return false;
  run("tab.new", { ...(session.cwd ? { folder: session.cwd } : {}), argv, focus: true });
  showScreen("chat");
  return true;
}

export class HistoryView {
  constructor(cx) {
    this.top = {}; startTop(cx, this.top, "history");
    this.sessions = []; this.error = null; this.loaded = 0; this.loading = false;
    this.scope = "all"; this.picked = null; this.preview = null; this.copied = null;
    this.open = new Map();     // the conversations open in a tab now (openMap)
    this.found = null;         // { query, scope, sessions }: the helper's search of the messages too
    this.typedAt = 0;
    this.input = InputState.new({ placeholder: "Search titles, folders and messages" });
    this.input.on("change", (_e, cx) => { this.typedAt = Date.now(); cx.notify?.(); });
    cx?.timer?.every?.(1000, (cx) => this.tick(cx));
  }

  // Read only while the screen is shown, again each half minute, and at once when the scope changes.
  async tick(cx, force = false) {
    if (!historyOn()) return;
    this.searchDue(cx);
    if (this.loading) { this.again ||= force; return; }   // a choice made while reading: read again after it
    // "This folder" follows the shown workspace: another one is read at once.
    if (!force && this.scope === "folder" && this.loaded && thisFolder() !== this.folderRead && viewOnScreen("history") !== false) force = true;
    if (!force && (viewOnScreen("history") === false || !windowUp() || Date.now() - this.loaded < RELOAD_MS)) return;
    this.loading = true;
    try {
      if (!(await sidecar.hasCommand("history"))) { this.error = "Update the Flockbook helper to see the history."; return; }
      const folder = this.scope === "folder" ? thisFolder() : null;
      const r = await sidecar.history(folder);
      this.folderRead = folder;
      this.error = r.error ? r.error.message ?? "The history could not be read." : null;
      if (!r.error) this.sessions = r.lines.filter((l) => l.type === "session" && l.path);
      this.loaded = Date.now();
      if (await sidecar.hasCommand("glance")) {
        const g = await sidecar.glance();
        if (!g.error) this.open = openMap(g.lines);
      }
    } finally { this.loading = false; cx?.notify?.(); }
    if (this.again) { this.again = false; await this.tick(cx, true); }
  }

  // The typed words searched in the messages too, by the helper, once typing stops (SEARCH_MS).
  searchDue(cx, now = Date.now()) {
    const q = this.input.value().trim();
    if (!q || this.searching || now - this.typedAt < SEARCH_MS || this.foundFor(q)) return;
    cx?.spawn?.((cx) => this.search(cx, q));
  }
  async search(cx, q) {
    this.searching = true;
    try {
      const scope = this.scope, folder = scope === "folder" ? thisFolder() : null;
      const r = await sidecar.history(folder, 200, q);
      const sessions = r.error ? null : r.lines.filter((l) => l.type === "session" && l.path);
      // An older helper has no --query: its list has no `match`, and the titles alone are searched here.
      this.found = { query: q, scope, folder, sessions: sessions && sessions.every((l) => "match" in l) ? sessions : null };
    } finally { this.searching = false; cx?.notify?.(); }
  }

  // The search found is for this text, this scope and (with "This folder") the shown workspace's folder now.
  foundFor(q) {
    const f = this.found;
    return Boolean(f) && f.query === q && f.scope === this.scope && (this.scope !== "folder" || f.folder === thisFolder());
  }

  shown() {
    // A pick from the palette: taken once; the search and the folder choice are cleared so it is in the list.
    const pick = shared(KEY_PICK);
    if (pick) { setShared(KEY_PICK, null); this.picked = pick; this.input.set_value(""); this.scope = "all"; this.loaded = 0; }
    const q = this.input.value().trim();
    if (q && this.foundFor(q) && this.found.sessions) return this.found.sessions;
    return filtered(this.sessions, q);
  }
  // Back to the chat (Esc, or the button): a search typed is cleared first.
  back(cx) {
    if (this.input.value()) { this.input.set_value(""); cx?.notify?.(); return; }
    showScreen("chat");
  }
  current() { const list = this.shown(); return list.find((s) => s.path === this.picked) ?? list[0] ?? null; }

  // The picked conversation's messages, read once for each pick.
  async read(cx, s) {
    if (!s || this.preview?.path === s.path) return;
    this.preview = { path: s.path, turns: null, error: null, earlier: false };
    const r = await sidecar.historyShow(s.path);
    if (this.preview?.path !== s.path) return;
    this.preview = { path: s.path, error: r.error ? r.error.message ?? "The log could not be read." : null,
      turns: r.lines.filter((l) => l.type === "turn"), earlier: r.lines.find((l) => l.type === "shown")?.earlier === true };
    cx?.notify?.();
  }

  setScope(scope, cx) { if (scope === this.scope) return; this.scope = scope; cx?.spawn?.((cx) => this.tick(cx, true)); cx?.notify?.(); }

  list(t) {
    const cur = this.current(), groups = byDay(this.shown());
    const here = thisFolder();
    const count = (n) => (n === 1 ? "1 conversation" : `${n} conversations`);
    const seg = (key, label) => div().id(`hist-scope-${key}`).tooltip(key === "all" ? "Every folder on this computer" : here ? `Only ${shortFolder(here)}, the shown workspace's folder` : "The shown workspace has no folder").h(24).px(10).flex().items_center().rounded(6).text_size(12)
      .text_color(this.scope === key ? t.foreground : t.muted).when(this.scope === key, (el) => el.bg(t.selected))
      .when(this.scope !== key, (el) => el.hover((s) => s.text_color(t.foreground)))
      .on_click((_e, cx) => this.setScope(key, cx)).child(label);
    const row = (s) => v_flex().id(`hist-${s.agent}-${s.id}`).h(ROW_H).px(10).gap(2).justify_center().rounded(8).flex_none()
      .when(cur?.path === s.path, (el) => el.bg(t.selected))
      .when(cur?.path !== s.path, (el) => el.hover((x) => x.bg(t.hover)))
      .on_click((_e, cx) => { this.picked = s.path; cx.notify?.(); })
      .child(h_flex().gap(8).items_center()
        .child(div().flex_1().min_w(0).truncate().text_size(13).text_color(t.foreground).child(titleOf(s)))
        .child(div().flex_none().text_size(11).text_color(t.muted).child(timeOf(s.at))))
      .child(s.match
        ? div().id(`hist-match-${s.agent}-${s.id}`).truncate().text_size(11.5).text_color(t.foreground).child(`“${s.match}”`)
        : h_flex().gap(6).items_center()
          .when(Boolean(openTabOf(s, this.open)), (el) => el.child(div().id(`hist-open-${s.agent}-${s.id}`).flex_none().text_size(11).text_color(t.accent).child("Open")))
          .child(div().flex_1().min_w(0).truncate().text_size(11.5).text_color(t.muted).child(`${NAMES[s.agent] ?? s.agent} · ${shortFolder(s.cwd) || "no folder"}`)));
    return v_flex().id("hist-list").w(LIST_W).h_full().flex_none().border_r(1).border_color(t.border)
      .child(v_flex().px(12).pt(BAR_H).pb(8).gap(8).flex_none()
        .child(h_flex().items_center().gap(8)
          .child(div().id("hist-back").tooltip("Back to the chat (Esc, or ⌘⇧H again)").size(24).flex_none().flex().items_center().justify_center().rounded(6)
            .hover((x) => x.bg(t.hover)).on_click((_e, cx) => showScreen("chat")).child(svg(icon("chevron-left")).size(14).text_color(t.muted)))
          .child(div().flex_1().text_size(16).font_semibold().text_color(t.foreground).child("History"))
          .child(div().text_size(12).text_color(t.muted).child(this.searching ? "Searching messages…" : count(this.shown().length))))
        .child(h_flex().h(30).px(10).gap(8).items_center().rounded(8).bg(t.raised).border(1).border_color(t.border)
          .child(svg(icon("search")).size(13).flex_none().text_color(t.muted))
          .child(div().flex_1().min_w(0).child(Input.new(this.input).w_full().text_size(13).text_color(t.foreground))))
        .child(h_flex().gap(4).child(seg("all", "All folders")).child(seg("folder", "This folder"))))
      .child(v_flex().id("hist-rows").flex_1().min_h(0).px(8).pb(8).gap(1).overflow_y_scrollbar()
        .children(groups.flatMap((g) => [div().id(`hist-day-${g.day}`).px(10).pt(10).pb(4).flex_none().text_size(11).font_semibold().text_color(t.muted).child(g.day), ...g.items.map(row)]))
        .when(!groups.length, (el) => el.child(div().p(12).text_size(12.5).text_color(t.muted)
          .child(this.error ?? (this.loaded ? (this.sessions.length ? "Nothing matches." : this.scope === "folder" ? `No conversation ran in ${here ? shortFolder(here) : "this folder"}.` : "No Claude Code or Codex conversation was found on this computer.") : "Reading…")))));
  }

  detail(t, cx) {
    const s = this.current();
    if (!s) return div().id("hist-detail").flex_1();
    if (this.preview?.path !== s.path) cx?.spawn?.((cx) => this.read(cx, s));
    const p = this.preview?.path === s.path ? this.preview : null;
    const open = openTabOf(s, this.open);
    const where = shortFolder(s.cwd) || "the same folder";
    const button = (id, label, act, strong = false, tip = null) => div().id(id).when(Boolean(tip), (el) => el.tooltip(tip)).h(28).px(12).flex().items_center().rounded(7).text_size(12.5).flex_none()
      .text_color(strong ? t.background : t.foreground).bg(strong ? t.accent : t.chrome).border(1).border_color(strong ? t.accent : t.border)
      .hover((x) => x.opacity(0.85)).on_click((_e, cx) => act(cx)).child(label);
    const textWidth = Math.max(240, (this.width || 1100) - LIST_W - 48);
    const turn = (m, i) => v_flex().id(`hist-turn-${i}`).w_full().gap(3).py(8)
      .child(div().text_size(11).font_semibold().text_color(t.muted).child(m.role === "user" ? "You" : NAMES[s.agent] ?? s.agent))
      // The agent's reply as Markdown (headings, lists, code boxes, tables: the chat's own drawing); what you typed stays as typed.
      .child(m.role === "user"
        ? div().w_full().text_size(13.5).text_color(t.foreground).px(10).py(6).rounded(10).bg(t.raised).child(m.text ?? "")
        : div().w_full().text_color(t.foreground).child(markdownView(`hist-${String(s.id).slice(0, 8)}-${i}`, m.text ?? "", t, textWidth, PREVIEW_K)));
    return v_flex().id("hist-detail").flex_1().min_w(0).h_full()
      .child(v_flex().px(24).pt(BAR_H).pb(12).gap(6).flex_none().border_b(1).border_color(t.border)
        .child(div().truncate().text_size(16).font_semibold().text_color(t.foreground).child(titleOf(s)))
        .child(div().truncate().text_size(12).text_color(t.muted).child(`${NAMES[s.agent] ?? s.agent} · ${shortFolder(s.cwd) || "no folder"} · ${dayOf(s.at)} ${timeOf(s.at)}`))
        .child(h_flex().pt(4).gap(8).items_center()
          // Open in a tab now: go there. Resume would start a second agent writing the same conversation.
          .when(Boolean(open), (el) => el.child(button("hist-goto", `Go to tab “${open.name}”`, () => openTab(open.space, open.tab), true, "This conversation is open in that tab now")))
          .when(Boolean(s.resume) && !open, (el) => el.child(button("hist-resume", "Resume in a new tab", () => openIn(s, s.resume), true, `Opens a new tab in ${where} and runs: ${(s.resume ?? []).join(" ")}`)))
          .when(Boolean(s.fork), (el) => el.child(button("hist-fork", "Fork", () => openIn(s, s.fork), false, "A new conversation that starts from this one, in a new tab. This one stays as it is.")))
          .child(button("hist-copy", this.copied === s.id ? "Copied" : "Copy ID", (cx) => { cx.write_to_clipboard?.(s.id); this.copied = s.id; cx.notify?.(); notify({ title: "Conversation ID copied", level: "info", timeout: 1500 }); }, false, "Copies this conversation's id, to resume it yourself in a terminal with the agent's own command"))))
      .child(v_flex().id("hist-turns").flex_1().min_h(0).px(24).py(8).overflow_y_scrollbar()
        .when(Boolean(p?.earlier), (el) => el.child(div().py(6).text_size(12).text_color(t.muted).child("Earlier messages are not shown here. Resume the conversation to see it all.")))
        .children((p?.turns ?? []).map(turn))
        .when(Boolean(p) && !p.turns?.length, (el) => el.child(div().py(12).text_size(12.5).text_color(t.muted).child(p.error ?? (p.turns ? "No messages in this conversation." : "Reading…")))));
  }

  render(cx) {
    const t = theme();
    const off = !historyOn();
    return watchEdge(h_flex().id("history-screen").size_full().bg(t.background).on_size_change((size) => { noteWindowHeight(size, BAR_H); if (size?.width > 0) this.width = Math.round(size.width); })
      .on_key_down((e, cx) => { if (e?.key === "escape") { cx.stop_propagation?.(); this.back(cx); } }))
      .when(off, (el) => el.child(div().p(32).pt(BAR_H + 16).text_size(13).text_color(t.muted).child("History is off. To turn it on: Flockbook settings, History.")))
      .when(!off, (el) => el.child(this.list(t)).child(this.detail(t, cx)));
  }
}
