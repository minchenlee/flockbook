// The History screen (history.js): the list, the search, the folder choice, the preview, Resume and Fork.
import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { fake, log, reset } from "./stub/herdr.mjs";
import { textOf, byId } from "./stub/ui.mjs";
import { fakeCx } from "./fake-cx.mjs";
import { agent, space } from "./fixtures.mjs";
import * as H from "../mods/flockbook/history.js";
import { HistoryView, filtered, byDay, dayOf, timeOf, shortFolder, openIn, pickSession, openMap, openTabOf, SEARCH_MS } from "../mods/flockbook/history.js";
import { SideView } from "../mods/flockbook/side.js";
import { command } from "../mods/flockbook/top.js";
import { parseConfig, KEY_CONFIG } from "../mods/flockbook/config.js";
import * as sidecar from "../mods/flockbook/sidecar.js";

const jl = (...lines) => ({ code: 0, stdout: lines.map((l) => JSON.stringify(l)).join("\n") + "\n", stderr: "" });
const header = (cmd) => ({ type: "header", protocol: 1, sidecar: "0.1.0", cmd });
const end = { type: "end", ok: true };
const NOW = new Date(2027, 0, 15, 12, 0).getTime();
const S = [
  { type: "session", agent: "claude", id: "1111-aaaa", cwd: "/w/app", title: "Fix the login flow", at: NOW - 3600_000, path: "/h/.claude/projects/-w-app/1111-aaaa.jsonl", resume: ["claude", "--resume", "1111-aaaa"], fork: ["claude", "--resume", "1111-aaaa", "--fork-session"] },
  { type: "session", agent: "codex", id: "0199-bbbb", cwd: "/w/docs", title: "Write the release notes", at: NOW - 26 * 3600_000, path: "/h/.codex/sessions/2027/01/14/rollout-x.jsonl", resume: ["codex", "resume", "0199-bbbb"], fork: null },
];
let calls;
beforeEach(() => {
  reset(); sidecar.forgetCommands(); calls = [];
  fake.spaces = [space("sp1", { folder: "/w/docs", tabs: [] })];
  fake.agents = [agent("t1", "idle")];
  fake.layout = { id: "root", children: [{ id: "sidebar" }, { id: "screen", type: "stack", active: "history", children: [{ id: "history", type: "block", content: { mod: "flockbook", props: { view: "history" } } }] }] };
  fake.exec = (_c, args) => {
    calls.push(args.slice(0, -2));
    if (args[0] === "version") return jl(header("version"), { type: "version", commands: ["feed", "history", "history-show"] }, end);
    if (args[0] === "history") return jl(header("history"), ...(args.includes("--folder") ? S.filter((s) => s.cwd === args[args.indexOf("--folder") + 1]) : S), end);
    if (args[0] === "history-show") return jl(header("history-show"), { type: "shown", agent: "claude", earlier: true }, { type: "turn", role: "user", text: "Fix the login flow" }, { type: "turn", role: "assistant", text: "Done. The login works.", tools: 3 }, end);
    return jl(header(args[0]), end);
  };
});

test("the words: days, times, folders", () => {
  assert.equal(dayOf(NOW - 3600_000, NOW), "Today");
  assert.equal(dayOf(NOW - 26 * 3600_000, NOW), "Yesterday");
  assert.match(dayOf(NOW - 5 * 86_400_000, NOW), /10 Jan/);
  assert.match(dayOf(NOW - 400 * 86_400_000, NOW), /2025/);
  assert.equal(timeOf(new Date(2027, 0, 15, 9, 5).getTime()), "09:05");
  assert.equal(shortFolder("/Users/min/w/app"), "~/w/app");
  assert.equal(shortFolder("/home/min/" + "x".repeat(60)).length, 40);
});

test("search and days", () => {
  assert.deepEqual(filtered(S, "login").map((s) => s.id), ["1111-aaaa"]);
  assert.deepEqual(filtered(S, "codex DOCS").map((s) => s.id), ["0199-bbbb"]);
  assert.deepEqual(filtered(S, "zzz"), []);
  assert.deepEqual(byDay(S, NOW).map((g) => [g.day, g.items.length]), [["Today", 1], ["Yesterday", 1]]);
});

test("the list, the first one's preview, and the folder choice", async () => {
  const v = new HistoryView(fakeCx());
  await v.tick(fakeCx(), true);
  let el = v.render(fakeCx());
  assert.match(textOf(byId(el, "hist-list")), /History.*2 conversations.*Fix the login flow.*Claude Code · \/w\/app.*Write the release notes/s);
  await v.read(fakeCx(), v.current());
  await new Promise((r) => setTimeout(r, 20));
  el = v.render(fakeCx());
  assert.match(textOf(byId(el, "hist-detail")), /Fix the login flow.*Resume in a new tab.*Fork.*Copy ID.*Earlier messages are not shown.*You.*Done\. The login works\./s);
  assert.equal(byId(el, "md-hist-1111-aaa-1-0")?._a.text, "Done. The login works.", "the agent's reply is drawn as Markdown");
  assert.equal(byId(el, "md-hist-1111-aaa-0-0"), null, "what you typed stays as typed");
  assert.equal(byId(el, "hist-resume")._a.tooltip, "Opens a new tab in /w/app and runs: claude --resume 1111-aaaa");
  assert.match(byId(el, "hist-fork")._a.tooltip, /This one stays as it is/);
  assert.match(byId(el, "hist-scope-folder")._a.tooltip, /Only \/w\/docs/);
  byId(el, "hist-codex-0199-bbbb")._h.on_click({}, fakeCx());
  el = v.render(fakeCx());
  assert.equal(byId(el, "hist-fork"), null, "Codex: no Fork");
  v.scope = "all";
  v.setScope("folder", fakeCx());
  await new Promise((r) => setTimeout(r, 20));
  assert.deepEqual(v.sessions.map((s) => s.id), ["0199-bbbb"], "this folder: the shown workspace's");
  assert.ok(calls.some((c) => c[0] === "history" && c.includes("--folder") && c.includes("/w/docs")));
});

test("Resume and Fork open a new tab that runs the agent's own command in the conversation's folder", () => {
  assert.equal(openIn(S[0], S[0].resume), true);
  assert.deepEqual(log.run.at(-2), ["tab.new", { folder: "/w/app", argv: ["claude", "--resume", "1111-aaaa"], focus: true }]);
  openIn(S[0], S[0].fork);
  assert.deepEqual(log.run.at(-2)[1].argv, ["claude", "--resume", "1111-aaaa", "--fork-session"]);
  assert.equal(openIn(S[1], null), false);
});

test("not on screen: nothing is asked; off: no sidebar row, no key, nothing asked", async () => {
  fake.layout.children[1].active = "chat";
  fake.layout.children[1].children.push({ id: "chat", type: "block", content: { mod: "flockbook", props: { view: "chat" } } });
  const v = new HistoryView(fakeCx());
  await v.tick(fakeCx());
  assert.deepEqual(calls.filter((c) => String(c[0]).startsWith("history")), []);
  assert.ok(byId(new SideView(fakeCx()).render(fakeCx()), "side-history"));
  fake.shared[KEY_CONFIG] = parseConfig(JSON.stringify({ history: "off" }));
  await v.tick(fakeCx(), true);
  assert.deepEqual(calls.filter((c) => String(c[0]).startsWith("history")), []);
  assert.equal(byId(new SideView(fakeCx()).render(fakeCx()), "side-history"), null);
  const n = log.run.length;
  command("history");
  assert.equal(log.run.length, n);
  assert.match(textOf(v.render(fakeCx())), /History is off/);
});

test("a pick from the palette is shown here", async () => {
  const v = new HistoryView(fakeCx());
  await v.tick(fakeCx(), true);
  v.input.set_value("login");
  pickSession(S[1].path);
  assert.equal(v.current().id, "0199-bbbb");
  assert.equal(v.input.value(), "");
});

test("This folder follows the shown workspace", async () => {
  fake.spaces = [space("sp1", { folder: "/w/docs", tabs: [] }), space("sp2", { folder: "/w/app", active: false, tabs: [] })];
  const v = new HistoryView(fakeCx());
  v.scope = "folder";
  await v.tick(fakeCx(), true);
  assert.deepEqual(v.sessions.map((s) => s.id), ["0199-bbbb"]);
  fake.spaces[0].active = false; fake.spaces[1].active = true;
  await v.tick(fakeCx());
  assert.deepEqual(v.sessions.map((s) => s.id), ["1111-aaaa"], "the other workspace's folder is read at once, not after half a minute");
  const n = calls.filter((c) => c[0] === "history").length;
  await v.tick(fakeCx());
  assert.equal(calls.filter((c) => c[0] === "history").length, n, "and not again while nothing changed");
});

test("a conversation open in a tab now: marked Open, and Go to tab in place of Resume", async () => {
  fake.spaces = [space("sp1", { folder: "/w/app", tabs: [{ id: "tb-t1", index: 1, name: "checkout test", named: true, active: true, status: null, panes: 1, settled: false }] })];
  const exec = fake.exec;
  fake.exec = (c, args) => {
    if (args[0] === "version") return jl(header("version"), { type: "version", commands: ["feed", "history", "history-show", "glance"] }, end);
    if (args[0] === "glance") return jl(header("glance"), { type: "glance", terminal: "t1", agent: "claude", path: S[0].path }, end);
    return exec(c, args);
  };
  assert.equal(openTabOf(S[0], openMap([{ type: "glance", terminal: "t1", path: S[0].path }])).name, "checkout test");
  assert.equal(openTabOf(S[1], openMap([{ type: "glance", terminal: "t1", path: S[0].path }])), null);
  const v = new HistoryView(fakeCx());
  await v.tick(fakeCx(), true);
  let el = v.render(fakeCx());
  assert.equal(textOf(byId(el, "hist-open-claude-1111-aaaa")), "Open");
  assert.equal(byId(el, "hist-open-codex-0199-bbbb"), null);
  assert.match(textOf(byId(el, "hist-goto")), /Go to tab “checkout test”/);
  assert.equal(byId(el, "hist-resume"), null, "no second agent on the same conversation");
  byId(el, "hist-goto")._h.on_click({}, fakeCx());
  assert.ok(log.run.some((r) => r[0] === "tab.select" && r[1].id === "tb-t1"), JSON.stringify(log.run));
});

test("search: the helper looks in the messages too, once typing stops; Esc clears, then goes back", async () => {
  const exec = fake.exec;
  fake.exec = (c, args) => {
    if (args[0] === "history" && args.includes("--query")) {
      calls.push(args.slice(0, -2));
      return jl(header("history"), { ...S[1], match: "The ORM was the slow part." }, end);
    }
    return exec(c, args);
  };
  const v = new HistoryView(fakeCx());
  await v.tick(fakeCx(), true);
  v.input.set_value("orm"); v.typedAt = Date.now() - SEARCH_MS - 1;
  assert.equal(v.shown().length, 0, "titles alone: nothing yet");
  await v.search(fakeCx(), "orm");
  let el = v.render(fakeCx());
  assert.ok(calls.some((c) => c[0] === "history" && c.includes("--query") && c.includes("orm")));
  assert.equal(textOf(byId(el, "hist-match-codex-0199-bbbb")), "“The ORM was the slow part.”");
  byId(el, "history-screen")._h.on_key_down({ key: "escape" }, fakeCx());
  assert.equal(v.input.value(), "", "Esc: the search goes first");
  byId(el, "history-screen")._h.on_key_down({ key: "escape" }, fakeCx());
  assert.ok(log.run.some((r) => r[0] === "layout.select" && r[1].child === "chat"), "then back to the chat");
});

test("⌘⇧H again goes back to the chat", () => {
  command("history");
  assert.equal(fake.shared["flockbook.screen"] ?? log.run.at(-1)[1].child, "history");
  command("history");
  assert.equal(log.run.at(-1)[1].child, "chat");
});

test("a search in This folder is done again for another workspace's folder", async () => {
  const asked = [];
  const exec = fake.exec;
  fake.exec = (c, args) => {
    if (args[0] === "history" && args.includes("--query")) { asked.push(args[args.indexOf("--folder") + 1]); return jl(header("history"), { ...S[1], match: "x" }, end); }
    return exec(c, args);
  };
  const v = new H.HistoryView(fakeCx());
  v.scope = "folder";
  v.input.set_value("orm");
  await v.search(fakeCx(), "orm");
  assert.equal(v.foundFor("orm"), true);
  fake.spaces = [space("sp2", { folder: "/w/api", tabs: [] })];
  assert.equal(v.foundFor("orm"), false, "another folder: not this search");
  assert.equal(v.shown().length, 0, "the old folder's results are not shown");
  await v.search(fakeCx(), "orm");
  assert.deepEqual(asked, ["/w/docs", "/w/api"]);
});
