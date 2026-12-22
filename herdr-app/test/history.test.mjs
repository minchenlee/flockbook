// The History screen (history.js): the list, the search, the folder choice, the preview, Resume and Fork.
import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { fake, log, reset } from "./stub/herdr.mjs";
import { textOf, byId, calls as uiCalls } from "./stub/ui.mjs";
import { fakeCx } from "./fake-cx.mjs";
import { agent, space } from "./fixtures.mjs";
import * as H from "../mods/flockbook/history.js";
import { HistoryView, filtered, byDay, dayOf, timeOf, shortFolder, openIn, pickSession, openMap, openTabOf, SEARCH_MS, BEAT_MS, listRows, projectName, snippetParts, hitMarks, imagesOut, lengthOf, pinsPath, COPIED_MS } from "../mods/flockbook/history.js";
import { SideView } from "../mods/flockbook/side.js";
import { command } from "../mods/flockbook/top.js";
import { parseConfig, KEY_CONFIG } from "../mods/flockbook/config.js";
import * as sidecar from "../mods/flockbook/sidecar.js";

// The list's rows as drawn: the virtual list asked for all of them.
function rowsOf(el) {
  const box = byId(el, "hist-rows-box");
  const vl = box?.kids.find((k) => k.tag === "vl");
  if (!vl) return null;
  const { n, render } = vl._args;
  return Object.assign(div0(), { kids: render({ start: 0, end: n }), vl });
}
const div0 = () => ({ tag: "div", kids: [], _h: {}, _a: {} });
const listText = (v) => { const el = v.render(fakeCx()); return `${textOf(byId(el, "hist-list"))} ${textOf(rowsOf(el))}`; };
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
  assert.match(listText(v), /History.*2 conversations.*TODAY C Fix the login flow.*app.*X Write the release notes.*docs/s);
  await v.read(fakeCx(), v.current());
  await new Promise((r) => setTimeout(r, 20));
  el = v.render(fakeCx());
  assert.match(textOf(byId(el, "hist-detail")), /Fix the login flow.*Resume in a new tab.*Fork.*Copy ID.*Earlier messages are not shown.*Done\. The login works\./s);
  assert.equal(byId(el, "md-hist-1111-aaa-1-0")?._a.text, "Done. The login works.", "the agent's reply is drawn as Markdown");
  assert.equal(byId(el, "md-hist-1111-aaa-0-0"), null, "what you typed stays as typed");
  assert.equal(byId(el, "hist-resume")._a.tooltip, "Opens a new tab in /w/app and runs: claude --resume 1111-aaaa (Enter)");
  assert.match(byId(el, "hist-fork")._a.tooltip, /This one stays as it is/);
  assert.match(byId(el, "hist-scope-folder")._a.tooltip, /Only \/w\/docs/);
  rowsOf(el).vl._h.on_item_click(`r-${S[1].path}`, fakeCx());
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
  assert.equal(textOf(byId(rowsOf(el), "hist-open-claude-1111-aaaa")), "Open");
  assert.equal(byId(rowsOf(el), "hist-open-codex-0199-bbbb"), null);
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
  assert.match(textOf(byId(rowsOf(el), "hist-match-codex-0199-bbbb")), /^The\s+ORM\s+was the slow part\.$/);
  assert.equal(byId(rowsOf(el), "hist-match-codex-0199-bbbb").kids[1].kids[0], "ORM", "the word found is marked");
  byId(el, "history-screen")._h.on_key_down({ key: "escape" }, fakeCx());
  assert.equal(v.input.value(), "", "Esc: the search goes first");
  byId(el, "history-screen")._h.on_key_down({ key: "escape" }, fakeCx());
  assert.ok(log.run.some((r) => r[0] === "layout.select" && r[1].child === "chat"), "then back to the chat");
});

test("coming on screen reads the list at once, and a search starts by itself when typing stops", async () => {
  const cx = fakeCx();
  const v = new HistoryView(cx);
  const beat = cx.timers.find((t) => t.ms === BEAT_MS);
  const lists = () => calls.filter((c) => c[0] === "history" && !c.includes("--query")).length;
  const was = lists();
  command("history");
  beat.f(cx); beat.f(cx); await cx.settle();
  assert.equal(lists(), was + 1, "read once, without a wait for the next tick");
  assert.ok(v.sessions.length);
  v.input.set_value("orm"); v.typedAt = Date.now();
  beat.f(cx); await cx.settle();
  assert.ok(!v.foundFor("orm"), "still typing");
  v.took = 5; v.typedAt = Date.now() - 41;
  beat.f(cx); await cx.settle();
  assert.ok(v.foundFor("orm"), "the last search was quick: it starts 40 ms after the last key");
  command("history");
});

test("a search left for other words is done again when its words come back", async () => {
  const exec = fake.exec;
  let v = null; const from = [];
  fake.exec = (c, args) => {
    if (!args.includes("--query")) return exec(c, args);
    const at = Number(args[args.indexOf("--from") + 1]);
    from.push(at);
    if (from.length === 1) v.input.set_value("other");
    return jl(header("history"), { ...S[1], match: "x" }, { type: "scanned", next: at + 100, total: 200 }, end);
  };
  v = new HistoryView(fakeCx());
  v.input.set_value("orm");
  await v.search(fakeCx(), "orm");
  v.input.set_value("orm");
  assert.equal(v.foundFor("orm"), false, "half a search is not kept");
  await v.search(fakeCx(), "orm");
  assert.deepEqual(from, [0, 0, 100]);
  assert.ok(v.foundFor("orm"));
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

test("plain helpers: project names, snippets, marks, lengths", () => {
  assert.equal(projectName("/Users/min/w/shop/"), "shop");
  assert.equal(projectName("/Users/min"), "~");
  assert.equal(projectName(null), "");
  assert.deepEqual(snippetParts("I put it in a new worktree at ../shop", ["worktree"], 10), { pre: "…in a new\u00a0", hit: "worktree", post: "\u00a0at ../shop" });
  assert.equal(snippetParts("I put it in a new worktree", ["worktree"]).pre, "I put it in a new\u00a0");
  assert.deepEqual(snippetParts("no hit", ["zz"]), { pre: "", hit: "", post: "no hit" });
  assert.deepEqual(hitMarks("A worktree, two Worktrees", ["worktree"], true), [{ start: 2, end: 10, current: true }, { start: 16, end: 24, current: true }]);
  assert.deepEqual(imagesOut("[Image #4] [Image #5] this padding looks bad"), { text: "this padding looks bad", images: 2 });
  assert.deepEqual(imagesOut("no pictures"), { text: "no pictures", images: 0 });
  assert.equal(lengthOf(42 * 60_000), "42 min");
  assert.equal(lengthOf(185 * 60_000), "3 h 5 min");
  assert.equal(lengthOf(30_000), null);
});

test("rows: pinned first, runs no one sat at folded at the end of their day, Show older last", () => {
  const now = NOW;
  const a = { ...S[0], path: "/a", at: now - 1000 }, run1 = { ...S[1], path: "/r1", auto: true, at: now - 2000 }, run2 = { ...S[1], path: "/r2", auto: true, at: now - 3000 };
  const pin = { ...S[1], path: "/p", at: now - 9 * 86_400_000 };
  const rows = listRows([a, run1, run2], { now, pins: [pin], more: true });
  assert.deepEqual(rows.map((r) => r.kind === "row" ? r.s.path : r.kind === "head" ? r.day : r.kind === "fold" ? `fold ${r.n}` : r.kind),
    ["Pinned", "/p", "Today", "/a", "fold 2", "more"]);
  const open = listRows([a, run1, run2], { now, open: new Set(["Today"]) });
  assert.deepEqual(open.filter((r) => r.kind === "row").map((r) => r.s.path), ["/a", "/r1", "/r2"]);
  assert.deepEqual(listRows([a, run1], { now, fold: false }).map((r) => r.kind), ["head", "row", "row"], "a search shows them in place");
});

test("the agent choice asks the helper for that agent only; Show older asks for more", async () => {
  const v = new HistoryView(fakeCx());
  await v.tick(fakeCx(), true);
  v.setAgent("codex", fakeCx());
  await new Promise((r) => setTimeout(r, 20));
  assert.ok(calls.some((c) => c[0] === "history" && c.includes("--agent") && c.includes("codex")));
  assert.deepEqual(v.sessions.map((s) => s.agent), ["codex"], "an older helper without --agent: taken down here");
  v.more = true;
  let el = v.render(fakeCx());
  rowsOf(el).vl._h.on_item_click("more-", fakeCx());
  await new Promise((r) => setTimeout(r, 20));
  assert.ok(calls.some((c) => c[0] === "history" && c[c.indexOf("--limit") + 1] === "400"));
});

test("keys: up and down pick, Enter resumes, ⌘Enter forks", async () => {
  const v = new HistoryView(fakeCx());
  await v.tick(fakeCx(), true);
  const el = v.render(fakeCx());
  const key = (key, modifiers = {}) => byId(el, "history-screen")._h.on_key_down({ key, modifiers }, fakeCx());
  assert.equal(v.current().id, "1111-aaaa");
  key("down");
  assert.equal(v.current().id, "0199-bbbb");
  assert.deepEqual(uiCalls.at(-1)?.slice(0, 1), ["scroll_to_item"], "kept in view");
  key("down");
  assert.equal(v.current().id, "0199-bbbb", "the last stays");
  key("up");
  assert.equal(v.current().id, "1111-aaaa");
  v.input._h.submit({}, fakeCx());
  assert.deepEqual(log.run.at(-2), ["tab.new", { folder: "/w/app", argv: ["claude", "--resume", "1111-aaaa"], focus: true }]);
  key("enter", { platform: true });
  assert.deepEqual(log.run.at(-2)[1].argv, ["claude", "--resume", "1111-aaaa", "--fork-session"]);
});

test("a long search: in parts, with how far it read, and Stop keeps what was found", async () => {
  const exec = fake.exec;
  let release;
  fake.exec = (c, args) => {
    if (args[0] === "history" && args.includes("--query")) {
      calls.push(args.slice(0, -2));
      const from = Number(args[args.indexOf("--from") + 1]);
      if (from === 0) return jl(header("history"), { ...S[0], match: "the worktree is ready" }, { type: "scanned", next: 100, total: 300 }, end);
      return new Promise((r) => { release = () => r(jl(header("history"), { ...S[1], match: "x" }, { type: "scanned", next: 200, total: 300 }, end)); });
    }
    return exec(c, args);
  };
  const v = new HistoryView(fakeCx());
  v.input.set_value("worktree");
  const done = v.search(fakeCx(), "worktree");
  await new Promise((r) => setTimeout(r, 10));
  let el = v.render(fakeCx());
  assert.match(textOf(byId(el, "hist-progress")), /Searched 100 of 300 logs… Stop/);
  assert.deepEqual(v.shown().map((s) => s.id), ["1111-aaaa"], "what the first part found shows at once");
  byId(el, "hist-stop")._h.on_click({}, fakeCx());
  release(); await done;
  assert.deepEqual(v.shown().map((s) => s.id), ["1111-aaaa"], "the part answered after Stop is not added");
  assert.equal(byId(v.render(fakeCx()), "hist-progress"), null);
  assert.equal(v.foundFor("worktree"), true, "and the search is not started again");
});

test("a search's hit: the preview opens at it, marks the words, steps between hits, and can jump to the end", async () => {
  const exec = fake.exec;
  const asked = [];
  fake.exec = (c, args) => {
    if (args[0] === "history" && args.includes("--query")) return jl(header("history"), { ...S[0], match: "the worktree is ready" }, { type: "scanned", next: 2, total: 2 }, end);
    if (args[0] === "history-show") {
      asked.push(args.includes("--query") ? args[args.indexOf("--query") + 1] : null);
      return jl(header("history-show"), { type: "shown", agent: "claude", earlier: true, later: true, hits: 2 },
        { type: "info", started: NOW - 3 * 3600_000 - 42 * 60_000, branch: "main", first: "Keep main clean", messages: 34, edited: 6, commands: 14 },
        { type: "turn", role: "user", text: "Don't touch main", hit: false }, { type: "turn", role: "assistant", text: "One step", hit: false },
        { type: "turn", role: "assistant", text: "I made a worktree.", hit: true }, { type: "turn", role: "assistant", text: "Tests pass in the worktree; the worktree stays", hit: true }, end);
    }
    return exec(c, args);
  };
  const v = new HistoryView(fakeCx());
  await v.tick(fakeCx(), true);
  v.input.set_value("worktree");
  await v.search(fakeCx(), "worktree");
  v.render(fakeCx());
  await new Promise((r) => setTimeout(r, 20));
  let el = v.render(fakeCx());
  assert.deepEqual(asked, ["worktree"]);
  assert.match(textOf(byId(el, "hist-hits")), /1 of 3 matches for “worktree”.*Jump to end/);
  assert.match(textOf(byId(el, "hist-meta")), /Claude Code · \/w\/app · main · .* · 2 h 42 min · 34 messages/);
  assert.match(textOf(byId(el, "hist-chips")), /Edited 6 files.*Ran 14 commands/);
  assert.match(textOf(byId(el, "hist-first")), /Started with: “Keep main clean”/);
  assert.match(textOf(byId(el, "hist-earlier")), /Show 1 earlier message/);
  assert.equal(byId(el, "hist-turn-0"), null, "drawn from the message before the hit");
  assert.ok(byId(el, "hist-turn-1") && byId(el, "hist-turn-2"));
  assert.deepEqual(byId(el, "md-hist-1111-aaa-2-0")._a.marks?.length ?? 1, 1);
  byId(el, "hist-hit-next")._h.on_click({}, fakeCx());
  el = v.render(fakeCx());
  assert.match(textOf(byId(el, "hist-hits")), /2 of 3/, "each word found counts, not each message");
  assert.equal(byId(el, "hist-turn-1"), null);
  assert.deepEqual(byId(el, "md-hist-1111-aaa-3-0")._a.marks.map((m) => m[2]), ["#facc1566", "#f97316b3"], "only the word shown is the current colour");
  byId(el, "hist-hit-next")._h.on_click({}, fakeCx());
  el = v.render(fakeCx());
  assert.match(textOf(byId(el, "hist-hits")), /3 of 3/);
  byId(el, "hist-end")._h.on_click({}, fakeCx());
  v.render(fakeCx());
  await new Promise((r) => setTimeout(r, 20));
  assert.deepEqual(asked, ["worktree", null], "the end is read again, without the words");
  assert.equal(byId(v.render(fakeCx()), "hist-hits"), null);
});

test("Pin keeps a conversation at the top, in Flockbook's own file; Copy ID says Copied for a moment", async () => {
  let file = null;
  fake.readText = (p) => (p === pinsPath() ? file : null);
  fake.writeText = (p, text) => { if (p === pinsPath()) file = text; };
  const v = new HistoryView(fakeCx());
  await v.tick(fakeCx(), true);
  rowsOf(v.render(fakeCx())).vl._h.on_item_click(`r-${S[1].path}`, fakeCx());
  await v.togglePin(v.current(), fakeCx());
  assert.deepEqual(JSON.parse(file).map((s) => s.id), ["0199-bbbb"]);
  let el = v.render(fakeCx());
  assert.match(textOf(rowsOf(el)), /^PINNED X Write the release notes/);
  assert.equal(textOf(byId(el, "hist-pin")), "Unpin");
  const again = new HistoryView(fakeCx());
  await new Promise((r) => setTimeout(r, 10));
  assert.deepEqual(again.pins.map((s) => s.id), ["0199-bbbb"], "read back by a new view");
  await v.togglePin(v.current(), fakeCx());
  assert.deepEqual(JSON.parse(file), []);
  v.copy(S[0], fakeCx());
  assert.equal(textOf(byId(v.render(fakeCx()), "hist-copy")), "Copy ID", "another conversation is picked: its own button");
  v.copiedAt = Date.now() - COPIED_MS - 1; v.copied = v.current().id;
  assert.equal(textOf(byId(v.render(fakeCx()), "hist-copy")), "Copy ID", "back after a moment");
  v.copy(v.current(), fakeCx());
  assert.equal(textOf(byId(v.render(fakeCx()), "hist-copy")), "Copied");
});
