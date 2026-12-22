// The "overview" view: every tab of every space as a card, grouped by status or by space.
import { div } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import { theme, spaces, shared, setShared } from "herdr";
import { tabLabel, tabAgents, agentName, openTab, watchEdge, noteWindowHeight } from "./state.js";
import { openMenu, tabItems } from "./menu.js";
import { startTop, BAR_H } from "./top.js";
import { statusMark, segments, segment, fill, alpha, emptyScreen, monogramChip } from "./ui.js";
import { monogram } from "./side.js";
import { quotaRow } from "./quota.js";

export const KEY_GROUP = "flockbook.overview.group";   // "status" | "space"
const CARD_MIN = 300, GAP = 12, MAX_W = 1220;

export function greeting(hour) {
  return hour < 5 ? "Good evening" : hour < 12 ? "Good morning" : hour < 18 ? "Good afternoon" : "Good evening";
}

// "now", "13m", "5h", "2d" since `ms`; "" when unknown.
export function ago(ms, now = Date.now()) {
  if (!ms) return "";
  const m = Math.floor((now - ms) / 60000);
  if (m < 1) return "now";
  if (m < 60) return `${m}m`;
  const h = Math.floor(m / 60);
  return h < 24 ? `${h}h` : `${Math.floor(h / 24)}d`;
}

// How long a tab is in its state.
const whenOf = (tab) => ago(tab.status === "working" ? tab.working_since ?? tab.changed_at : tab.changed_at);

// Every tab that is not put away, with its space.
export function allTabs() {
  return spaces().flatMap((s) => (s.tabs ?? []).filter((t) => !t.settled).map((tab) => ({ space: s, tab })));
}

const STATUS_GROUPS = [
  ["Needs you", (st) => st === "blocked"],
  ["Working", (st) => st === "working"],
  ["Done", (st) => st === "done"],
  ["Resting", (st) => st !== "blocked" && st !== "working" && st !== "done"],
];

// The sections to show: [{ title, items }], empty ones left out.
export function groups(items, by) {
  if (by === "space") {
    const out = new Map();
    for (const it of items) {
      if (!out.has(it.space.id)) out.set(it.space.id, { title: it.space.name, items: [] });
      out.get(it.space.id).items.push(it);
    }
    return [...out.values()];
  }
  return STATUS_GROUPS.map(([title, test]) => ({ title, items: items.filter((it) => test(it.tab.status)) }))
    .filter((g) => g.items.length);
}

export class OverviewView {
  constructor(cx) {
    this.width = 900;
    this.top = {}; startTop(cx, this.top, "overview");
    // The "13m" labels age; redraw twice a minute.
    cx?.timer?.every?.(30000, (cx) => cx.notify());
  }

  // What a card or a row does: a click opens the tab, a right-click its menu.
  acts(el, { space, tab }, a) {
    return el.on_click(() => openTab(space.id, tab))
      .on_mouse_down("right", (_e, cx) => { cx.stop_propagation(); openMenu(tabItems(tab, { agent: a ?? null, spaceId: space.id, list: (space.tabs ?? []).filter((x) => !x.settled) })); });
  }

  // A tab that waits or works: a card, the ones that wait with an orange line around them.
  card(it, t, w) {
    const { space, tab } = it, a = tabAgents(tab.id)[0], blocked = tab.status === "blocked";
    const sub = [space.name, a ? agentName(a) : null].filter(Boolean).filter((x, i, l) => l.indexOf(x) === i && x !== tabLabel(tab)).join(" · ");
    return this.acts(h_flex().id(`ov-${tab.id}`).w(w).h(62).px(14).gap(12).items_center().flex_none().rounded(12)
      .bg(t.raised).border(1).border_color(blocked ? alpha(t.blocked, 0.55) : t.border).hover((s) => s.bg(t.hover)), it, a)
      .child(statusMark(tab.status, t, 16))
      .child(v_flex().flex_1().min_w(0)
        .child(div().truncate().text_size(13.5).font_semibold().text_color(t.foreground).child(tabLabel(tab)))
        .child(div().truncate().text_size(12).text_color(t.muted).child(sub || " ")))
      .child(div().flex_none().self_start().pt(11).text_size(11.5).text_color(t.muted).child(whenOf(tab)));
  }

  // A tab that is done or rests, and every tab by workspace: one quiet line. `bySpace`: the heading names the
  // workspace already, so the line says the state instead.
  line(it, t, w, bySpace) {
    const { space, tab } = it, a = tabAgents(tab.id)[0], blocked = tab.status === "blocked";
    const live = blocked || tab.status === "working";
    const side = bySpace ? (blocked ? "Needs you" : live ? "Working" : "") : space.name;
    return this.acts(h_flex().id(`ov-${tab.id}`).w(w).h(40).px(12).gap(10).items_center().flex_none().rounded(10)
      .bg(fill(t, 1)).when(blocked, (el) => el.border(1).border_color(alpha(t.blocked, 0.55))).hover((s) => s.bg(fill(t, 2))), it, a)
      .child(statusMark(tab.status, t))
      .child(div().flex_1().min_w(0).truncate().text_size(13).when(live, (el) => el.font_weight(500)).text_color(t.foreground).child(tabLabel(tab)))
      .when(Boolean(side), (el) => el.child(div().flex_none().max_w(110).truncate().text_size(12).text_color(t.muted).child(side)))
      .child(div().flex_none().min_w(26).text_right().text_size(11.5).text_color(t.muted).child(whenOf(tab)));
  }

  segmented(t, by) {
    const opt = (key, label) => segment(t, by === key).id(`group-${key}`)
      .on_click((_e, cx) => { setShared(KEY_GROUP, key); cx.notify(); }).child(label);
    return h_flex().gap(10).items_center()
      .child(div().text_size(12.5).text_color(t.muted).child("Group by"))
      .child(segments(t).child(opt("status", "Status")).child(opt("space", "Workspace")));
  }

  render(_cx) {
    const t = theme();
    const by = shared(KEY_GROUP) ?? "status";
    const items = allTabs();
    const working = items.filter((it) => it.tab.status === "working").length;
    const waiting = items.filter((it) => it.tab.status === "blocked").length;
    const inner = Math.min(MAX_W, this.width - 64);
    const cols = Math.max(1, Math.min(3, Math.floor((inner + GAP) / (CARD_MIN + GAP))));
    const w = Math.floor((inner - GAP * (cols - 1)) / cols), lineW = Math.floor((inner - 8 * (cols - 1)) / cols);

    const cards = (g) => by !== "space" && ["blocked", "working"].includes(g.items[0].tab.status);
    const section = (g) => v_flex().gap(10)
      .child(h_flex().gap(8).items_center()
        .when(by === "space", (el) => el.child(monogramChip(t, monogram(g.title))))
        .child(div().text_size(13.5).font_semibold().text_color(t.foreground).child(g.title))
        .child(div().text_size(12.5).text_color(t.muted).child(String(g.items.length))))
      .child(h_flex().flex_wrap().gap(cards(g) ? GAP : 8).children(g.items.map((it) => (cards(g) ? this.card(it, t, w) : this.line(it, t, lineW, by === "space")))));

    const quota = quotaRow(t);
    const body = v_flex().w(inner).gap(28).pt(20).pb(48)
      .child(h_flex().items_start()
        .child(v_flex().flex_1().gap(2)
          .child(div().text_size(26).font_weight(700).text_color(t.foreground).child(greeting(new Date().getHours())))
          .child(div().text_size(13.5).text_color(t.muted)
            .child(`${items.length} ${items.length === 1 ? "tab" : "tabs"} · ${working} working · ${waiting} ${waiting === 1 ? "needs" : "need"} you`)))
        .child(this.segmented(t, by)))
      // What is left of each account's quota (quota.js): rings on the left, numbers on the right.
      .when(Boolean(quota), (el) => el.child(quota))
      .children(items.length ? groups(items, by).map(section)
        : [div().w_full().h(320).child(emptyScreen(t, { name: "grid", title: "No tabs yet", line: "Start one with + in the top bar." }))]);

    return watchEdge(v_flex().id("overview").size_full().bg(t.background))
      .on_size_change((size, cx) => { noteWindowHeight(size, BAR_H); if (Math.abs(size.width - this.width) >= 1) { this.width = size.width; cx.notify(); } })
      .relative()
      .child(v_flex().id("overview-scroll").size_full().items_center().overflow_y_scrollbar().child(body));
  }
}
