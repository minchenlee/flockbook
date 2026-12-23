// The command palette (palette.js): what it lists, how typing narrows it, the keys, and the setting.
import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { fake, log, reset } from "./stub/herdr.mjs";
import { textOf, byId } from "./stub/ui.mjs";
import { fakeCx } from "./fake-cx.mjs";
import { agent, space } from "./fixtures.mjs";
import { PaletteView, score, matches, entries, grouped, windowOf, groupOf, resourceEntry, COMMANDS, ROW_H, HEAD_H, SHOWN } from "../mods/flockbook/palette.js";
import { togglePalette, KEY_PALETTE } from "../mods/flockbook/state.js";
import { command } from "../mods/flockbook/top.js";
import { parseConfig, KEY_CONFIG } from "../mods/flockbook/config.js";
import * as sidecar from "../mods/flockbook/sidecar.js";

const tab = (id, index, extra = {}) => ({ id, index, name: String(index), named: false, active: false, status: null, panes: 1, zoomed: false, settled: false, settled_at: null, changed_at: null, working_since: null, ...extra });
const jl = (...lines) => ({ code: 0, stdout: lines.map((l) => JSON.stringify(l)).join("\n") + "\n", stderr: "" });
const header = (cmd) => ({ type: "header", protocol: 1, sidecar: "0.1.0", cmd });

beforeEach(() => {
  reset(); sidecar.forgetCommands();
  fake.spaces = [
    space("sp1", { name: "app", tabs: [tab("tb-t1", 1, { active: true, status: "working", name: "api server", named: true }), tab("tb-x", 2, { settled: true })] }),
    space("sp2", { name: "docs", active: false, tabs: [tab("tb-t3", 1, { status: "blocked", name: "release notes", named: true })] }),
  ];
  fake.agents = [agent("t1", "working"), agent("t3", "blocked", { space: "sp2" })];
  fake.layout = { id: "root", children: [{ id: "sidebar" }, { id: "screen", active: "chat" }] };
  fake.exec = (_c, args) => {
    if (args[0] === "version") return jl(header("version"), { type: "version", commands: ["feed", "resources"] }, { type: "end", ok: true });
    if (args[0] === "resources") return jl(header("resources"), { type: "res", kind: "pr", title: "Fix the login flow", target: "https://github.com/a/b/pull/7", last_ts: 2 }, { type: "res", kind: "cmd", title: "", target: "npm test", last_ts: 3 }, { type: "end", ok: true });
    return jl(header(args[0]), { type: "end", ok: true });
  };
});

test("score: letters in order, word starts and runs count more; no match is null", () => {
  assert.equal(score("Overview", "xyz"), null);
  assert.equal(score("anything", ""), 0);
  assert.ok(score("release notes", "rn") > score("turn around", "rn"), "word starts over letters inside words");
  assert.ok(score("api server", "api") > score("a pretty idea", "api"), "side by side over spread out");
  assert.ok(score("Needs you", "NEEDS") != null, "case ignored");
});

test("what it lists: every tab that is not put away, the workspaces, the commands", () => {
  const all = entries();
  assert.deepEqual(all.filter((e) => e.kind === "tab").map((e) => [e.title, e.sub]), [["release notes", "docs · Claude Code"], ["api server", "app · Claude Code"]], "the one that waits first, the one on screen last");
  assert.deepEqual(all.filter((e) => e.kind === "space").map((e) => e.title), ["app", "docs"]);
  assert.ok(all.some((e) => e.id === "cmd-needs") && all.some((e) => e.id === "cmd-tab.new"));
  assert.ok(!all.some((e) => e.id === "cmd-usage"), "no account found: no Usage row");
  assert.deepEqual(matches(all, "rel").map((e) => e.title)[0], "release notes");
  assert.equal(matches(all, "docs")[0].title, "docs", "a title match comes before a match in the small line");
  assert.deepEqual(matches(all, "zzzz"), []);
  // A word's letters come from the title or from the small line, never from both.
  const link = { id: "res-9", kind: "link", title: "SameSite cookies explained", sub: "https://web.dev/samesite-cookies-explained" };
  assert.deepEqual(matches([link], "new"), [], "n and e from the title, w from the address: not a match");
  assert.deepEqual(matches([link], "web").length, 1);
  const slow = { id: "session-1", kind: "session", title: "Why is the nightly build slow?", sub: "History · ~/w/shop" };
  assert.equal(matches([slow, link], "web")[0], link, "the word as it stands in the address, over its letters picked from three words of a title");
  assert.deepEqual(matches([link], "cookies web").length, 1, "two words: one in the title, one in the address");
  assert.equal(matches(all, "rel no")[0].title, "release notes");
  assert.equal(matches(all, "notes docs")[0].title, "release notes", "a word for the tab, a word for its workspace");
});

test("⌘K opens it, again closes it; off in the settings: nothing opens", () => {
  command("palette");
  assert.deepEqual(log.overlays.at(-1).props, { view: "palette" });
  assert.ok(fake.shared[KEY_PALETTE]);
  togglePalette();
  assert.equal(fake.shared[KEY_PALETTE], null);
  const n = log.overlays.length;
  fake.shared[KEY_CONFIG] = parseConfig(JSON.stringify({ palette: "off" }));
  togglePalette();
  assert.equal(log.overlays.length, n);
});

test("typing narrows; Down and Enter go to a tab of another workspace", async () => {
  const v = new PaletteView(fakeCx());
  await new Promise((r) => setTimeout(r, 10));
  let el = v.render(fakeCx());
  assert.ok(byId(el, "pal-tab-tb-t1") && byId(el, "pal-space-sp1"));
  assert.match(textOf(el), /1 of \d+/);
  v.input.set_value("pull");
  el = v.render(fakeCx());
  assert.match(textOf(byId(el, "palette-list")), /Fix the login flow/, "the shown agent's pull request, by its address");
  assert.doesNotMatch(textOf(byId(el, "palette-list")), /npm test/, "a command the agent ran is not listed");
  v.input.set_value("notes");
  v.at = 0;
  el = v.render(fakeCx());
  byId(el, "palette")._h.on_key_down({ key: "down" }, fakeCx());
  byId(el, "palette")._h.on_key_down({ key: "up" }, fakeCx());
  assert.equal(v.rows()[v.at].title, "release notes");
  v.go(v.rows()[v.at], fakeCx());
  assert.deepEqual(log.run.slice(-3), [["space.select", { id: "sp2" }], ["tab.select", { id: "tb-t3" }], ["layout.select", { stack: "screen", child: "chat" }]]);
});

test("a command row runs the command", () => {
  const v = new PaletteView(fakeCx());
  v.go(entries().find((e) => e.id === "cmd-overview"), fakeCx());
  assert.deepEqual(log.run.at(-1), ["layout.select", { stack: "screen", child: "overview" }]);
  v.go(entries().find((e) => e.id === "cmd-tab.new"), fakeCx());
  assert.deepEqual(log.run.at(-1), ["tab.new", {}]);
});

test("the rows under headers: each kind by its name; typed, the best match's group first", () => {
  const pr = { id: "res-0", kind: "pr", title: "Release checklist", sub: "https://github.com/a/b/pull/7" };
  const old = { id: "session-claude-1", kind: "session", title: "Write the release notes", sub: "History · ~/w/docs" };
  const all = entries([pr, old]);
  assert.deepEqual([...new Set(grouped(all, "").map(groupOf))], ["Tabs", "Workspaces", "Commands", "This agent's links and files", "History"]);
  const rel = grouped(all, "rel");
  assert.equal(rel[0].title, matches(all, "rel")[0].title, "the first row is the best match of all");
  const groups = rel.map(groupOf);
  assert.deepEqual(groups, [...groups].sort((a, b) => groups.indexOf(a) - groups.indexOf(b)), "a group's rows are together");
  // What is drawn: headers and rows in the height of SHOWN rows, the chosen row and its header among them.
  const height = (w) => w.reduce((n, x) => n + (x.head ? HEAD_H : ROW_H), 0);
  const list = grouped(all, "");
  for (const at of [0, 3, list.length - 1]) {
    const w = windowOf(list, at);
    assert.ok(height(w) <= SHOWN * ROW_H);
    assert.ok(w.some((x) => x.i === at), `row ${at} is drawn`);
    assert.ok(!w.at(-1).head, "no header alone at the end");
  }
  assert.deepEqual(windowOf(list, 0)[0], { head: "Tabs" });
  // Moving down: the window stays until the choice reaches its last row, then moves one row at a time.
  let w0 = windowOf(list, 0), rowsIn = (w) => w.filter((x) => x.e).map((x) => x.i);
  const last = rowsIn(w0).at(-1);
  const w1 = windowOf(list, last, w0.top);
  assert.equal(w1.top, w0.top, "the last drawn row is chosen: nothing moves");
  const w2 = windowOf(list, last + 1, w1.top);
  assert.ok(w2.top > w0.top && rowsIn(w2).at(-1) === last + 1, "one past it: the window moves and the row is the last one");
  const w3 = windowOf(list, last, w2.top);
  assert.equal(w3.top, w2.top, "back up inside the window: nothing moves");
  assert.deepEqual(windowOf([], 0), []);
  const v = new PaletteView(fakeCx());
  const el = v.render(fakeCx());
  assert.ok(byId(el, "pal-head-Tabs") && byId(el, "pal-head-Workspaces"));
  v.input.set_value("overv");
  assert.equal(textOf(byId(v.render(fakeCx()), "pal-head-Commands")), "Commands");
});

test("a pull request is found by its number, its repository and by \"pull request\" or \"pr\"", () => {
  const pr = resourceEntry({ kind: "pr", title: "Fix the login flow", target: "https://github.com/acme/shop/pull/12" }, 0, "hc:t1", () => {});
  const link = { id: "l", kind: "link", title: "Playwright report", sub: "https://ci.example/run/9" };
  assert.equal(pr.sub, "#12 · acme/shop");
  const titles = (typed) => matches([link, pr], typed).map((e) => e.title);
  assert.deepEqual(titles("#12"), ["Fix the login flow"]);
  assert.deepEqual(titles("pull request"), ["Fix the login flow"]);
  assert.deepEqual(titles("acme"), ["Fix the login flow"]);
  assert.equal(titles("pr")[0], "Fix the login flow", "\"pr\": the pull request first");
  assert.deepEqual(titles("pull"), ["Fix the login flow"]);
  const other = resourceEntry({ kind: "link", title: "Docs", target: "https://x.dev/docs" }, 1, null, () => {});
  assert.equal(other.sub, "https://x.dev/docs");
});

test("each command has its own icon; a workspace's small line says its folder and tabs", () => {
  const kinds = new Set(COMMANDS.map((c) => c.icon));
  assert.ok(kinds.size >= COMMANDS.length - 2, "nearly one icon each");
  const sp = entries().filter((e) => e.kind === "space");
  assert.ok(sp.every((e) => e.sub !== "Workspace"), sp.map((e) => e.sub).join(", "));
  assert.match(sp[0].sub, /1 tab/);
});

test("History rows: before typing, the newest few a person sat at; typed, runs too; one with no message never", async () => {
  const s = (id, title, extra = {}) => ({ type: "session", agent: "codex", id, cwd: "/Users/min/w/app", title, at: 1, path: `/logs/${id}`, auto: false, ...extra });
  const sessions = [
    ...Array.from({ length: 45 }, (_, i) => s(`01a29e85-${i}`, null)),
    s("run", "Nightly summary run", { auto: true }),
    ...Array.from({ length: 7 }, (_, i) => s(`talk-${i}`, `Talk number ${i}`)),
  ];
  const exec = fake.exec;
  fake.exec = (c, args) => {
    if (args[0] === "version") return jl(header("version"), { type: "version", commands: ["history"] }, { type: "end", ok: true });
    // As the helper does: only the newest `--limit` of them.
    if (args[0] === "history") return jl(header("history"), ...sessions.slice(0, Number(args[args.indexOf("--limit") + 1])), { type: "end", ok: true });
    return exec(c, args);
  };
  const v = new PaletteView(fakeCx());
  await new Promise((r) => setTimeout(r, 10));
  const titles = () => v.rows().filter((e) => e.kind === "session").map((e) => e.title);
  assert.deepEqual(titles(), [0, 1, 2, 3, 4].map((i) => `Talk number ${i}`));
  assert.equal(groupOf(v.rows()[0]), "Tabs", "a tab is still the first row");
  v.input.set_value("talk number");
  assert.equal(titles().length, 7, "a search finds the older ones");
  v.input.set_value("nightly");
  assert.deepEqual(titles(), ["Nightly summary run"], "and a run no one sat at");
  v.input.set_value("message");
  assert.deepEqual(titles(), [], "no \"(no message)\" row");
});
