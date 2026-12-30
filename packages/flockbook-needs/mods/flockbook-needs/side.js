// The "side" view: New tab, Needs you, Overview, the spaces with a status mark per tab, the update line,
// Flockbook (its own settings) and Settings.
import { div, svg } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import { agents, terminals, theme, spaces, run, openOverlay, closeOverlay, props, shared, setShared } from "herdr";
import { KEY_SIDE_W } from "./resources.js";
import { openMenu, spaceItems } from "./menu.js";
import { agentName, currentAgent, showAgent, needing, showNeeds, showOverview, showHistory, showSettings, shownScreen, icon, showSpace, toggleSidebar, sidebarShown, peekClosed, PEEK_W, PEEK_GAP, SPRING } from "./state.js";
import { lightsRoom, BAR_H } from "./top.js";
import { statusMark, countBadge, monogramChip, workspaceInk, sectionLabel } from "./ui.js";
import { updateLine } from "./settings.js";
import { updateSeen, setting } from "./config.js";
import { dragger, dropPlace } from "./drag.js";

// The workspace being dragged up or down (drag.js): one at a time, so the docked and the floating
// sidebar draw from the same one.
const drag = dragger("y");

const EXPANDED = "flockbook.expandedSpaces";

// The agent a tab's name is for: its first one that no other agent started. Tab id -> { address, alone }.
function tabLeads(all, byAddress) {
  const started = (address) => Boolean(byAddress.get(address)?.parent), leads = new Map();
  for (const a of all) {
    const was = leads.get(a.tab);
    leads.set(a.tab, { address: !was || (started(was.address) && !started(a.address)) ? a.address : was.address, alone: !was });
  }
  return leads;
}

// A live helper need not have a pane. Once kept as a tab it appears in both lists.
function agentTree(all, live) {
  const listed = new Map(all.map(a => [a.address, a]));
  const byAddress = new Map(live.map(k => [k.address, k]));
  const children = new Map(), leads = tabLeads(all, byAddress);
  for (const k of live) {
    if (!k.parent || k.state !== "live") continue;
    if (!children.has(k.parent)) children.set(k.parent, []);
    children.get(k.parent).push(k);
  }
  return (members, spaceId) => {
    const rows = [], seen = new Set();
    const visit = (address, depth) => {
      if (seen.has(address)) return;
      if (listed.has(address) && listed.get(address).space !== spaceId) return;
      seen.add(address);
      const a = listed.get(address), k = byAddress.get(address);
      const tab = a?.tab_name && !/^(?:tb)?\d+$/.test(a.tab_name) && a.tab_name !== a.program?.name ? a.tab_name : null;
      // "Rename…" names the tab, and a terminal keeps the name it was started with for as long as it runs: the tab's
      // name comes first for the agent it is for. In a split tab a name given to the pane says more.
      const lead = leads.get(a?.tab), renamed = lead?.address === address && (lead.alone || !a.pane_name) ? tab : null;
      const name = renamed || a?.pane_name || k?.name || tab || a?.title || k?.template || agentName(a) || k?.program?.name || address;
      const status = a?.status ?? (k?.status === "error" ? "blocked" : k?.status);
      rows.push({ address, depth, name, status, pane: !!a });
      for (const child of children.get(address) ?? []) visit(child.address, depth + 1);
    };
    // Prefer the parent even when a kept child appears first in tab order.
    for (const a of members) if (!byAddress.get(a.address)?.parent) visit(a.address, 0);
    for (const a of members) visit(a.address, 0);
    const names = new Set(), repeated = new Set();
    for (const { name } of rows) {
      if (names.has(name)) repeated.add(name);
      names.add(name);
    }
    for (const row of rows) if (repeated.has(row.name)) row.name += " · " + row.address;
    return rows;
  };
}

// Status marks for a space's tabs, in their order: all of them up to 5, else the 3 that matter most (needs you,
// working, done, then idle) and "+N", so a tab that waits is never behind the "+N".
const URGENCY = { blocked: 3, working: 2, done: 1 };
export function tabMarks(tabs) {
  const live = tabs.filter((t) => t.status);
  if (live.length <= 5) return { shown: live, more: 0 };
  const keep = new Set(live.map((_t, i) => i).sort((a, b) => (URGENCY[live[b].status] ?? 0) - (URGENCY[live[a].status] ?? 0) || a - b).slice(0, 3));
  return { shown: live.filter((_t, i) => keep.has(i)), more: live.length - 3 };
}

// The two letters of a space's monogram, as the Mac app (WorkspaceMonogram) and the phone page (web/src/monogram.ts) make them:
// "[ME] Meadow · Migration" -> "MM", "OpenAtlas" -> "OA", "Brandon's Brain" -> "BB".
export function monogram(name) {
  const raw = String(name || "?");
  const s = (raw.replace(/^\[[^\]]*\]\s*/, "") || raw).replace(/(?<=[\p{L}\p{N}])['’](?=[\p{L}\p{N}])/gu, "");
  let words = s.split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  if (words.length === 1) words = words[0].split(/(?=\p{Lu})/u);
  return (words.length >= 2 ? words[0][0] + words[1][0] : s.slice(0, 2)).toUpperCase();
}

export class SideView {
  // `peek`: this copy is the panel that floats over the content (a popup opened at the left edge).
  constructor(cx) {
    this.peek = props()?.peek === true ? props().overlay ?? null : null;
    this.floating = props()?.peek === true;
    // Slide in: the first frame left of its spot, then a spring to it.
    this.slid = !this.floating;
    if (!this.slid) cx?.timer?.after?.(16, (cx2) => { this.slid = true; cx2?.notify?.(); });
  }

  // The panel goes when the pointer leaves it.
  leave() {
    if (!this.floating) return;
    const id = props()?.overlay ?? this.peek;
    if (id) { closeOverlay(id); peekClosed(id); }
  }

  close(_cx) { const id = props()?.overlay ?? this.peek; if (this.floating && id) peekClosed(id); }

  render(_cx) {
    const t = theme();
    const stop = (_e, cx) => cx.stop_propagation();
    const screen = shownScreen();
    const row = (id, iconName, label, action, extra, on = false) => h_flex().id(id).h(30).px(10).gap(9).items_center().rounded(7)
      .text_size(13).text_color(t.foreground).when(on, (el) => el.bg(t.selected)).hover((s) => s.bg(on ? t.selected : t.hover))
      .on_mouse_down("left", stop).on_click(action)
      .child(h_flex().w(22).flex_none().justify_center().child(svg(icon(iconName)).size(15).text_color(t.muted)))
      .child(div().flex_1().min_w(0).truncate().child(label))
      .when(Boolean(extra), (el) => el.child(extra));

    const update = updateLine(t, this);
    // Drawn in the open sidebar (docked or floating): seen, so the top bar's dot goes (once per version).
    if (update && (this.floating || sidebarShown())) updateSeen();
    const waiting = needing().length;
    const badge = waiting ? countBadge(t, waiting) : null;

    // Every row: 10 px in, a 22 px icon or monogram column, then the label, so the labels, the
    // "Workspaces" heading and the right edges (badge, marks, +) line up.
    const list = spaces();
    const compact = setting("compact_workspaces") === "on";
    const highlight = setting("highlight_workspaces") === "on";
    const ink = highlight && workspaceInk(t);
    const expandable = setting("expandable_workspaces") === "on";
    const expanded = new Set(expandable ? shared(EXPANDED) ?? [] : []);
    const all = expandable || highlight ? agents() : [];
    const tree = expanded.size || highlight ? agentTree(all, terminals()) : null;
    const selected = expanded.size && (screen === "chat" || screen === "tab") ? currentAgent() : null;
    const agentHeight = compact ? 24 : 28;
    const agentRow = ({ address, depth, name, status, pane }, on) =>
      h_flex().id("side-agent-" + address).h(agentHeight).flex_none().pl(32 + Math.min(depth, 5) * 13).cursor_pointer()
        .tooltip(name + " · " + address).on_mouse_down("left", stop)
        .on_click((_e, cx) => {
          cx.stop_propagation();
          this.leave();
          if (pane) showAgent(address);
          else run("terminal.peek", { terminal: address });
        })
        .child(h_flex().id("agent-content-" + address).flex_1().min_w(0).h(agentHeight).pr(10)
          .items_center().gap(7).rounded(6).text_size(12.5).text_color(t.muted)
          .when(on, x => x.bg(t.selected).text_color(t.foreground).font_semibold())
          .when(!on, el => el.hover(x => x.bg(t.hover).text_color(t.foreground)))
          .child(statusMark(status, t, 13))
          .child(div().flex_1().min_w(0).truncate().child(name)));
    const dragging = drag.shown;
    const lineOn = dragging && dropPlace(list, dragging) >= 0 ? dragging.target : null;
    const space = (s) => {
      const { shown, more } = tabMarks(s.tabs ?? []);
      const line = lineOn?.id === s.id ? lineOn : null;
      const members = all.filter(a => a.space === s.id);
      const open = expandable && members.length > 0 && expanded.has(s.id);
      const rows = (open || highlight) && members.length ? tree(members, s.id) : [];
      const working = highlight && rows.some(row => row.status === "working");
      const waiting = highlight && rows.some(row => row.status === "blocked"); // needs you: never dimmed
      const selectedRow = open && s.active && selected ? rows.find(row => row.address === selected.address) : null;
      const headerSelected = s.active && !selectedRow;
      const hovering = expandable && members.length && this.hovered === s.id && !dragging;
      const initials = monogramChip(t, hovering ? (open ? "\u2212" : "+") : monogram(s.name), { strong: headerSelected && !highlight });
      if (working) initials.border(1).border_color(ink).text_color(ink);
      if (expandable && members.length) {
        initials.id("agents-toggle-" + s.id).cursor_pointer().tooltip(open ? "Hide agents" : "Show agents")
          .on_mouse_down("left", stop)
          .on_hover((inside, cx) => {
            if (inside) this.hovered = s.id;
            else if (this.hovered === s.id) this.hovered = null;
            cx.notify();
          })
          .on_click((_e, cx) => {
            cx.stop_propagation();
            if (open) expanded.delete(s.id); else expanded.add(s.id);
            setShared(EXPANDED, list.filter(w => expanded.has(w.id)).map(w => w.id));
            cx.notify();
          });
      }
      const header = h_flex().id(`space-${s.id}`).relative().h(compact ? 28 : 34).when(open, el => el.flex_none()).px(10).gap(9).items_center().rounded(7)
        .bg(headerSelected ? t.selected : t.chrome).when(!dragging, (el) => el.hover((x) => x.bg(headerSelected ? t.selected : t.hover)))
        .when(dragging?.id === s.id, (el) => el.opacity(0.45))
        .on_mouse_down("left", (e, cx) => { cx.stop_propagation(); drag.press(s.id, e); })
        .on_mouse_move((e, cx) => { if (drag.over(s.id, e)) cx.notify?.(); })
        // The release after a drag is not a click.
        .on_click(() => { if (!drag.shown) showSpace(s.id); })
        .on_mouse_down("right", (e, cx) => {
          cx.stop_propagation();
          const was = drag.shown;
          drag.cancel(cx);
          if (was) return;
          openMenu(spaceItems(s), this.floating && e?.position ? { x: e.position.x, y: e.position.y } : "pointer");
        })
        // The line in the 1 px gap between rows, above or below this one.
        .when(Boolean(line), (el) => el.child(div().id("space-drop-line").absolute().left(4).right(4).h(2).rounded(1).bg(t.accent)
          .when(line.after, (l) => l.bottom(-1.5)).when(!line.after, (l) => l.top(-1.5))))
        // A space where nothing waits or works reads quieter.
        .child(initials)
        .child(div().flex_1().min_w(0).truncate().text_size(13).when(headerSelected, (el) => el.font_weight(500))
          .text_color((highlight ? working || waiting : s.active || (s.tabs ?? []).some((x) => x.status === "blocked" || x.status === "working")) ? t.foreground : t.muted).child(s.name))
        .child(h_flex().gap(3).items_center().flex_none()
          .children(shown.map((tab) => statusMark(tab.status, t, 12)))
          .when(more > 0, (el) => el.child(div().min_w(18).text_right().text_size(11).text_color(t.muted).child(`+${more}`))));
      return open ? [header, ...rows.map(row => agentRow(row, row === selectedRow))] : [header];
    };

    // The header: the sidebar button right of the window buttons, where the top bar has it while
    // the sidebar is hidden, so it does not jump when the sidebar opens or closes.
    // Floating, the panel starts PEEK_GAP in from the window plus its 1 px border, so the header is
    // that much shorter and less indented: the button stays on the same spot on screen.
    const inset = this.floating ? PEEK_GAP + 1 : 0;
    const indent = lightsRoom() - 8 - inset;
    const header = h_flex().h(BAR_H - inset * 2).flex_none().pl(Math.max(0, indent)).when(indent < 0, (el) => el.ml(indent)).items_center()
      .child(div().id("side-toggle").size(28).flex_none().flex().items_center().justify_center().rounded(14)
        .text_color(t.muted).hover((s) => s.bg(t.hover).text_color(t.foreground))
        .on_mouse_down("left", stop).on_click(() => toggleSidebar()).child(svg(icon("sidebar")).size(16)));
    const root = v_flex().id("side-root").size_full().px(8).pb(8).gap(2)
      .on_hover((h) => { if (!h) this.leave(); });
    // Docked: its width, so the Resources window knows the whole window's (resources.js).
    if (!this.floating) root.on_size_change((size) => { const w = Math.round(size?.width ?? 0); if (w > 0 && shared(KEY_SIDE_W) !== w) setShared(KEY_SIDE_W, w); });
    // Floating: the panel draws its own surface, as Herdr draws no frame around it.
    if (this.floating) root.on_mouse_down("left", stop).bg(t.chrome).rounded(14).border(1).border_color(t.border).shadow_lg()
      .relative().left(this.slid ? 0 : -PEEK_W).when(this.slid, (el) => el.spring("left", SPRING));
    return root
      .child(header)
      .child(row("side-new", "compose", "New tab", () => openOverlay({ mod: "new-menu", kind: "popup", width: 250, height: 512 })))
      .child(row("side-needs", "inbox", "Needs you", () => showNeeds(), badge, screen === "needs"))
      .child(row("side-overview", "grid", "Overview", () => showOverview(), null, screen === "overview"))
      .when(setting("history") === "on", (el) => el.child(row("side-history", "history", "History", () => showHistory(), null, screen === "history")))
      .child(h_flex().mt(16).mb(4).px(10).items_center()
        .child(div().flex_1().child(sectionLabel(t, "Workspaces")))
        .child(div().id("space-new").size(20).rounded(5).flex().items_center().justify_center().text_color(t.muted)
          .hover((s) => s.bg(t.hover)).on_mouse_down("left", stop).on_click(() => run("space.new"))
          .child(svg(icon("plus")).size(12))))
      .child(v_flex().id("spaces").flex_1().min_h(0).gap(1).overflow_y_scrollbar()
        .when(Boolean(dragging), (el) => el.cursor_grabbing())
        .on_hover((inside, cx) => { if (!inside) drag.cancel(cx); })
        .on_mouse_down_out((_e, cx) => drag.cancel(cx))
        // On the whole list, not the rows: a release between rows or below the last ends the press too.
        .on_mouse_up("left", (_e, cx) => {
          const d = drag.release(cx);
          const to = d ? dropPlace(list, d) : -1;
          if (to >= 0) run("space.move", { id: d.id, index: list[to].index });
        })
        .children(list.flatMap(space)))
      .when(Boolean(update), (el) => el.child(div().pb(4).child(update)))
      .child(row("side-flockbook", "sliders", "Flockbook", () => showSettings(), null, false))
      .child(row("side-settings", "gear", "Settings", () => run("app.settings")));
  }
}
