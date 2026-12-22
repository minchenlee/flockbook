// Flockbook Usage, on its own: how much of each Claude Code and Codex account's limits is left, as the provider
// itself reports it, in a small window that stays open beside your layout, with a notice at 20, 10 and 5% left.
// The palette's "Flockbook: Usage" (mod.open) opens this mod as a tiny popup; that copy opens the Usage window (or
// closes it when it is open) and closes itself. The window is this mod again with props.view "quota". The other
// files are copies from the Flockbook mod (scripts/mod-packages.mjs); change them there.
import { View, div } from "gpui-kit";
import { props, closeOverlay } from "herdr";
import { QuotaCard, toggleUsage } from "./quota.js";
import { loadConfig } from "./config.js";

export default class FlockbookUsage extends View {
  init(_props, cx) {
    const p = props() ?? {};
    // The Flockbook settings file, when there is one (Usage off, notices off); else the defaults.
    cx?.spawn?.(async (cx) => { await loadConfig(); cx.notify?.(); });
    if (p.view === "quota") { this.view = new QuotaCard(cx); return; }
    this.view = null;
    // The launcher: only when Herdr opened it as an overlay (not when `herdr-app check` builds it once).
    if (p.overlay != null) {
      toggleUsage();
      closeOverlay(p.overlay);
    }
  }

  close(cx) { this.view?.close?.(cx); }

  render(cx) {
    return this.view ? this.view.render(cx) : div();
  }
}
