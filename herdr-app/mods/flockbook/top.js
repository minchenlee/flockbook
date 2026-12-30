// The "top" view: the sidebar button, a capsule with one tab per tab of the shown space, a capsule
// with "+" and the terminal button.
import { div, svg, image } from "gpui-kit";
import { h_flex } from "gpui-base";
import { theme, layout, window, settings, openOverlay, run, setAgentOrder, nextCommand, shared, setShared } from "herdr";
import { openMenu, tabItems } from "./menu.js";
import { agentName, currentAgent, spaceAgents, spaceTabs, activeTab, currentTerminal, tabLabel, screenFor, showTab, closeTab, openTerminal, showNeeds, icon, tabAgents, shownScreen,
  FADE, sidebarShown, toggleSidebar, loadSidebar, showScreen, showOverview, showSettings, togglePalette, showHistory, watchEdge, KEY_FIND, KEY_STOP, viewOnScreen, windowUp, goNext, waitingElsewhere, noteTab } from "./state.js";
import { loadConfig, pollUpdate, updateDot, stepTextSize } from "./config.js";
import { fill, statusMark, on as onColor } from "./ui.js";
import { dragger, dropPlace } from "./drag.js";
import { toggleResources, pollResources, panelOpen, badgeFor, KEY_ON, KEY_WIN_W, KEY_SIDE_W } from "./resources.js";
import { hasCommand } from "./sidecar.js";
import { keepSeen } from "./seen.js";
import { pollQuota, quotaMark, QUOTA_MS } from "./quota.js";

function find(node, id) {
  if (node?.id === id) return node;
  for (const c of node?.children ?? []) { const f = find(c, id); if (f) return f; }
  return null;
}

// The status mark at the start of a tab (ui.js).
export { statusMark };

const SYNC_MS = 300;

// Room left of the bar for the macOS window buttons (no title bar), else a plain margin.
export function lightsRoom() {
  const root = layout(), w = window();
  return w?.platform === "macos" && w.titlebar === "none" && !w.fullscreen && root?.traffic_lights
    ? (root.traffic_lights[0] + 60) / (settings().zoom ?? 1) : 12;
}

export const BAR_H = 56;

// The tab being dragged (drag.js): one at a time, so every copy of the bar draws from it.
const drag = dragger("x");
export { dropPlace };

const KEY_CMD = "flockbook.command";   // the last key command and when, so two copies don't both act

// Keys bound to "flockbook.<command>" in keys.json.
export function command(c) {
  const tabs = spaceTabs(), tab = activeTab(), i = tabs.findIndex((x) => x.id === tab?.id);
  if (c === "terminal") return openTerminal(currentTerminal());
  if (c === "needs") return showNeeds();
  if (c === "next") return goNext();
  if (c === "stop") return setShared(KEY_STOP, { address: currentAgent()?.address ?? null, at: Date.now() });
  if (c === "sidebar") return toggleSidebar();
  if (c === "overview") return showOverview();
  if (c === "settings") return showSettings();
  if (c === "palette") return togglePalette();
  if (c === "history") return showHistory();
  if (c === "resources") {
    if (shared(KEY_ON) === true) return toggleResources();
    // No bar has asked the helper (a layout without one), or it could not say: ask it now.
    return hasCommand("resources").then((on) => { if (on) { setShared(KEY_ON, true); toggleResources(); } });
  }
  if (c === "find" || c === "find-next" || c === "find-prev") return setShared(KEY_FIND, { c, at: Date.now() });
  if (c === "text-smaller" || c === "text-larger" || c === "text-default") return stepTextSize(c);
  if ((c === "move-left" || c === "move-right") && i >= 0) {
    const to = i + (c === "move-left" ? -1 : 1);
    if (to >= 0 && to < tabs.length) run("tab.move", { id: tab.id, index: tabs[to].index });
  }
}

// Each screen (chat, Needs you, Overview, the tab's terminals) draws the bar, so each runs its
// work: the key commands, the screen sync, the saved sidebar state. Should the app hand one key
// to every copy, the first acts and the others see it in KEY_CMD and skip it.
export function startTop(cx, owner, view) {
  // Herdr builds a screen when it is first opened. Needs you, Overview and History are opened by hand: they start
  // from the tab as it is, else their first look at it would go straight back to the chat.
  owner.seen = ["needs", "overview", "history"].includes(view) ? tabScreen() : undefined;
  cx?.timer?.every(SYNC_MS, () => syncScreen(owner));
  // The green check of the chat on screen goes (seen.js).
  cx?.timer?.every(SYNC_MS, (cx) => cx.spawn(() => keepSeen()));
  cx?.spawn?.(async (cx) => {
    for (;;) {
      const c = await nextCommand();
      const last = shared(KEY_CMD), at = Date.now();
      if (last && last.c === c && at - last.at < 150) continue;
      setShared(KEY_CMD, { c, at });
      command(c); cx.notify();
    }
  });
  cx?.spawn?.(async (cx) => { await loadSidebar(); cx.notify(); });
  // The settings file, read again each minute (someone may edit it), and the update check (pollUpdate
  // asks the helper at most once an hour).
  const settings = async (cx) => { await loadConfig(); await pollUpdate(); cx.notify(); };
  cx?.spawn?.(settings);
  cx?.timer?.every(60_000, (cx) => cx.spawn(settings));
  // The Resources badge: asked at most every few seconds over all copies (resources.js), by the bar (the
  // "top" view) alone and while it is on screen (state.js viewOnScreen). The screens under it draw no badge,
  // and another layout can hold them without the bar.
  if (view !== "top") return;
  const badge = (cx) => { if (viewOnScreen("top") !== false && windowUp()) cx?.spawn?.((cx) => pollResources(cx)); };
  badge(cx);
  cx?.timer?.every(SYNC_MS * 10, badge);
  // The quota left (quota.js), by the bar alone too and while it is on screen: asked at most once a minute.
  const quota = (cx) => { if (viewOnScreen("top") !== false && windowUp()) cx?.spawn?.((cx) => pollQuota(cx)); };
  quota(cx);
  cx?.timer?.every(QUOTA_MS / 4, quota);
}

const tabScreen = () => { const tab = activeTab(); return tab ? `${tab.id}:${screenFor(tab)}` : null; };
// Keeps the screen right for the shown tab: the chat for an agent, the tab's terminals for a
// shell. It acts only when the tab changes or an agent starts or stops in it, so a choice
// made by hand (Needs you, the tab's terminals) stays until then.
export function syncScreen(owner) {
  const tab = activeTab(), now = tabScreen();
  noteTab(tab?.id);
  if (now === owner.seen) return;
  owner.seen = now;
  if (!tab) return;
  // layout() is the file, not the live tree, so the shown screen is unknown: select it outright.
  showScreen(screenFor(tab));
}

// The bar: the sidebar button, the tab capsule, the tools capsule. `over`: drawn over a screen's
// content, so only the capsules and buttons have a background and the rest shows what scrolls
// under it.
export function topBar(t, over = false) {
  setAgentOrder(spaceAgents().map((a) => a.address));
  const tabs = spaceTabs();
  const cur = currentTerminal();
  const side = sidebarShown();
  // While the sidebar is hidden, the sidebar button sits right of the window buttons; while it
  // shows, the button is in the sidebar (side.js) and the bar starts at its edge.
  const left = side ? 12 : lightsRoom();
  const stop = (_e, cx) => cx.stop_propagation();
  const button = (id, child, action, size = 28, tip = null) => div().id(id).when(Boolean(tip), (el) => el.tooltip(tip)).size(size).flex_none().flex().items_center().justify_center().rounded(size / 2)
    .text_color(t.muted).hover((s) => s.bg(t.hover).text_color(t.foreground))
    .on_mouse_down("left", stop).on_click(action).child(child);
  const capsule = (id) => h_flex().id(id).h(38).px(4).gap(2).items_center().flex_none().rounded(19)
    .bg(t.chrome).border(1).border_color(t.border).shadow_sm();

  const dragging = drag.shown;
  const lineOn = dragging && dropPlace(tabs, dragging) >= 0 ? dragging.target : null;

  const pill = (tab) => {
    const on = tab.active;
    const line = lineOn?.id === tab.id ? lineOn : null;
    return h_flex().id(`tab-${tab.id}`).relative().h(30).pl(13).pr(on ? 6 : 14).gap(8).items_center().flex_none().rounded(15).text_size(13)
      .text_color(on ? t.foreground : t.muted)
      // The selected fill fades in and out instead of jumping between tabs.
      .child(div().id(`fill-${tab.id}`).absolute().inset_0().rounded(15).bg(t.selected).opacity(on ? 1 : 0).transition("opacity", FADE))
      .when(on, (el) => el.font_weight(600))
      .when(!on, (el) => el.hover((s) => s.bg(t.hover).text_color(t.foreground)))
      .when(dragging?.id === tab.id, (el) => el.opacity(0.45))
      .on_mouse_down("left", (e, cx) => { cx.stop_propagation?.(); drag.press(tab.id, e); })
      .on_mouse_move((e, cx) => { if (drag.over(tab.id, e)) cx.notify?.(); })
      // The release after a drag is not a click.
      .on_click(() => { if (!drag.shown) showTab(tab); })
      .on_mouse_down("right", (_e, cx) => {
        cx.stop_propagation?.();
        const shown = drag.shown;
        drag.cancel(cx);
        if (shown) return;
        openMenu(tabItems(tab, { agent: tabAgents(tab.id)[0] ?? null, list: tabs })); })
      .when(Boolean(line), (el) => el.child(div().id("drop-line").absolute().top(2).bottom(2).w(3).rounded(2).bg(t.accent)
        .when(line.after, (l) => l.right(-3.5)).when(!line.after, (l) => l.left(-3.5))))
      .child(statusMark(tab.status, t))
      .child(div().max_w(170).truncate().child(tabLabel(tab)))
      .when(on, (el) => el.child(div().id(`close-${tab.id}`).size(18).flex_none().flex().items_center().justify_center().rounded(9)
        .text_color(t.muted).hover((s) => s.bg(t.hover).text_color(t.foreground))
        .on_mouse_down("left", stop)
        .on_click((_e, cx) => { cx.stop_propagation(); closeTab(tab.id); }).child(svg(icon("close")).size(11))));
  };

  const strip = capsule("tabs").min_w(0).flex_shrink(1)
    .on_hover((inside, cx) => { if (!inside) drag.cancel(cx); })
    .on_mouse_down_out((_e, cx) => drag.cancel(cx))
    // On the whole capsule, not the pills' row: a release on its padding ends the press too.
    .on_mouse_up("left", (_e, cx) => {
      const d = drag.release(cx);
      if (!d) return;
      const to = dropPlace(tabs, d);
      if (to >= 0) run("tab.move", { id: d.id, index: tabs[to].index });
    })
    .child(tabs.length ? h_flex().id("tab-scroll").min_w(0).gap(4).items_center().overflow_x_scroll()
      .when(Boolean(dragging), (el) => el.cursor_grabbing())
      .children(tabs.map(pill))
      : div().px(12).text_size(12.5).text_color(t.muted).child("No tabs in this space"));
  const mark = quotaMark(t, cur);
  const waiting = waitingElsewhere();
  const tools = capsule("tools").px(5).gap(4)
    .when(waiting.length > 0 && shownScreen() !== "needs", (el) => el.child(waitingButton(t, waiting, stop)))
    .child(button("new", svg(icon("plus")).size(15), () => openOverlay({ mod: "new-menu", kind: "popup", width: 250, height: 512 }), 30, "New tab (⌘T)"))
    .when(Boolean(cur), (el) => el.child(button("terminal", svg(icon("terminal")).size(16), () => openTerminal(cur), 30, "Agent's terminal (⌃`)")))
    .when(shared(KEY_ON) === true && Boolean(cur), (el) => el.child(resourcesButton(t, cur, button)))
    // What is left of the shown agent's quota (quota.js): two rings, only with a reading and the setting on.
    .when(Boolean(mark), (el) => el.child(mark));

  // The right padding matches the left, so the capsules stay centred. The sidebar button gets a
  // round backing when drawn over content, like the capsules.
  return watchEdge(h_flex().id("top-root").w_full().h(BAR_H).min_w(0))
    // The window's width, for where the Resources window opens (window() has no size).
    .on_size_change((size) => { const w = Math.round(size?.width ?? 0); if (w > 0 && shared(KEY_WIN_W) !== w) setShared(KEY_WIN_W, w); })
    .pl(left).pr(left + (side ? 0 : 36)).gap(8).items_center()
    .when(!over, (el) => el.bg(t.background))
    // A newer Flockbook while the sidebar is hidden: a small dot on its button, until it opens or Not now.
    .when(!side, (el) => el.child(button("sidebar", svg(icon("sidebar")).size(16), () => toggleSidebar(), 28, "Sidebar (⌘B)")
      .relative().when(updateDot(), (b) => b.child(div().id("update-dot").absolute().top(4).right(4).size(7).rounded(4).bg(t.accent)))
      .when(over, (b) => b.bg(t.chrome).border(1).border_color(t.border))))
    .child(h_flex().flex_1().min_w(0).justify_center().gap(10).child(strip).child(tools));
}

// Agents that wait in any workspace, but not the one on screen: how many, and a click (or ⌘J) goes to the next.
// The tabs beside it are only this workspace's, so without it a wait elsewhere is out of sight.
function waitingButton(t, waiting, stop) {
  const who = waiting.length === 1 ? `${agentName(waiting[0])} · ${waiting[0].space_name} waits for you` : `${waiting.length} agents wait for you`;
  return h_flex().id("waiting").tooltip(`${who} (⌘J)`).h(28).px(10).gap(6).items_center().flex_none().rounded(14).text_size(12.5).font_weight(500)
    .text_color(t.foreground).hover((s) => s.bg(fill(t, 2)))
    .on_mouse_down("left", stop).on_click(() => goNext())
    .child(statusMark("blocked", t))
    .child(`${waiting.length} waiting`);
}

// The Resources button: accent while its window is open; a badge with the count of newer ones.
function resourcesButton(t, cur, button) {
  const on = panelOpen(), n = badgeFor(cur.address);
  return button("resources", svg(icon("link")).size(15), () => toggleResources(), 30, "Resources (⌘⇧R)").relative()
    .when(on, (b) => b.bg(t.selected).text_color(t.accent))
    .when(n > 0, (b) => b.child(div().id("resources-badge").absolute().top(2).right(1).min_w(15).h(15).px(3).rounded(8).flex().items_center().justify_center()
      .bg(t.accent).text_color(onColor(t.accent, t)).text_size(9.5).font_weight(600).child(n > 99 ? "99+" : String(n))));
}

// Puts the bar over a screen's content (absolute, at the top).
export const overBar = (t) => div().id("over-bar").absolute().top(0).left(0).right(0).h(BAR_H).child(topBar(t, true));

export class TopView {
  constructor(cx) { startTop(cx, this, "top"); }
  sync() { syncScreen(this); }
  command(c) { command(c); }
  render(_cx) { return topBar(theme()); }
}
