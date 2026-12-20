// The quota left (quota.js): the helper's `quota` lines, the rings, the Overview row, the settings, the notice.
import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { fake, log, reset } from "./stub/herdr.mjs";
import { textOf, byId } from "./stub/ui.mjs";
import { fakeCx } from "./fake-cx.mjs";
import { agent, space } from "./fixtures.mjs";
import { turnOnStatusLine, canTurnOn, quotaMark, agoText, oldText, windowTip, QuotaCard, pinnedLine, cardHeight, pollQuota, forgetQuota, quotaLines, quotaFor, quotaText, quotaTip, ringsOf, step, rings, stale, tell, KEY_QUOTA } from "../mods/flockbook/quota.js";
import { parseConfig, KEY_CONFIG } from "../mods/flockbook/config.js";
import { OverviewView } from "../mods/flockbook/overview.js";
import { TopView } from "../mods/flockbook/top.js";
import { SettingsView } from "../mods/flockbook/settings.js";
import * as sidecar from "../mods/flockbook/sidecar.js";

const jl = (...lines) => ({ code: 0, stdout: lines.map((l) => JSON.stringify(l)).join("\n") + "\n", stderr: "" });
const header = (cmd) => ({ type: "header", protocol: 1, sidecar: "0.1.0", cmd });
const end = { type: "end", ok: true };
const t = new Proxy({}, { get: (_t, k) => `#${k}` });
const win = (minutes, label, left, extra = {}) => ({ minutes, label, used: 100 - left, left, level: left <= 5 ? 5 : left <= 10 ? 10 : left <= 20 ? 20 : null, resets_at: 1000 + minutes, resets_in: "2h", ...extra });
const claude = (five, week, extra = {}) => ({ type: "quota", agent: "claude", source: "statusline", at: 1, age: 4, tightest: 300, windows: [win(300, "5h", five), win(10080, "7d", week)], ...extra });
const codexOff = { type: "quota", agent: "codex", source: "none", why: "no-reading", windows: [] };
const tab = (id, index, extra = {}) => ({ id, index, name: String(index), named: false, active: false, status: null, panes: 1, zoomed: false, settled: false, settled_at: null, changed_at: null, working_since: null, ...extra });

let lines, asked, commands, file;
const config = (file) => { fake.shared[KEY_CONFIG] = parseConfig(JSON.stringify(file)); };
beforeEach(() => {
  reset(); forgetQuota(); sidecar.forgetCommands();
  lines = [claude(15, 81), codexOff]; asked = 0; commands = ["feed", "quota"];
  fake.exec = (_c, args) => {
    if (args[0] === "version") return jl(header("version"), { type: "version", commands }, end);
    if (args[0] === "quota") { asked++; return jl(header("quota"), ...lines, end); }
    return jl(header(args[0]), end);
  };
  fake.spaces = [space("sp1", { tabs: [tab("tb-t1", 1, { active: true, status: "working" })] })];
  fake.agents = [agent("t1", "working")];
  fake.layout = { id: "root", traffic_lights: [18, 22], children: [{ id: "sidebar", hidden: true }, { id: "screen", active: "chat" }] };
});

test("one ask a minute over every copy; the lines by agent", async () => {
  await pollQuota(fakeCx(), false, 1_000_000);
  await pollQuota(fakeCx(), false, 1_030_000);
  assert.equal(asked, 1);
  assert.deepEqual(quotaLines().map((l) => l.agent), ["claude", "codex"]);
  assert.equal(quotaFor(agent("t1", "idle")).agent, "claude");
  assert.equal(quotaFor(agent("t3", "idle", { program: { key: "codex" } })), null, "Codex has no reading: nothing to draw");
  assert.equal(quotaFor(agent("t4", "idle", { program: { key: "pi" } })), null);
  await pollQuota(fakeCx(), false, 1_061_000);
  assert.equal(asked, 2);
});

test("off in the settings: the helper is not asked and nothing shows", async () => {
  await pollQuota(fakeCx(), true);
  config({ quota: "off" });
  await pollQuota(fakeCx(), true);
  assert.equal(asked, 1);
  assert.equal(fake.shared[KEY_QUOTA], null);
  assert.deepEqual(quotaLines(), []);
  assert.equal(byId(new TopView(fakeCx()).render(fakeCx()), "quota-mark"), null);
  assert.equal(byId(new OverviewView(fakeCx()).render(fakeCx()), "quota-row"), null);
});

test("an older helper without the command: nothing shows", async () => {
  commands = ["feed"];
  await pollQuota(fakeCx(), true);
  assert.equal(asked, 0);
  assert.deepEqual(quotaLines(), []);
});

test("the words", () => {
  assert.equal(quotaText(claude(15, 81)), "5h 15% left · 7d 81% left");
  assert.match(quotaText({ agent: "claude", why: "statusline-off", windows: [] }), /^not turned on/);
  assert.equal(quotaText(codexOff), "no reading yet");
  assert.equal(quotaTip(claude(15, 81)), "Claude Code: 5h 15% left (again in 2h), 7d 81% left (again in 2h)");
  fake.shared[KEY_QUOTA] = { on: true, by: {}, got: 0 };
  assert.match(quotaTip(claude(15, 81, { age: 1200 }), 0), /Read 20 min ago$/);
  assert.deepEqual([20, 5340, 7200, 100 * 3600, 3 * 86400].map(agoText), ["1 min", "89 min", "2h", "4d", "3d"]);
  assert.equal(oldText(claude(15, 81, { age: 7200 }), 0), " · read 2h ago", "an old reading says how old, not only that it is old");
  assert.equal(oldText(claude(15, 81, { age: 30 }), 0), "");
  assert.equal(windowTip(win(300, "5h", 14)), "5-hour limit: 14% left. Starts again in 2h.");
  assert.equal(windowTip({ ...win(10080, "7d", 63), resets_in: null }), "7-day limit: 63% left.");
  assert.equal(stale(claude(15, 81, { age: 30 }), 0), false);
  assert.equal(stale(claude(15, 81, { age: 30 }), 600_000), true, "the time since the helper answered counts too");
});

test("rings: the week outside, five hours inside; the arc is the share left, to 5%", () => {
  const r = ringsOf(claude(15, 81));
  assert.deepEqual([r.outer.minutes, r.inner.minutes], [10080, 300]);
  assert.deepEqual(ringsOf({ windows: [win(10080, "7d", 40)] }), { outer: win(10080, "7d", 40), inner: null });
  assert.deepEqual(ringsOf({ windows: [] }), { outer: null, inner: null });
  assert.deepEqual([step(0), step(1), step(13), step(96), step(99), step(100)], [0, 5, 15, 95, 95, 100]);
  const el = rings(t, claude(15, 81), 18, 0);
  const paths = (id) => byId(el, id).kids.map((k) => [k._a.path.split("/").pop(), k._a.text_color]);
  assert.deepEqual(paths("quota-outer"), [["ring-o-100.svg", "#border"], ["ring-o-80.svg", "#foreground"]]);
  assert.deepEqual(paths("quota-inner"), [["ring-i-100.svg", "#border"], ["ring-i-15.svg", "#blocked"]], "under 20% left: orange");
});

test("the top bar's mark and the Overview's row", async () => {
  await pollQuota(fakeCx(), true);
  const top = new TopView(fakeCx()).render(fakeCx());
  assert.ok(byId(top, "quota-mark"));
  assert.match(byId(top, "quota-mark")._a.tooltip, /5h 15% left/);
  byId(top, "quota-mark")._h.on_click({}, fakeCx());
  assert.deepEqual(log.overlays.at(-1).props, { view: "quota" }, "a click opens the card");
  const ov = new OverviewView(fakeCx()).render(fakeCx());
  assert.match(textOf(byId(ov, "quota-claude")), /Claude Code.*5h 15% left · 7d 81% left/s);
  assert.equal(byId(ov, "quota-codex"), null, "no reading, no card");
});

test("the settings: Usage and its notice; the notice row hides with Usage off", async () => {
  await pollQuota(fakeCx(), true);
  const v = new SettingsView(fakeCx());
  let el = v.render(fakeCx());
  assert.match(textOf(byId(el, "set-quota")), /Codex: no reading yet/);
  assert.ok(byId(el, "set-quota_notice"));
  config({ quota: "off" });
  el = v.render(fakeCx());
  assert.ok(byId(el, "set-quota"));
  assert.equal(byId(el, "set-quota_notice"), null);
});

test("the notice: once a level, again when lower, again after the window starts over; not when off or old", () => {
  const by = (five, extra) => ({ claude: claude(five, 81, extra) });
  tell(by(30)); assert.equal(log.notify.length, 0);
  tell(by(18)); tell(by(16));
  assert.equal(log.notify.length, 1);
  assert.match(log.notify[0].title, /Claude Code: 18% of the 5h limit left/);
  tell(by(9)); assert.equal(log.notify.length, 2);
  tell(by(12)); assert.equal(log.notify.length, 2, "back up a level: no new notice");
  tell(by(4)); assert.equal(log.notify.length, 3);
  const next = claude(4, 81); next.windows[0].resets_at = 99999;
  tell({ claude: next }); assert.equal(log.notify.length, 4, "a new window");
  const other = claude(3, 81, { age: 5000 }); other.windows[0].resets_at = 5;
  tell({ claude: other }); assert.equal(log.notify.length, 4, "an old reading tells nothing");
  config({ quota_notice: "off" });
  const again = claude(2, 81); again.windows[0].resets_at = 7;
  tell({ claude: again }); assert.equal(log.notify.length, 4);
});

test("the pin: the shown agent's account, or the one picked on the card", async () => {
  lines = [claude(15, 81), { type: "quota", agent: "codex", source: "rollout", age: 3, windows: [win(300, "5h", 60)],
    models: [{ id: "codex_bengalfox", name: null, age: 3, windows: [win(300, "5h", 7)] }] }];
  await pollQuota(fakeCx(), true);
  const codexAgent = agent("t3", "idle", { program: { key: "codex" } });
  assert.equal(pinnedLine(agent("t1", "idle")).agent, "claude");
  assert.equal(pinnedLine(codexAgent).agent, "codex");
  assert.equal(pinnedLine(null).agent, "claude", "no agent shown: the first with a reading");
  const card = new QuotaCard(fakeCx());
  let el = card.render(fakeCx());
  assert.match(textOf(byId(el, "card-claude")), /Claude Code.*5h.*15% left.*7d.*81% left/s);
  assert.match(textOf(byId(el, "card-codex")), /Codex.*60% left.*codex_bengalfox.*7% left/s);
  assert.equal(textOf(byId(el, "pin-auto")), "Following");
  assert.match(textOf(byId(el, "quota-legend")), /what is left/);
  assert.match(byId(el, "bar-claude-300")._a.tooltip, /^5-hour limit: 15% left\. Starts again in/);
  assert.match(byId(el, "pin-codex")._a.tooltip, /Always show this account/);
  config({});
  file = "{}\n";
  fake.readText = () => file;
  fake.writeText = (_p, text) => { file = text; return null; };
  byId(el, "pin-codex")._h.on_click({}, fakeCx());
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(JSON.parse(file).quota_pin, "codex");
  assert.equal(pinnedLine(agent("t1", "idle")).agent, "codex", "pinned: not the shown agent's");
  el = card.render(fakeCx());
  assert.equal(textOf(byId(el, "pin-codex")), "Pinned");
  assert.equal(textOf(byId(el, "pin-auto")), "Follow");
  assert.ok(cardHeight() > 200);
});

test("following: a Claude Code tab with no reading shows Claude's empty rings, never Codex's", async () => {
  lines = [{ type: "quota", agent: "claude", source: "none", why: "statusline-off", windows: [] },
    { type: "quota", agent: "codex", source: "rollout", age: 3, windows: [win(300, "5h", 60)] }];
  await pollQuota(fakeCx(), true);
  assert.equal(pinnedLine(agent("t1", "idle")).agent, "claude");
  assert.equal(pinnedLine(agent("t3", "idle", { program: { key: "codex" } })).agent, "codex");
  assert.equal(pinnedLine(agent("t4", "idle", { program: { key: "pi" } })).agent, "codex", "another agent: the first with a reading");
  const mark = quotaMark(t, agent("t1", "idle"));
  assert.equal(textOf(byId(mark, "quota-mark-name")), "Claude", "the mark says whose rings they are");
  assert.equal(byId(mark, "quota-outer").kids.filter(Boolean).length, 1, "the track alone: no numbers of another account");
});

test("The top bar's mark opens the card under the bar, its right edge by the mark", async () => {
  lines = [claude(70, 90)];
  await pollQuota(fakeCx(), true);
  const mark = quotaMark(t, agent("t1", "idle"));
  log.overlays.length = 0;
  mark._h.on_click({ position: { x: 900, y: 28 } }, fakeCx());
  const spec = log.overlays.at(-1);
  assert.equal(spec.at.y, 52, "under the bar's capsules, not over them");
  assert.ok(spec.at.x + spec.width > 900 && spec.at.x + spec.width <= 930, "right edge just past the mark");
  mark._h.on_click({}, fakeCx());
  assert.equal(log.overlays.at(-1).at, "pointer", "no position: at the pointer, as before");
});

test("Turn on: the card asks the helper to put the status line in, then reads again", async () => {
  lines = [{ type: "quota", agent: "claude", source: "none", why: "statusline-off", windows: [] }];
  commands = ["feed", "quota", "statusline"];
  const calls = [];
  const before = fake.exec;
  fake.exec = (c, args) => {
    if (args[0] === "statusline") { calls.push(args[1]); lines = [claude(70, 90)]; return jl(header("statusline"), { type: "statusline", state: "on", backup: "/h/.claude/settings.json.flockbook-statusline-1.bak" }, end); }
    return before(c, args);
  };
  await pollQuota(fakeCx(), true);
  assert.ok(canTurnOn(quotaLines()[0]));
  const card = new QuotaCard(fakeCx());
  let el = card.render(fakeCx());
  assert.equal(textOf(byId(el, "quota-turn-on-btn")), "Turn on");
  assert.ok(cardHeight() >= 12 + 30 + 18 + 34 + 22 + 52 + 12, "room for the button");
  await turnOnStatusLine(fakeCx());
  assert.deepEqual(calls, ["on"]);
  assert.equal(quotaLines()[0].windows.length, 2, "read again at once");
  el = card.render(fakeCx());
  assert.equal(byId(el, "quota-turn-on"), null, "on: the button goes, the bars show");
  assert.ok(log.notify?.some?.((n) => /usage is on/.test(n.title)) ?? true);
});

test("an old Codex reading still tells while its window has not started again", async () => {
  config({});
  const now = 2_000_000_000_000;
  const notes = [];
  const was = log.notify;
  tell({ codex: { agent: "codex", source: "rollout", age: 5400, windows: [{ minutes: 10080, label: "7d", left: 12, level: 20, resets_at: now / 1000 + 86400, resets_in: "1d" }] } }, now);
  tell({ claude: { agent: "claude", source: "statusline", age: 5400, windows: [{ minutes: 300, label: "5h", left: 8, level: 10, resets_at: now / 1000 - 10 }] } }, now);
  const told = fake.shared["flockbook.quota.told"] ?? {};
  assert.ok(told["codex/10080"], "12% of the week left: told, though read 90 min ago");
  assert.equal(told["claude/300"], undefined, "its window started again since: the old number says nothing");
  assert.equal(stale({ source: "rollout", age: 1800 }), false, "Codex: half an hour old is not old");
  assert.equal(stale({ source: "statusline", age: 1800 }), true);
  void notes; void was;
});
