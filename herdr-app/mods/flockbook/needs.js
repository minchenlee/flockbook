// The "needs" view: the agents that wait for the owner on the left, the one picked on the right.
// ↑ ↓ choose, the card's keys (1-9, Enter) answer, Enter on an approval opens the chat.
// The right side shows what the picked agent waits for (an approval or a question card) and opens its chat.
import { div, svg, image } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import { theme } from "herdr";
import { needing, agentName, showAgent, icon, watchEdge, noteWindowHeight, viewOnScreen, windowUp } from "./state.js";
import { Cards } from "./cards.js";
import { startTop, BAR_H } from "./top.js";

const KEY_GUARD_MS = 500;

export class NeedsView {
  constructor(cx) {
    this.picked = null;
    this.at = 0;         // the picked one's place in the list: when it is answered, the next one takes its place
    this.since = 0;      // when the right side last changed to another agent (ms)
    this.focus = cx?.focus_handle?.() ?? null;
    this.cards = new Cards(cx);
    // Answered, the next agent comes in the same place. A key pressed right then was meant for the one before.
    this.cards.guard = (en) => Date.now() - Math.max(this.since, en.since ?? 0) < KEY_GUARD_MS;
    this.top = {}; startTop(cx, this.top, "needs");
    this.shown = null;   // the agent on the right, from the last render
    cx.timer.every(500, (cx) => this.tick(cx));
  }

  // The agent on the right: the picked one while it waits, else the one that took its place. It is picked then, so
  // another agent that starts to wait does not push it away under your hands.
  current(list = needing()) {
    let i = list.findIndex((a) => a.address === this.picked);
    if (i < 0) i = Math.min(this.at, list.length - 1);
    this.at = Math.max(0, i);
    this.picked = list[i]?.address ?? null;
    if (this.picked !== this.shown) { this.shown = this.picked; this.since = Date.now(); this.cards.shown = this.picked; this.moved = true; }
    return list[i] ?? null;
  }

  // Chosen by hand: the keys count at once.
  pick(address, cx) { this.picked = address; this.current(); this.since = 0; cx.notify(); }

  key(e, cx) {
    const m = e?.modifiers ?? {};
    if (m.platform || m.cmd || m.control || m.alt || m.shift) return false;
    const list = needing(), cur = this.current(list);
    if (!cur) return false;
    if (e.key === "up" || e.key === "down") {
      const to = list[list.indexOf(cur) + (e.key === "up" ? -1 : 1)];
      if (to) this.pick(to.address, cx);
      return true;
    }
    if (this.cards.key_down(e, cx, cur.address)) return true;
    if (e.key !== "enter" || this.cards.card(cur.address)?.kind === "question") return false;
    if (Date.now() - this.since >= KEY_GUARD_MS) showAgent(cur.address);
    return true;
  }

  tick(cx) {
    const cur = this.current();
    // Asked only while Needs you is on screen (state.js viewOnScreen); shown again, at once.
    const on = viewOnScreen("needs") !== false && windowUp(), back = on && this.on === false;
    this.on = on;
    // The keyboard comes here with the screen, and stays when the right side changes (its card may have had it).
    // Not in a layout that shows the chat beside it: you may be typing there.
    if ((back || (on && this.moved)) && viewOnScreen("chat") !== true) this.focus?.focus();
    this.moved = false;
    if (cur && on) cx.spawn((cx) => this.cards.poll(cx, cur.address, true, back));
  }

  // The top bar sits above the screens (layout block "top"), so presses here never move the window.
  render(cx) {
    const t = theme();
    const root = v_flex().id("needs-screen").relative().size_full().bg(t.background).on_size_change((size) => noteWindowHeight(size, BAR_H))
      .child(div().size_full().child(this.content(t)))
      .on_key_down((e, cx) => { if (this.key(e, cx)) cx.stop_propagation?.(); });
    if (this.focus) root.track_focus(this.focus);
    return root;
  }

  content(t) {
    const list = needing();
    if (!list.length) {
      return v_flex().size_full().items_center().justify_center().gap(8).text_color(t.muted)
        .child(svg(icon("check")).size(28).text_color(t.done))
        .child(div().text_size(17).font_semibold().text_color(t.foreground).child("All clear"))
        .child(div().text_size(13).child("No agent waits for you."));
    }
    const cur = this.current(list);
    const item = (a) => {
      const on = a.address === cur.address;
      const p = a.program;
      return h_flex().id(`need-${a.address}`).h(52).px(12).gap(10).items_center().rounded(8)
        .bg(on ? t.selected : t.background).hover((s) => s.bg(on ? t.selected : t.hover))
        .on_click((_e, cx) => this.pick(a.address, cx))
        .when(Boolean(p?.icon), (el) => el.child(p.tint ? svg(p.icon).size(18).text_color(t.muted) : image(p.icon).size(18)))
        .child(v_flex().flex_1().min_w(0)
          .child(div().truncate().text_size(13.5).text_color(t.foreground).child(agentName(a)))
          .child(div().truncate().text_size(11.5).text_color(t.muted).child(`${a.space_name} · waits for you`)))
        .child(div().size(8).flex_none().rounded(4).bg(t.blocked));
    };
    // Both columns start at the top (h_flex centres its children by default).
    return watchEdge(h_flex().id("needs-root").size_full().min_h(0).items_start())
      .child(v_flex().id("needs-list").w(340).flex_none().h_full().p(10).gap(2).border_r(1).border_color(t.border)
        .overflow_y_scrollbar()
        .child(div().px(4).pb(6).text_size(15).font_semibold().text_color(t.foreground).child(`Needs you · ${list.length}`))
        .children(list.map(item))
        .child(div().id("needs-keys").px(4).pt(8).text_size(11.5).text_color(t.dim).child("↑↓ choose · 1-9 answer · Enter sends it or opens the chat")))
      .child(v_flex().id("needs-detail").flex_1().min_w(0).h_full().overflow_y_scrollbar().p(24).gap(12)
        .child(div().text_size(18).font_semibold().text_color(t.foreground).child(agentName(cur)))
        .child(div().text_size(13).text_color(t.muted).child(cur.title || `${cur.space_name} · ${cur.tab_name}`))
        .child(this.cards.view(cur.address, t, "needs-card") ?? div().text_size(13).text_color(t.muted)
          .child(this.cards.byAgent.get(cur.address)?.read ? "It waits for you in its terminal. Open the chat to see why." : "Reading what it waits for…"))
        .child(div().id("needs-open").self_start().px(14).h(32).flex().items_center().rounded(8).text_size(13)
          .bg(t.accent).text_color(t.background).hover((s) => s.opacity(0.9))
          .on_click(() => showAgent(cur.address)).child("Open chat")));
  }
}
