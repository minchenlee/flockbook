// Flockbook Needs you, on its own: every agent that waits for you, in all spaces, with the approval or the
// question it waits on, answered from here. The palette's "Flockbook: Needs you" (mod.open) opens this mod as a
// tiny popup; that copy shows the space's "Needs you" tab (a new one when it has none) and closes itself. The tab
// is this mod again with props.view "needs". The other files are copies from the Flockbook mod
// (scripts/mod-packages.mjs); change them there.
import { View, div } from "gpui-kit";
import { props, closeOverlay, run, spaces, panes } from "herdr";
import { NeedsView } from "./needs.js";

const NAME = "flockbook-needs";
const activeSpace = () => spaces().find((s) => s.active) ?? null;
// The tab of `space` that holds this mod, else null.
export const needsTab = (space) => (space?.tabs ?? []).find((t) => panes().some((p) => p.tab === t.id && p.mod === NAME)) ?? null;

// Show the space's Needs you tab, or open one.
export function openNeeds() {
  const space = activeSpace();
  const tab = needsTab(space);
  if (tab) run("tab.select", { id: tab.id });
  else run("tab.new", { ...(space ? { space: space.id } : {}), name: "Needs you", mod: NAME, props: { view: "needs" }, focus: true });
}

// Whether this mod's tab is the one shown.
const onScreen = () => {
  const tab = activeSpace()?.tabs?.find((t) => t.active);
  return Boolean(tab && panes().some((p) => p.tab === tab.id && p.mod === NAME));
};

export default class FlockbookNeeds extends View {
  init(_props, cx) {
    const p = props() ?? {};
    if (p.view === "needs") { this.view = new NeedsView(cx, { onScreen }); return; }
    this.view = null;
    // The launcher: only when Herdr opened it as an overlay (not when `herdr-app check` builds it once).
    if (p.overlay != null) {
      openNeeds();
      closeOverlay(p.overlay);
    }
  }

  async close(cx) { await this.view?.close?.(cx); }

  render(cx) {
    return this.view ? this.view.render(cx) : div();
  }
}
