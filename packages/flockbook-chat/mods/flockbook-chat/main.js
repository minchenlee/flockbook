// Flockbook Chat, on its own: an agent's conversation read as a chat (Markdown, code, tables, pictures, tool
// calls folded), with a reply box and the agent's approval cards, in a tab beside the agent's terminal. The
// palette's "Flockbook: Chat" (mod.open) opens this mod as a tiny popup; that copy opens a chat tab for the agent of
// the tab you are on (that agent's chat tab when there is one; with no agent there, a tab to pick one) and closes
// itself. The tab is this mod again with props.view "chat". The other files are copies from the Flockbook mod
// (scripts/mod-packages.mjs); change them there.
import { View, div } from "gpui-kit";
import { props, closeOverlay, run, spaces, panes, agents, focused } from "herdr";
import { ChatView } from "./chat.js";
import { MenuView } from "./menu.js";
import { ViewerView } from "./viewer.js";
import { agentName } from "./state.js";
import { loadConfig } from "./config.js";

const NAME = "flockbook-chat";
const activeSpace = () => spaces().find((s) => s.active) ?? null;
const activeTab = () => activeSpace()?.tabs?.find((t) => t.active) ?? null;
const chatTabs = (space) => (space?.tabs ?? []).filter((t) => panes().some((p) => p.tab === t.id && p.mod === NAME));
export const tabName = (a) => (a ? `Chat · ${agentName(a)}` : "Chat");

// The agent of the tab you are on: the focused one, else its first.
export function agentHere() {
  const tab = activeTab();
  if (!tab) return null;
  const list = agents().filter((a) => a.tab === tab.id);
  const f = focused();
  return list.find((a) => f && (a.address === f.agent || a.address === f.terminal)) ?? list[0] ?? null;
}

// Opens the chat of the agent here: its chat tab when the space has one by that name, else a new one. On a chat
// tab already, or with no agent here and a chat tab to pick in, that tab.
export function openChat() {
  const space = activeSpace(), here = activeTab();
  if (here && chatTabs(space).some((t) => t.id === here.id)) return;
  const a = agentHere();
  const name = tabName(a);
  const tab = chatTabs(space).find((t) => t.name === name);
  if (tab) { run("tab.select", { id: tab.id }); return; }
  run("tab.new", { ...(space ? { space: space.id } : {}), name, mod: NAME, props: { view: "chat", ...(a ? { agent: a.address } : {}) }, focus: true });
}

// Whether this mod's tab is the one shown.
const onScreen = () => {
  const tab = activeTab();
  return Boolean(tab && panes().some((p) => p.tab === tab.id && p.mod === NAME));
};

export default class FlockbookChat extends View {
  init(_props, cx) {
    const p = props() ?? {};
    // The chat's own popups: a row's menu (Copy message, Open picture) and the picture viewer.
    if (p.view === "menu") { this.view = new MenuView(cx); return; }
    if (p.view === "viewer") { this.view = new ViewerView(cx); return; }
    if (p.view === "chat") {
      cx?.spawn?.(async (cx) => { await loadConfig(); cx.notify?.(); });
      this.view = new ChatView(cx, { onScreen });
      return;
    }
    this.view = null;
    // The launcher: only when Herdr opened it as an overlay (not when `herdr-app check` builds it once).
    if (p.overlay != null) {
      openChat();
      closeOverlay(p.overlay);
    }
  }

  async close(cx) { await this.view?.close?.(cx); }

  render(cx) {
    return this.view ? this.view.render(cx) : div();
  }
}
