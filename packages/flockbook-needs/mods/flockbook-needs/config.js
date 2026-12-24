// Flockbook settings: <appHome>/flockbook/config.json, set in the Flockbook settings dialog.
// {"check_updates": true, "status_row": "show", "remote_helper": "ask", "text_size": "default", "summaries": "off",
// "summary_by": "own", "summary_model": "", "quota": "on", "quota_notice": "on", "quota_pin": "auto"}. A missing file or key is the default;
// the install never creates the file. A file that is not JSON is the defaults too, and is left alone
// (the screen says so). The helper reads the same file (the mod passes --home) for check_updates and
// remote_helper. Kept in shared(), so every copy of this mod redraws when one changes it.
import { appHome, readTextFile, writeTextFile, shared, setShared, notify } from "herdr";
import * as sidecar from "./sidecar.js";

export const KEY_CONFIG = "flockbook.config";    // { file, bad, text }: the parsed file, and the text it was read from
export const KEY_UPDATE = "flockbook.update";    // the helper's last `update` line
const KEY_UPDATE_AT = "flockbook.update.at";     // when the mod last asked (ms)
const KEY_UPDATE_SEEN = "flockbook.update.seen"; // the version whose line was seen in the open sidebar
export const DEFAULTS = { check_updates: true, status_row: "show", remote_helper: "ask", phone_read_only: false, text_size: "default", summaries: "off", summary_by: "own", summary_model: "", quota: "on", quota_notice: "on", quota_pin: "auto", palette: "on", history: "on", pr_status: "on", compact_workspaces: "off", expandable_workspaces: "off", highlight_workspaces: "off" };
export const CHOICES = { check_updates: [true, false], status_row: ["show", "hide"], remote_helper: ["ask", "never"], phone_read_only: [false, true], text_size: ["small", "default", "large"], summaries: ["off", "on"], summary_by: ["own", "claude", "codex", "pi"], quota: ["on", "off"], quota_notice: ["on", "off"], quota_pin: ["auto", "claude", "codex"], palette: ["on", "off"], history: ["on", "off"], pr_status: ["on", "off"], compact_workspaces: ["off", "on"], expandable_workspaces: ["off", "on"], highlight_workspaces: ["off", "on"] };
// The settings that are a line of text, not one of a few choices.
const TEXTS = ["summary_model"];
// The chat's text size (text_size) over the default 16 px: messages, code boxes and tables follow it.
const TEXT_PX = { small: 14, default: 16, large: 18 };
export const textScale = () => TEXT_PX[setting("text_size")] / 16;
const TEXT_NAME = { small: "Small", default: "Default", large: "Large" };
// The text-smaller / text-larger / text-default keys: one step along Small, Default, Large (no wrap).
export async function stepTextSize(c) {
  const order = CHOICES.text_size, i = order.indexOf(setting("text_size"));
  const to = c === "text-default" ? "default" : order[Math.max(0, Math.min(order.length - 1, i + (c === "text-larger" ? 1 : -1)))];
  if (to === order[i]) return false;
  const ok = await setSetting("text_size", to);
  if (ok) notify({ title: `Chat text: ${TEXT_NAME[to]}`, level: "info", timeout: 1500 });
  return ok;
}
export const configPath = () => `${appHome()}/flockbook/config.json`;

export function parseConfig(text) {
  if (text == null) return { file: {}, bad: false, text: null };
  try {
    const v = JSON.parse(text);
    if (v && typeof v === "object" && !Array.isArray(v)) return { file: v, bad: false, text };
  } catch { /* not JSON */ }
  return { file: {}, bad: true, text };
}

export function setting(key) {
  const v = shared(KEY_CONFIG)?.file?.[key];
  if (TEXTS.includes(key)) return typeof v === "string" ? v.trim() : DEFAULTS[key];
  return CHOICES[key].includes(v) ? v : DEFAULTS[key];
}
export const configBad = () => shared(KEY_CONFIG)?.bad === true;

// Reads the file again (someone may have edited it); shares it only when it changed.
export async function loadConfig() {
  let text = null;
  try { text = await readTextFile(configPath()); } catch { text = null; }
  const c = parseConfig(text);
  const was = shared(KEY_CONFIG);
  if (!was || was.text !== c.text) setShared(KEY_CONFIG, c);
  return c;
}

// Sets one key and keeps the others. False when the file is not JSON (it stays as it is) or the write failed.
export async function setSetting(key, value) {
  for (let i = 0; i < 2; i++) {
    const c = await loadConfig();
    if (c.bad) return false;
    const file = { ...c.file, [key]: value };
    const text = JSON.stringify(file, null, 2) + "\n";
    // Against the text just read: a change made meanwhile is read again, not overwritten.
    try { await writeTextFile(configPath(), text, c.text); }
    catch { continue; }
    setShared(KEY_CONFIG, { file, bad: false, text });
    if (key === "check_updates") {
      setShared(KEY_UPDATE_AT, null);
      setShared(KEY_UPDATE, null);
      if (value) await pollUpdate();
    }
    return true;
  }
  return false;
}

const HOUR = 60 * 60 * 1000;
// Asks the helper whether a newer Flockbook is out, at most once an hour (it asks GitHub at most once a
// day and keeps the answer). Off: the helper is not even asked.
export async function pollUpdate(now = Date.now()) {
  const at = shared(KEY_UPDATE_AT);
  if (at != null && now - at < HOUR) return shared(KEY_UPDATE) ?? null;
  setShared(KEY_UPDATE_AT, now);
  if (!setting("check_updates")) { if (shared(KEY_UPDATE)) setShared(KEY_UPDATE, null); return null; }
  const r = await sidecar.updateCheck();
  const line = r.error ? null : r.lines.find((l) => l.type === "update") ?? null;
  setShared(KEY_UPDATE, line);
  return line;
}

// The update line to show, or null: only for a newer release that was not dismissed, and only while on.
export function updateShown() {
  const u = shared(KEY_UPDATE);
  return u?.state === "newer" && u.latest && setting("check_updates") ? u : null;
}

// The dot on the top bar's sidebar button: a line to show that the sidebar has not shown yet.
export const updateDot = () => { const u = updateShown(); return Boolean(u) && shared(KEY_UPDATE_SEEN) !== u.latest; };
// The sidebar opened (docked or floating): its line is seen, so the dot goes.
export function updateSeen() { const u = updateShown(); if (u && shared(KEY_UPDATE_SEEN) !== u.latest) setShared(KEY_UPDATE_SEEN, u.latest); }

// Not now: hidden at once; the helper keeps it hidden for that version until a newer one.
export async function dismissUpdate() {
  const u = updateShown();
  if (!u) return;
  setShared(KEY_UPDATE, { ...u, state: "dismissed" });
  await sidecar.updateCheck(u.latest);
}
