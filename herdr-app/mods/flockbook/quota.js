// How much of each agent account's quota is left, as the provider itself reports it (the helper's `quota`,
// docs/protocol.md): Claude Code's status line and Codex's own log. Nothing is estimated from tokens, and nothing
// is asked over the network. The setting Usage off: the helper is not asked, and nothing of this shows.
import { div, svg } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { shared, setShared, notify, theme, props, openOverlay, closeOverlay } from "herdr";
import * as sidecar from "./sidecar.js";
import { setting, setSetting } from "./config.js";
import { icon } from "./state.js";
import { fill, on as onColor } from "./ui.js";
import { MOD } from "./modname.js";

export const KEY_QUOTA = "flockbook.quota";        // { on, by: { agent: quota line }, got }: `got` is when it came (ms)
const KEY_AT = "flockbook.quota.at";               // when a copy of this mod last asked (ms): the copies take turns
const KEY_TOLD = "flockbook.quota.told";           // { "agent/minutes": { level, resets_at } }: the notices shown
export const QUOTA_MS = 60_000;
export const STALE_S = 600;                        // a status line reading older than this is marked as old
// Codex writes its numbers only while it runs: an hour-old reading is as good as it gets, so it is old only then.
export const STALE_ROLLOUT_S = 3600;
const NAMES = { claude: "Claude Code", codex: "Codex" };
const WEEK = 10080, FIVE_H = 300;

export const quotaOn = () => setting("quota") === "on";
// The agent kinds with a line, in a fixed order.
export const quotaLines = () => (quotaOn() && shared(KEY_QUOTA)?.on ? ["claude", "codex"].map((a) => shared(KEY_QUOTA).by?.[a]).filter(Boolean) : []);
// Those with a reading: only these are drawn (the settings say why another has none).
export const quotaShown = () => quotaLines().filter((l) => l.windows?.length);
// The reading for an agent as agents() describes it (its program's key), or null.
export function quotaFor(agent) {
  const key = agent?.program?.key;
  return (key && quotaShown().find((l) => l.agent === key)) || null;
}
// Seconds since the reading was taken, counting the time since the helper answered.
export function ageOf(line, now = Date.now()) {
  const got = shared(KEY_QUOTA)?.got ?? now;
  return (line?.age ?? 0) + Math.max(0, Math.round((now - got) / 1000));
}
export const staleAfter = (line) => (line?.source === "rollout" ? STALE_ROLLOUT_S : STALE_S);
export const stale = (line, now = Date.now()) => ageOf(line, now) > staleAfter(line);
// The line for an agent's account as agents() describes it, with a reading or not (null: not Claude Code or Codex,
// or the helper found no such account).
export function lineFor(agent) {
  const key = agent?.program?.key;
  return (key && quotaLines().find((l) => l.agent === key)) || null;
}

let busy = false;
export const forgetQuota = () => { busy = false; };

// One `quota` for every account, at most each QUOTA_MS over all copies of this mod (`force`: now).
export async function pollQuota(cx, force = false, now = Date.now()) {
  if (!quotaOn()) { if (shared(KEY_QUOTA)) { setShared(KEY_QUOTA, null); cx?.notify?.(); } return; }
  if (busy || (!force && now - (shared(KEY_AT) ?? 0) < QUOTA_MS)) return;
  busy = true; setShared(KEY_AT, now);
  try {
    if (!(await sidecar.hasCommand("quota"))) { if (shared(KEY_QUOTA)?.on !== false) { setShared(KEY_QUOTA, { on: false, by: {}, got: now }); cx?.notify?.(); } return; }
    const r = await sidecar.quota();
    if (r.error) return;
    const by = Object.fromEntries(r.lines.filter((l) => l.type === "quota" && l.agent).map((l) => [l.agent, l]));
    setShared(KEY_QUOTA, { on: true, by, got: now });
    tell(by);
    cx?.notify?.();
  } finally { busy = false; }
}

// The low-quota notice: once for each level (20, 10, 5% left) of a window, until that window starts again.
// An old reading still tells, while its window has not started again: until then the use can only have grown, so
// "12% left" is still true or less (Codex writes its numbers only while it runs). Off in the settings: no notice.
export function tell(by, now = Date.now()) {
  if (setting("quota_notice") !== "on") return;
  const told = { ...(shared(KEY_TOLD) ?? {}) };
  let changed = false;
  for (const line of Object.values(by)) {
    const old = (line.age ?? 0) > staleAfter(line);
    for (const w of line.windows ?? []) {
      if (old && !(w.resets_at && w.resets_at * 1000 > now)) continue;
      const k = `${line.agent}/${w.minutes}`, was = told[k];
      const fresh = !was || was.resets_at !== (w.resets_at ?? null);
      if (w.level == null) { if (was && fresh) { delete told[k]; changed = true; } continue; }
      if (!fresh && was.level <= w.level) continue;
      told[k] = { level: w.level, resets_at: w.resets_at ?? null }; changed = true;
      notify({ title: `${NAMES[line.agent] ?? line.agent}: ${w.left}% of the ${w.label} limit left`,
        body: w.resets_in ? `It starts again in ${w.resets_in}.` : undefined, level: w.left <= 5 ? "warn" : "info", timeout: 8000 });
    }
  }
  if (changed) setShared(KEY_TOLD, told);
}

const five = (p) => Math.max(0, Math.min(100, Math.round(p / 5) * 5));
// The share to draw: to the nearest 5%, but a little that is left never draws as none, and less than all never as all.
export function step(left) {
  const s = five(left);
  return left > 0 && s === 0 ? 5 : left < 100 && s === 100 ? 95 : s;
}
const windowOf = (line, minutes) => (line?.windows ?? []).find((w) => w.minutes === minutes) ?? null;
// The two windows to draw: the long one outside (the week), the short one inside (5 hours). An account with
// other windows: the longest outside, the shortest inside. One window: the outer ring alone.
export function ringsOf(line) {
  const ws = [...(line?.windows ?? [])].sort((a, b) => b.minutes - a.minutes);
  if (!ws.length) return { outer: null, inner: null };
  const outer = windowOf(line, WEEK) ?? ws[0];
  const inner = windowOf(line, FIVE_H) ?? (ws.length > 1 ? ws[ws.length - 1] : null);
  return { outer, inner: inner === outer ? null : inner };
}

// Two rings, one inside the other: the arc is the share left, orange (the theme's `blocked`) under 20%.
// No reading: the two tracks alone. An old reading is drawn dim.
export function rings(t, line, size = 18, now = Date.now()) {
  const { outer, inner } = ringsOf(line);
  const old = stale(line, now);
  const layer = (id, name, w) => {
    const el = div().id(id).absolute().inset_0();
    el.child(svg(icon(`ring-${name}-100`)).absolute().inset_0().size(size).text_color(t.border));
    if (w) el.child(svg(icon(`ring-${name}-${step(w.left)}`)).absolute().inset_0().size(size).text_color(w.left < 20 ? t.blocked : old ? t.muted : t.foreground));
    return el;
  };
  return div().id("quota-rings").relative().size(size).flex_none().when(old, (el) => el.opacity(0.55))
    .child(layer("quota-outer", "o", outer)).when(Boolean(inner) || !outer, (el) => el.child(layer("quota-inner", "i", inner)));
}

// "5h 15% left · 7d 81% left"; why there is none otherwise.
export function quotaText(line) {
  if (!line) return "";
  if (!line.windows?.length) {
    return line.why === "statusline-off" ? "not turned on (Claude Code tells its limits only to a status line command: click the usage rings in the top bar, then Turn on)" : "no reading yet";
  }
  return [...line.windows].sort((a, b) => a.minutes - b.minutes).map((w) => `${w.label} ${w.left}% left`).join(" · ");
}
// How old a reading is, in words: "20 min", "2h", "3d".
export function agoText(seconds) {
  const m = Math.round(seconds / 60);
  if (m < 90) return `${Math.max(1, m)} min`;
  const h = Math.round(m / 60);
  return h < 48 ? `${h}h` : `${Math.round(h / 24)}d`;
}
// " · read 2h ago" for an old reading (the numbers may have changed since), else "".
export const oldText = (line, now = Date.now()) => (line?.windows?.length && stale(line, now) ? ` · read ${agoText(ageOf(line, now))} ago` : "");
// A window in words (a tooltip): "5-hour limit: 14% left. Starts again in 1h 58m."
export function windowTip(w) {
  const name = w.minutes === FIVE_H ? "5-hour limit" : w.minutes === WEEK ? "7-day limit" : `${w.label} limit`;
  return `${name}: ${w.left}% left.${w.resets_in ? ` Starts again in ${w.resets_in}.` : ""}`;
}
// The longer text (a tooltip): each window with when it starts again, and how old the reading is.
export function quotaTip(line, now = Date.now()) {
  if (!line) return "";
  const name = NAMES[line.agent] ?? line.agent;
  if (!line.windows?.length) return `${name}: ${quotaText(line)}`;
  const parts = [...line.windows].sort((a, b) => a.minutes - b.minutes).map((w) => `${w.label} ${w.left}% left${w.resets_in ? ` (again in ${w.resets_in})` : ""}`);
  const age = ageOf(line, now);
  return `${name}: ${parts.join(", ")}${age > STALE_S ? `. Read ${agoText(age)} ago` : ""}`;
}

// The Overview's row: each account's rings on the left, its numbers on the right. Null when there is nothing.
export function quotaRow(t, now = Date.now()) {
  const lines = quotaShown();
  if (!lines.length) return null;
  const one = (line) => h_flex().id(`quota-${line.agent}`).gap(10).items_center().px(12).h(44).rounded(12).bg(t.raised).border(1).border_color(t.border)
    .tooltip(quotaTip(line, now))
    .child(rings(t, line, 22, now))
    .child(v_flex().gap(1)
      .child(div().text_size(12.5).font_semibold().text_color(t.foreground).child(NAMES[line.agent] ?? line.agent))
      .child(div().text_size(11.5).text_color(t.muted).child(quotaText(line) + oldText(line, now))));
  return h_flex().id("quota-row").flex_wrap().gap(10).children(lines.map(one));
}

// The account the top bar's mark shows: the pinned one (the setting quota_pin: "claude", "codex"), or with "auto"
// the shown agent's account, else the first with a reading. Null when the helper found no account.
export function pinnedLine(agent) {
  const lines = quotaLines();
  if (!lines.length) return null;
  const pin = setting("quota_pin");
  if (pin !== "auto") return lines.find((l) => l.agent === pin) ?? null;
  // The shown agent's own account, even with no reading (empty rings): never another account's numbers on its tab.
  return lineFor(agent) ?? quotaShown()[0] ?? lines[0];
}

// The bar's width in px: what the card's width leaves beside the label, the number and the time (a mod sets widths in px).
const CARD_W = 300, BAR_W = 114, LEGEND_H = 18, TURN_ON_H = 52, EMPTY_H = 64;
// Claude Code without Flockbook's status line: the card offers to turn it on (the helper's `statusline on`).
export const canTurnOn = (l) => l?.agent === "claude" && l.why === "statusline-off" && !l.windows?.length;
const KEY_TURNING = "flockbook.quota.turning";      // { busy, error, done }: the card's Turn on
// Turns Flockbook's status line on for Claude Code: the helper writes its wrapper and puts it in Claude Code's
// settings (a backup first; the person's own line still shows). Then the numbers come with Claude Code's next reply.
export async function turnOnStatusLine(cx) {
  if (shared(KEY_TURNING)?.busy) return;
  setShared(KEY_TURNING, { busy: true }); cx?.notify?.();
  try {
    if (!(await sidecar.hasCommand("statusline"))) { setShared(KEY_TURNING, { error: "Update the Flockbook helper first (Flockbook settings, Helper)." }); return; }
    const r = await sidecar.statusline("on");
    const st = r.lines?.find((l) => l.type === "statusline");
    if (r.error || !st) { setShared(KEY_TURNING, { error: r.error?.message ?? "It could not be turned on." }); return; }
    setShared(KEY_TURNING, { done: true, backup: st.backup ?? null });
    notify({ title: "Claude Code's usage is on", body: "The numbers show after Claude Code's next reply. Your own status line still shows.", level: "info", timeout: 6000 });
    await pollQuota(cx, true);
  } finally { if (shared(KEY_TURNING)?.busy) setShared(KEY_TURNING, null); cx?.notify?.(); }
}
// The card's height for what it lists: a header, each account (its name, a row for each window, a row for each
// model's own limit or a line of why there is none), and the "follow the shown agent" row.
export function cardHeight(lines = quotaLines()) {
  const rows = (l) => (l.windows?.length ? l.windows.length : 1) + (l.models ?? []).reduce((n, m) => n + 1 + (m.windows?.length ?? 0), 0);
  const fix = (l) => (canTurnOn(l) ? TURN_ON_H : 0);
  const body = lines.length ? lines.reduce((h, l) => h + 34 + rows(l) * 22 + fix(l) + 12, 0) : EMPTY_H;
  return 12 + 30 + LEGEND_H + body + (ALONE ? 0 : 9 + 30) + 8;
}

// The Flockbook Usage mod (packages/flockbook-usage) on its own: no top bar to pin a mark to, so the card is a
// window that stays open (dragged anywhere, kept where it was dropped) and asks the helper every minute while it is
// open, so the low-quota notices still come. Its palette entry opens it, and closes it when it is open.
export const ALONE = MOD !== "flockbook";
const KEY_CARD = "flockbook.quota.card";            // the open card window's overlay id (the Usage mod only)
export function toggleUsage() {
  const open = shared(KEY_CARD);
  if (open) { setShared(KEY_CARD, null); closeOverlay(open); return null; }
  return openUsage();
}
// Opens the window as tall as what it lists (`h` tells the copy its height). The same key replaces an open one
// where it stands, so a card that now lists more opens again, taller, in the same place.
function openUsage() {
  const h = cardHeight();
  const id = openOverlay({ mod: MOD, props: { view: "quota", h }, kind: "window", frame: "none", key: MOD, width: CARD_W, height: h });
  setShared(KEY_CARD, id);
  return id;
}
// Opens the card: every account and every model's own limit, and which one is pinned. From the top bar's mark
// (`pos`, the click in the window): under the bar, its right edge just past the click, as the mark is the bar's
// last control, so it hangs below the mark like a menu and covers none of the bar. Else (the palette) at the pointer.
export function openQuotaCard(pos = null) {
  if (ALONE) return toggleUsage();
  const at = pos && Number.isFinite(pos.x) ? { x: Math.max(8, Math.round(pos.x) + CARD_PAST - CARD_W), y: CARD_TOP } : "pointer";
  return openOverlay({ mod: "flockbook", props: { view: "quota" }, kind: "popup", at, width: CARD_W, height: cardHeight() });
}
// top.js's BAR_H (56; not imported, as top.js imports this file) less a little, so the card sits just under the
// bar's capsules; and how far its right edge goes past the click (about half the mark).
const CARD_TOP = 52, CARD_PAST = 24;

// The top bar's mark: the rings of one account (pinnedLine). A click opens the card with all of them. Null while
// the setting is off or the helper found no account.
// The account's short name beside the rings, so a ring that follows the tab says whose it is.
export const SHORT = { claude: "Claude", codex: "Codex" };
export function quotaMark(t, agent, now = Date.now()) {
  const line = pinnedLine(agent);
  if (!line) return null;
  return h_flex().id("quota-mark").h(30).px(6).gap(5).flex_none().items_center().rounded(15)
    .hover((s) => s.bg(t.hover)).tooltip(`${quotaTip(line, now)}. Click for all`)
    .on_mouse_down("left", (_e, cx) => cx.stop_propagation?.())
    .on_click((e) => openQuotaCard(e?.position ?? null))
    .child(rings(t, line, 18, now))
    .child(div().id("quota-mark-name").text_size(11).text_color(t.muted).child(SHORT[line.agent] ?? line.agent));
}

// The card (the "quota" view, a popup): a block for each account with its rings, a bar for each window (the share
// left, when it starts again) and each model's own limit under it; Pin makes it the one the top bar shows.
export class QuotaCard {
  constructor(cx) {
    this.overlay = props()?.overlay ?? null;
    cx?.spawn?.(async (cx) => { await pollQuota(cx); this.fit(); cx.notify?.(); });
    // On its own the card is the only copy that asks: every minute while it is open (pollQuota keeps the pace).
    if (ALONE) cx?.timer?.every?.(QUOTA_MS, (cx) => cx?.spawn?.(async (cx) => { await pollQuota(cx); this.fit(); }));
  }

  // The Usage window: open again when what it lists needs another height (it opened before the first reading).
  fit() {
    if (!ALONE || this.overlay == null || shared(KEY_CARD) !== this.overlay) return;
    if (props()?.h !== cardHeight()) openUsage();
  }

  close() {
    if (ALONE && this.overlay != null && shared(KEY_CARD) === this.overlay) setShared(KEY_CARD, null);
  }

  shut() {
    if (shared(KEY_CARD) === this.overlay) setShared(KEY_CARD, null);
    if (this.overlay != null) closeOverlay(this.overlay);
  }

  pin(value, cx) {
    cx?.spawn?.(async (cx) => { await setSetting("quota_pin", value); cx.notify?.(); });
  }

  render(_cx) {
    const t = theme(), now = Date.now(), pin = setting("quota_pin");
    const bar = (id, w, old) => h_flex().id(id).h(22).gap(8).items_center().tooltip(windowTip(w))
      .child(div().w(22).flex_none().text_size(11.5).text_color(t.muted).child(w.label))
      .child(div().w(BAR_W).flex_none().h(5).rounded(3).bg(fill(t, 3)).relative()
        .child(div().absolute().left(0).top(0).h(5).w(Math.round(BAR_W * Math.max(0, Math.min(100, w.left)) / 100)).rounded(3).bg(w.left < 20 ? t.blocked : old ? t.muted : t.foreground)))
      .child(div().w(58).flex_none().text_size(11.5).text_color(w.left < 20 ? t.blocked : t.foreground).child(`${w.left}% left`))
      .child(div().w(54).flex_none().text_size(11).text_color(t.muted).child(w.resets_in ?? ""));
    const pinTip = (on, value) => (value === "auto" ? (on ? "The top bar shows the account of the agent on screen" : "Make the top bar show the account of the agent on screen")
      : on ? "The top bar always shows this account" : "Always show this account in the top bar");
    const pinButton = (id, on, value) => div().id(id).tooltip(pinTip(on, value)).h(20).px(8).flex().items_center().rounded(6).text_size(11).font_weight(500)
      .text_color(on ? onColor(t.accent, t) : t.muted).bg(on ? t.accent : fill(t, 2))
      .when(!on, (el) => el.hover((s) => s.text_color(t.foreground)))
      .on_click((_e, cx) => this.pin(value, cx)).child(value === "auto" ? (on ? "Following" : "Follow") : on ? "Pinned" : "Pin");
    const block = (l) => {
      const old = stale(l, now);
      const el = v_flex().id(`card-${l.agent}`).w_full().pb(12)
        .child(h_flex().h(34).gap(8).items_center()
          .child(rings(t, l, 18, now))
          .child(div().flex_1().min_w(0).truncate().text_size(13).font_semibold().text_color(t.foreground)
            .child((NAMES[l.agent] ?? l.agent) + oldText(l, now)))
          .when(!ALONE, (r) => r.child(pinButton(`pin-${l.agent}`, pin === l.agent, l.agent))));
      if (l.windows?.length) el.children([...l.windows].sort((a, b) => a.minutes - b.minutes).map((w) => bar(`bar-${l.agent}-${w.minutes}`, w, old)));
      else el.child(div().h(22).text_size(11.5).text_color(t.muted).truncate().child(l.why === "statusline-off" ? "Off: Claude Code tells its limits to a status line only" : "No reading yet"));
      if (canTurnOn(l)) {
        const st = shared(KEY_TURNING) ?? {};
        el.child(v_flex().id("quota-turn-on").h(TURN_ON_H).gap(4).justify_center()
          .child(h_flex().gap(8).items_center()
            .child(div().id("quota-turn-on-btn").h(24).px(10).flex().items_center().rounded(7).text_size(12).font_weight(500)
              .text_color(onColor(t.accent, t)).bg(t.accent).when(!st.busy, (b) => b.hover((x) => x.opacity(0.85)))
              .tooltip("Puts Flockbook's status line in Claude Code's settings (~/.claude/settings.json, a backup first). Your own status line still shows.")
              .on_click((_e, cx) => cx?.spawn?.((cx) => turnOnStatusLine(cx))).child(st.busy ? "Turning on…" : "Turn on"))
            .child(div().flex_1().min_w(0).truncate().text_size(11).text_color(t.muted).child("Your own status line stays")))
          .child(div().truncate().text_size(11).text_color(st.error ? t.blocked : t.muted)
            .child(st.error ?? (st.done ? "On. Numbers show after Claude Code's next reply." : "Numbers show after Claude Code's next reply"))));
      }
      for (const m of l.models ?? []) {
        el.child(div().h(22).flex().items_center().text_size(11.5).text_color(t.muted).truncate().child(m.name ?? m.id));
        el.children((m.windows ?? []).map((w) => bar(`bar-${l.agent}-${m.id}-${w.minutes}`, w, (m.age ?? 0) > staleAfter(l))));
      }
      return el;
    };
    const lines = quotaLines();
    return v_flex().id("quota-card").size_full().px(14).pt(12).pb(8)
      .child(h_flex().h(30).items_center()
        .child(div().flex_1().text_size(13.5).font_semibold().text_color(t.foreground).child("Usage left"))
        .child(div().text_size(11).text_color(t.muted).child("as each provider reports it"))
        .when(ALONE, (r) => r.child(div().id("quota-close").ml(8).w(22).h(22).flex().items_center().justify_center().rounded(11)
          .text_size(13).text_color(t.muted).hover((s) => s.bg(t.hover).text_color(t.foreground)).tooltip("Close")
          .on_mouse_down("left", (_e, cx) => cx.stop_propagation?.())
          .on_click(() => this.shut()).child("×"))))
      .child(div().id("quota-legend").h(LEGEND_H).truncate().text_size(11).text_color(t.muted).child("Bar: what is left · time: until it starts again"))
      .children(lines.map(block))
      .when(!lines.length, (el) => el.child(div().id("quota-empty").py(8).text_size(12).text_color(t.muted).child(emptyText())))
      .when(!ALONE, (el) => el.child(div().h(1).my(4).bg(t.border)))
      .when(!ALONE, (el) => el.child(h_flex().id("pin-auto-row").h(30).gap(8).items_center()
        .child(div().flex_1().min_w(0).truncate().text_size(12).text_color(t.muted).child("Top bar: the agent on screen").tooltip("The top bar shows the account of the agent on screen"))
        .child(pinButton("pin-auto", pin === "auto", "auto"))));
  }
}

// The card with no account: the helper has no `quota` (none there, or one too old), or it found no account.
const INSTALL = "curl -fsSL https://github.com/minchenlee/flockbook/releases/latest/download/install.sh | sh";
export function emptyText() {
  const p = sidecar.helperProblem();
  if (p && p !== "protocol") return `Install the Flockbook helper to see usage here: ${INSTALL}${ALONE ? " -s -- --helper-only" : ""}`;
  if (p === "protocol" || shared(KEY_QUOTA)?.on === false) return "The Flockbook helper is too old to read usage. Update it to see it here.";
  return "No Claude Code or Codex account was found on this computer.";
}

// For the settings: a line for each account the helper found, "" when it found none or was not asked.
export function quotaAbout() {
  return quotaLines().map((l) => `${NAMES[l.agent] ?? l.agent}: ${quotaText(l)}`).join("\n");
}
