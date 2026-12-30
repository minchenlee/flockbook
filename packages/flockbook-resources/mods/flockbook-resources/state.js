// What every view agrees on: the agent shown in the chat, and the screen in the stack.
// Kept in shared() so the copies of this mod (one per layout block) see the same value.
import { notify, agents, panes, focused, shared, setShared, run, spaces, openOverlay, closeOverlay, appHome, readTextFile, layout, window, props } from "herdr";
import { loadConfig, updateSeen, setting } from "./config.js";
import { MOD as MOD_NAME } from "./modname.js";

export const KEY_AGENT = "flockbook.agent";
// The screen in the stack, as this mod last selected it.
export const KEY_SCREEN = "flockbook.screen";
export const KEY_FIND = "flockbook.find";   // the last find key ({ c, at }): top.js sets it, the chat's find bar acts on it
export const KEY_STOP = "flockbook.stop";   // { address, at }: ⌘. was pressed on this agent; the chat stops its turn
// The machine whose Flockbook helper the tab menu asked to remove (the chat asks first).
export const KEY_REMOVE = "flockbook.helper.remove";
// "box/t7" (or "hc:box/t7") → "box"; a local terminal → null. Only one level.
export function machineOf(address) {
  const p = String(address ?? "").replace(/^hc:/, "").split("/");
  return p.length === 2 && p[0] && p[1] ? p[0] : null;
}
// "settings" was a screen before the settings became a dialog; a saved one shows the chat.
export const shownScreen = () => { const s = shared(KEY_SCREEN); return s && s !== "settings" ? s : "chat"; };
// A layout with no stack "screen" (a person's own layout with a Flockbook block in it) has nothing to select, so
// nothing is asked of Herdr. A layout not known yet (null) is asked as before.
const hasStack = (node, id) => Boolean(node && typeof node === "object" && (node.id === id || (Array.isArray(node.children) && node.children.some((c) => hasStack(c, id)))));
export function showScreen(child) {
  setShared(KEY_SCREEN, child);
  const root = layout();
  if (root && !hasStack(root, "screen")) return;
  run("layout.select", { stack: "screen", child });
}

// Whether a view ("chat", "needs", "top") is on screen in the shown layout: its block on the shown
// path (each stack's shown child, nothing hidden on the way), in whatever layout holds it, as another
// layout can hold these views in a stack of its own. layout() is the live tree: a stack's `active`
// and a node's `hidden` change as soon as layout.select or layout.hide runs. Null when the layout has
// no block for the view (a window of its own). A view that is not on screen asks the helper nothing;
// shown again, it catches up at once.
const isView = (node, view) => node?.content?.mod === "flockbook" && node.content.props?.view === view;
const holds = (node, view) => Boolean(node && typeof node === "object" && (isView(node, view) || (node.children ?? []).some((c) => holds(c, view))));
function onPath(node, view) {
  if (!node || typeof node !== "object" || node.hidden) return false;
  if (isView(node, view)) return true;
  const kids = Array.isArray(node.children) ? node.children : [];
  if (node.type !== "stack") return kids.some((c) => onPath(c, view));
  return onPath(kids.find((c) => c?.id === node.active) ?? (node.active ? null : kids[0]), view);
}
export function viewOnScreen(view) {
  const root = layout();
  return holds(root, view) ? onPath(root, view) : null;
}
// The window is up (not minimized or hidden): see window().visible.
export const windowUp = () => window()?.visible !== false;
const MOD = `mods/${MOD_NAME}`;
export const icon = (name) => `${MOD}/icons/${name}.svg`;

// One spinner speed everywhere (ms per turn). Herdr draws a spin at about 30 frames a second: at 900 ms
// the arc moves 13 degrees a frame (at 600 ms it was 20, and looked jerky). Herdr's own spinner turns at 900.
export const SPIN_MS = 900;

// Motion: a quick ease-out for fades and a soft spring for moves, as in the web app.
export const FADE = { duration: 180, easing: "ease-out" };
export const SPRING = { response: 320, damping: 0.82 };

// Whether the sidebar shows. layout() gives the file, not the live tree, so the mod keeps its own
// copy: read once from the app's saved layout state, then set by toggleSidebar().
export const KEY_SIDEBAR = "flockbook.sidebar";
export const sidebarShown = () => shared(KEY_SIDEBAR) === true;
export function toggleSidebar() {
  const show = !sidebarShown();
  endPeek();
  if (show) updateSeen();
  setShared(KEY_SIDEBAR, show);
  run(show ? "layout.show" : "layout.hide", { id: "sidebar" });
}
// The pointer at the window's left edge floats the sidebar over the content (a frameless popup that
// the side view draws as a panel), so the content does not move. It closes when the pointer leaves
// it, on Esc or on a click beside it. KEY_PEEK holds the popup's id while it is open.
export const KEY_PEEK = "flockbook.sidebar.peek";
export const EDGE_PX = 4;
export const PEEK_W = 260, PEEK_GAP = 8;
// A popup is as tall as its content unless given px, so the views note the window's height.
export const KEY_WIN_H = "flockbook.window.height";
// `above`: px of the window above the view (the top bar's 56 for the screens under it).
export function noteWindowHeight(size, above = 0) {
  const h = Math.round(size?.height ?? 0) + (size?.height > 0 ? above : 0);
  if (h > 0 && shared(KEY_WIN_H) !== h) setShared(KEY_WIN_H, h);
}
export function peekAtEdge(e) {
  if (sidebarShown() || shared(KEY_PEEK) || (e?.position?.x ?? 99) > EDGE_PX) return;
  // A window, not a popup: a popup sizes to its content and ignores the height. The panel closes
  // itself when the pointer leaves it, and stops presses so they don't drag it.
  const id = openOverlay({ mod: "flockbook", props: { view: "side", peek: true }, kind: "window", frame: "none",
    at: { x: PEEK_GAP, y: PEEK_GAP }, width: PEEK_W, height: (shared(KEY_WIN_H) ?? 800) - PEEK_GAP * 2 });
  setShared(KEY_PEEK, id);
  updateSeen();
}
export function endPeek() {
  const id = shared(KEY_PEEK);
  if (!id) return;
  setShared(KEY_PEEK, null);
  closeOverlay(id);
}
// The panel went (Esc, a click beside it, or endPeek): forget it so the edge opens it again.
export function peekClosed(id) {
  if (shared(KEY_PEEK) === id) setShared(KEY_PEEK, null);
}
// Adds the edge watch to a view's root.
export const watchEdge = (el) => el.on_mouse_move((e) => peekAtEdge(e));

export async function loadSidebar() {
  if (shared(KEY_SIDEBAR) != null) return; // Herdr has null for a value never set
  let hidden = true;
  try {
    const text = await readTextFile(`${appHome()}/layouts/.state/flockbook.json`);
    const v = text ? JSON.parse(text)?.nodes?.sidebar?.hidden : undefined;
    if (typeof v === "boolean") hidden = v;
  } catch { /* no saved state: the file's default */ }
  if (shared(KEY_SIDEBAR) == null) setShared(KEY_SIDEBAR, !hidden);
}

// The agents of the shown space, in herdr's order.
export function spaceAgents() {
  const space = spaces().find((s) => s.active);
  const all = agents();
  return space ? all.filter((a) => a.space === space.id) : all;
}

// The shown space, and its tabs that are not put away (tab.settle), in herdr's order.
export function activeSpace() { return spaces().find((s) => s.active) ?? null; }
export function spaceTabs() { return (activeSpace()?.tabs ?? []).filter((t) => !t.settled); }
export function activeTab() { return activeSpace()?.tabs?.find((t) => t.active) ?? null; }
export function tabAgents(id) { return agents().filter((a) => a.tab === id); }

// The agent the chat shows: an agent of the shown tab (the one picked here, else the focused one,
// else the first). Null when that tab has no agent. Without tab data, any agent of the space.
export function currentAgent() {
  if (chatAlone()) return boundAgent();
  const tab = activeTab();
  const list = tab ? tabAgents(tab.id) : spaceAgents();
  const picked = shared(KEY_AGENT);
  const f = focused();
  return list.find((a) => a.address === picked)
    ?? list.find((a) => f && (a.address === f.agent || a.address === f.terminal))
    ?? list[0] ?? null;
}

// The Flockbook Chat mod on its own (packages/flockbook-chat): its tab is this mod, not an agent, so the active
// tab has no agent to show. The tab is bound to one: props().agent (the agent focused when the palette opened it),
// or the one picked in the tab (bindAgent). Each copy of a mod keeps its own module state, so two chat tabs show
// two agents. The address is kept when its agent goes: it shows again when an agent there reports.
export const chatAlone = () => MOD_NAME !== "flockbook" && props()?.view === "chat";
let bound;
export function bindAgent(address) { bound = address; }
export function boundAddress() { return bound !== undefined ? bound : props()?.agent ?? null; }
export function boundAgent() {
  const at = boundAddress();
  return at ? agents().find((a) => a.address === at) ?? null : null;
}

// What the Terminal button and ctrl-` open: the chat's agent; on a tab with no agent, the tab's focused terminal
// pane, else its first. An agent that stopped reporting its status (issue #11, item 5: Claude Code after a new
// session id) leaves its tab with no agent while it still runs there. Null for a tab with no terminal pane.
export function currentTerminal() {
  const a = currentAgent();
  if (a) return a;
  const tab = activeTab();
  if (!tab) return null;
  const list = (panes() ?? []).filter((p) => p.tab === tab.id && p.terminal);
  const f = focused();
  const p = list.find((x) => x.focused) ?? list.find((x) => f && x.terminal === f.terminal) ?? list[0];
  return p ? { address: p.terminal, tab: p.tab, tab_name: tab.named ? tab.name : null, program: p.program, app: p.app } : null;
}

// A tab's label: its name when someone named it, else its agent's name, else its number ("3").
export function tabLabel(tab) {
  if (tab.named) return tab.name;
  const a = tabAgents(tab.id)[0];
  return a ? agentName(a) : tab.name;
}

// The screen for a tab: the chat when an agent runs in it, else the tab's own terminals.
// The chat for a tab with an agent in one pane; the tab's panes once it is split (or for a shell).
export const screenFor = (tab) => (tab && tabAgents(tab.id).length && (tab.panes ?? 1) <= 1 ? "chat" : "tab");

export function showTab(tab) {
  setShared(KEY_AGENT, null);
  run("tab.select", { id: tab.id });
  showScreen(screenFor(tab));
}

// Closes a tab (herdr asks first when it is the space's last tab).
export function closeTab(id) {
  run("tab.close", { id });
}
export const closeAgent = (a) => closeTab(a.tab);

// A label for people: the tab's name when someone named it, else the program ("Claude Code").
export function agentName(a) {
  if (!a) return "";
  if (a.tab_name && !/^\d+$/.test(a.tab_name) && !/^tb\d+$/.test(a.tab_name)) return a.tab_name;
  return a.program?.name ?? a.app ?? "Agent";
}

export function showAgent(address) {
  setShared(KEY_AGENT, address);
  run("agent.focus", { terminal: address });
  showScreen("chat");
}

export function showNeeds() { showScreen("needs"); }
export function showOverview() { showScreen("overview"); }
// The History screen (history.js); nothing while the setting History is off. ⌘⇧H again goes back to the chat.
export function showHistory() {
  if (setting("history") !== "on") return;
  showScreen(shownScreen() === "history" ? "chat" : "history");
}
// The Flockbook settings: a dialog over the window, as Herdr's own Settings (dimmed behind it; Esc or a
// click beside it closes it). The file is read again, in case someone edited it. Opening it again
// replaces the open one, so there is never a second (closing an id that is gone does nothing).
export const KEY_SETTINGS = "flockbook.settings";   // the open settings dialog's overlay id
export const SETTINGS_W = 760, SETTINGS_H = 0.8;
export function showSettings() {
  loadConfig();
  const open = shared(KEY_SETTINGS);
  if (open) closeOverlay(open);
  setShared(KEY_SETTINGS, openOverlay({ mod: "flockbook", props: { view: "settings" }, kind: "dialog", width: SETTINGS_W, height: SETTINGS_H }));
}
// The command palette (palette.js): a dialog; ⌘K again closes it. Off in the settings: nothing opens.
export const KEY_PALETTE = "flockbook.palette";   // the open palette's overlay id
export const PALETTE_W = 600, PALETTE_H = 430;
export function togglePalette() {
  const open = shared(KEY_PALETTE);
  if (open) { setShared(KEY_PALETTE, null); closeOverlay(open); return; }
  if (setting("palette") !== "on") return;
  setShared(KEY_PALETTE, openOverlay({ mod: "flockbook", props: { view: "palette" }, kind: "dialog", width: PALETTE_W, height: PALETTE_H }));
}
// The dialog went (Esc, a click beside it, its close button).
export function settingsClosed(id) {
  if (id && shared(KEY_SETTINGS) === id) setShared(KEY_SETTINGS, null);
}

// Opens a tab of any space: that space, that tab, and its screen.
export function openTab(spaceId, tab) {
  setShared(KEY_AGENT, null);
  run("space.select", { id: spaceId });
  run("tab.select", { id: tab.id });
  showScreen(screenFor(tab));
}

// Agents that wait for the owner, in every space.
export function needing() {
  return agents().filter((a) => a.status === "blocked");
}

// The agents the owner looks at now: the chat's, or the shown tab's when its panes show; none on another screen.
function watched() {
  const screen = shownScreen(), tab = activeTab();
  if (screen === "chat") { const a = currentAgent(); return a ? [a.address] : []; }
  return screen === "tab" && tab ? tabAgents(tab.id).map((a) => a.address) : [];
}
// Agents that wait for the owner and are not the one on screen.
export function waitingElsewhere() {
  const on = watched();
  return needing().filter((a) => !on.includes(a.address));
}
// Where ⌘J goes: the next agent after the shown one that waits; with none, the next that is done. In Herdr's order,
// around the end, so pressing it again and again visits each one. Null: nobody needs a look.
export function nextToLook() {
  const all = agents(), on = watched();
  const from = all.findIndex((a) => a.address === (on[on.length - 1] ?? shared(KEY_AGENT)));
  const round = all.slice(from + 1).concat(all.slice(0, from + 1)).filter((a) => !on.includes(a.address));
  return round.find((a) => a.status === "blocked") ?? round.find((a) => a.status === "done") ?? null;
}
export function goNext() {
  const a = nextToLook();
  if (a) return showAgent(a.address);
  const waits = needing().length > 0;
  notify({ title: waits ? "No other agent waits" : "All clear", body: waits ? "Only the one on screen needs you." : "No agent waits for you, and none is done.", level: "info", timeout: 2000 });
}

// The tabs shown last, newest first (ids): the palette offers the one before this one first.
export const KEY_RECENT = "flockbook.tabs.recent";
export function noteTab(id) {
  const was = shared(KEY_RECENT) ?? [];
  if (!id || was[0] === id) return;
  setShared(KEY_RECENT, [id, ...was.filter((x) => x !== id)].slice(0, 20));
}

// Shows a space's chat. The pick is cleared, so the chat starts at the space's focused or first agent.
export function showSpace(id) {
  setShared(KEY_AGENT, null);
  run("space.select", { id });
  showScreen("chat");
}

// The agent's own terminal in a floating window, for anything the chat cannot do. A title bar
// (view "termbar") closes it, because Esc goes to the terminal. Opening it again replaces it.
export const KEY_TERM = "flockbook.terminal";   // the open terminal window's overlay id

// ctrl-` and the Terminal button: open the agent's terminal window, or close it when it is open.
export function openTerminal(a) {
  // On its own (a gallery mod) there is no terminal bar in this mod: the agent's own pane, in its own tab.
  if (MOD_NAME !== "flockbook") { if (a?.address) run("agent.focus", { terminal: a.address }); return; }
  const open = shared(KEY_TERM);
  if (open) { setShared(KEY_TERM, null); closeOverlay(open); return; }
  if (!a) return;
  const id = openOverlay({
    // Our own frame (rounder than Herdr's): the root paints the terminal's background, so the bar and
    // the terminal's square corners sit inside the rounded edge. No inset around the terminal.
    kind: "window", key: "flockbook-terminal", width: 0.7, height: 0.7, frame: "none",
    layout: { type: "column", background: "background", radius: 16, border: { width: 1, color: "border" }, shadow: "lg", children: [
      { type: "block", size: { px: 42 }, content: { mod: "flockbook", props: { view: "termbar", terminal: a.address, name: agentName(a) } } },
      { type: "block", content: { terminal: a.address } },
    ] },
  });
  setShared(KEY_TERM, id);
}
