// The "needs" view: the agents that wait for the owner on the left, the one picked on the right.
// The right side shows what the picked agent waits for (an approval or a question card) and opens its chat.
import { div, svg, image } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import { theme, spaces } from "herdr";
import { needing, agentName, showAgent, watchEdge, noteWindowHeight, viewOnScreen, windowUp } from "./state.js";
import { Cards } from "./cards.js";
import { startTop, BAR_H } from "./top.js";
import { ago } from "./overview.js";
import { button, countBadge, emptyScreen, fill } from "./ui.js";

export class NeedsView {
  constructor(cx) {
    this.picked = null;
    this.cards = new Cards(cx);
    this.top = {}; startTop(cx, this.top, "needs");
    this.shown = null;   // the agent on the right, from the last render
    cx.timer.every(500, (cx) => this.tick(cx));
  }

  tick(cx) {
    const list = needing();
    const cur = list.find((a) => a.address === this.picked) ?? list[0] ?? null;
    this.shown = cur?.address ?? null;
    // Asked only while Needs you is on screen (state.js viewOnScreen); shown again, at once.
    const on = viewOnScreen("needs") !== false && windowUp(), back = on && this.on === false;
    this.on = on;
    if (cur && on) cx.spawn((cx) => this.cards.poll(cx, cur.address, true, back));
  }

  // The top bar sits above the screens (layout block "top"), so presses here never move the window.
  render(cx) {
    const t = theme();
    return v_flex().id("needs-screen").relative().size_full().bg(t.background).on_size_change((size) => noteWindowHeight(size, BAR_H))
      .child(div().size_full().child(this.content(t)));
  }

  content(t) {
    const list = needing();
    if (!list.length) {
      return emptyScreen(t, { name: "check", color: t.done, title: "All clear", line: "No agent waits for you." });
    }
    const cur = list.find((a) => a.address === this.picked) ?? list[0];
    // Since when it waits: the tab's last change of state.
    const since = (a) => ago(spaces().flatMap((s) => s.tabs ?? []).find((x) => x.id === a.tab)?.changed_at);
    const face = (a, size) => {
      const p = a.program;
      return div().size(size).flex_none().rounded(Math.round(size * 0.28)).flex().items_center().justify_center().bg(fill(t, 2))
        .when(Boolean(p?.icon), (el) => el.child(p.tint ? svg(p.icon).size(Math.round(size * 0.55)).text_color(t.muted) : image(p.icon).size(Math.round(size * 0.55))));
    };
    const item = (a) => {
      const on = a.address === cur.address;
      return h_flex().id(`need-${a.address}`).h(54).px(10).gap(10).items_center().rounded(10)
        .when(on, (el) => el.bg(t.selected)).when(!on, (el) => el.hover((s) => s.bg(t.hover)))
        .on_click((_e, cx) => { this.picked = a.address; cx.notify(); })
        .child(face(a, 32))
        .child(v_flex().flex_1().min_w(0)
          .child(div().truncate().text_size(13.5).font_weight(500).text_color(t.foreground).child(agentName(a)))
          .child(div().truncate().text_size(12).text_color(t.muted).child(a.space_name)))
        .child(div().flex_none().text_size(11.5).text_color(t.muted).child(since(a)));
    };
    const card = this.cards.view(cur.address, t, "needs-card");
    const where = [cur.space_name, cur.program?.name].filter((x, i, l) => x && x !== agentName(cur) && l.indexOf(x) === i).join(" · ");
    // Both columns start at the top (h_flex centres its children by default).
    return watchEdge(h_flex().id("needs-root").size_full().min_h(0).items_start())
      .child(v_flex().id("needs-list").w(300).flex_none().h_full().px(10).pt(14).pb(10).gap(2).border_r(1).border_color(t.border)
        .overflow_y_scrollbar()
        .child(h_flex().px(10).pb(10).gap(8).items_center()
          .child(div().text_size(17).font_semibold().text_color(t.foreground).child("Needs you"))
          .child(countBadge(t, list.length)))
        .children(list.map(item)))
      .child(v_flex().id("needs-detail").flex_1().min_w(0).h_full().overflow_y_scrollbar().px(32).pt(20).pb(32).items_center()
        .child(v_flex().w_full().max_w(720).gap(18)
          .child(h_flex().gap(14).items_center()
            .child(face(cur, 44))
            .child(v_flex().flex_1().min_w(0)
              .child(div().truncate().text_size(20).font_semibold().text_color(t.foreground).child(agentName(cur)))
              .child(div().truncate().text_size(13).text_color(t.muted).child(cur.title || where)))
            // The card has the one accent button; without a card, this is what to do.
            .child(button(t, "needs-open", "Open chat", () => showAgent(cur.address), { kind: card ? "plain" : "primary" })))
          .child(card ?? div().text_size(13).text_color(t.muted)
            .child(this.cards.byAgent.get(cur.address)?.read ? "It waits for you in its terminal. Open the chat to see why." : "Reading what it waits for…"))));
  }
}
