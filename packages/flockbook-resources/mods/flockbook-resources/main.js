// Flockbook Resources, on its own: the docs, links, pull requests and commands the focused agent's session
// touched, in a window beside your layout. The palette's "Flockbook: Resources" (mod.open) opens this mod as a
// tiny popup; that copy opens the Resources window (or closes it when it is open) and closes itself. The window
// is this mod again with props.view "resources". The other files are copies from the Flockbook mod
// (scripts/mod-packages.mjs); change them there.
import { View, div } from "gpui-kit";
import { props, closeOverlay } from "herdr";
import { ResourcesView, toggleResources } from "./resources.js";

export default class FlockbookResources extends View {
  init(_props, cx) {
    const p = props() ?? {};
    if (p.view === "resources") { this.view = new ResourcesView(cx); return; }
    this.view = null;
    // The launcher: only when Herdr opened it as an overlay (not when `herdr-app check` builds it once).
    if (p.overlay != null) {
      toggleResources();
      closeOverlay(p.overlay);
    }
  }

  async close(cx) { await this.view?.close?.(cx); }

  render(cx) {
    return this.view ? this.view.render(cx) : div();
  }
}
