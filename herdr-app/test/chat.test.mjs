import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { fake, log, reset } from "./stub/herdr.mjs";
import { textOf, byId, calls, lastList } from "./stub/ui.mjs";
import { fakeCx } from "./fake-cx.mjs";
import { agent, space } from "./fixtures.mjs";
import { ChatView, chipIcon, oneLine } from "../mods/flockbook/chat.js";
import { installCommand } from "../mods/flockbook/install.js";
import { MenuView } from "../mods/flockbook/menu.js";
import { parseAnswer, forgetCommands } from "../mods/flockbook/sidecar.js";
import { pictureBox, GUTTER } from "../mods/flockbook/estimate.js";
import { emptyFeed, applyFeed, applyOlder, olderFrom } from "../mods/flockbook/feedstate.js";
import { wrapLines, markdownHeight, rowHeight, LH } from "../mods/flockbook/estimate.js";
import { placeOf, smallScreen } from "./place.mjs";

const jl = (...lines) => ({ code: 0, stdout: lines.map((l) => JSON.stringify(l)).join("\n") + "\n", stderr: "" });
const header = { type: "header", protocol: 1, sidecar: "0.1.0", command: "feed" };
const end = { type: "end", ok: true };
const logLine = (cursor, path = "/logs/s.jsonl") => ({ type: "log", agent: "claude", path, start: 0, size: 10, cursor, model: "claude-opus-5-5" });
const user = (id, text) => ({ type: "row", id, k: "user", text, ts: 1 });
const asst = (id, text) => ({ type: "row", id, k: "assistant", text, ts: 2 });
const tools = (id, done = true) => ({ type: "row", id, k: "tools", ts: 3, chips: [{ symbol: "terminal", text: "Ran 2 commands",
  calls: [{ name: "Bash", summary: "swift test", done, error: false }, { name: "Bash", summary: "git status", done: true, error: false }] }] });

beforeEach(() => {
  reset(); calls.length = 0;
  fake.spaces = [space()];
  fake.agents = [agent("t1", "working")];
});

test("user shell history is literal, selectable, sized for wrapping and copy-only", async () => {
  const text = "printf '%s' '[label](file)'\npwd";
  const shell = {type:"row", id:"cmd", k:"shell", text};
  fake.exec = () => jl(header, logLine("c1"), {type:"splice", at:0}, shell, end);
  const cx = fakeCx(), view = new ChatView(cx);
  await cx.settle();
  const el = view.body(shell, {});
  assert.match(textOf(el), /You · Shell/);
  const code = byId(el, "shell-cmd");
  assert.equal(code._a.selectable, true);
  assert.ok(code._a.text.includes("\\[label\\]"));
  assert.ok(rowHeight(shell, 400) > rowHeight({...shell, text:"pwd"}, 400));
  assert.ok(rowHeight({...shell, text:text.repeat(8)}, 240) > rowHeight({...shell, text:text.repeat(8)}, 760));
  view.rowMenu("cmd", {});
  assert.deepEqual(log.overlays.at(-1).props.items, [{label:"Copy command", act:"copy", args:{text}}]);
});

test("resizing a zoomed chat keeps the reading column centered and only wraps earlier in narrow panes", () => {
  const view = new ChatView(fakeCx());
  const original = fake.settings;
  try {
    for (const zoom of [0.8, 1, 1.2, 1.5]) {
      fake.settings = { ...original, zoom };
      for (const [width, expected] of [[600, 552], [808, 760], [1280, 760], [2400, 760], [700, 652]]) {
        view.width = width * zoom;
        const row = view.item({ row: asst("a", "Resize test"), h: 48 }, {});
        assert.equal(row._a.pl, row._a.pr);
        assert.equal(width - row._a.pl - row._a.pr, expected);
        assert.equal(view.colWidth(), expected);
      }
    }
  } finally { fake.settings = original; }
});

test("parseAnswer splits header, end, error and the lines between", () => {
  const a = parseAnswer(jl(header, logLine("c1"), { type: "error", code: "read", message: "x" }, end).stdout + "not json\n");
  assert.equal(a.header.protocol, 1); assert.equal(a.end.ok, true); assert.equal(a.error.code, "read");
  assert.deepEqual(a.lines.map((l) => l.type), ["log"]);
});

test("applyFeed: splice replaces from `at`, unchanged keeps rows, a new log path starts over", () => {
  const f = emptyFeed("t1");
  assert.equal(applyFeed(f, parseAnswer(jl(header, logLine("c1"), { type: "splice", at: 0, count: 2 }, user("u1", "hi"), asst("a1", "yo"), end).stdout)), 0);
  assert.deepEqual(f.rows.map((r) => r.id), ["u1", "a1"]); assert.equal(f.cursor, "c1");
  assert.equal(applyFeed(f, parseAnswer(jl(header, logLine("c1"), { type: "unchanged" }, end).stdout)), -1);
  assert.equal(applyFeed(f, parseAnswer(jl(header, logLine("c2"), { type: "splice", at: 1, count: 3 }, asst("a1", "yo!"), tools("a1-t2"), end).stdout)), 1);
  assert.deepEqual(f.rows.map((r) => r.text ?? r.k), ["hi", "yo!", "tools"]);
  applyFeed(f, parseAnswer(jl(header, logLine("c3", "/logs/other.jsonl"), { type: "splice", at: 3, count: 4 }, user("u9", "new"), end).stdout));
  assert.deepEqual(f.rows.map((r) => r.id), ["u9"], "rows of the old log are dropped");
});

test("applyFeed: an error shows once, and the next good answer clears it", () => {
  const f = emptyFeed("t1");
  const bad = { header: null, end: null, lines: [], error: { code: "core", message: "down" } };
  assert.equal(applyFeed(f, bad), 0);
  assert.equal(applyFeed(f, bad), -1);
  assert.equal(applyFeed(f, parseAnswer(jl(header, logLine("c1"), { type: "unchanged" }, end).stdout)), 0);
  assert.equal(f.error, null);
});

test("estimates: wide characters wrap sooner; code and headings add height", () => {
  assert.ok(wrapLines("中".repeat(100), 400) > wrapLines("a".repeat(100), 400));
  assert.ok(markdownHeight("# Title\n\ntext", 600) > markdownHeight("text", 600));
  assert.ok(markdownHeight("```\na\nb\n```", 600) > markdownHeight("a b", 600));
  const t = tools("x").chips ? { k: "tools", chips: tools("x").chips } : null;
  assert.ok(rowHeight(t, 600, true) > rowHeight(t, 600, false));
  assert.ok(rowHeight({ k: "assistant", text: "line\n\n".repeat(400) }, 600) > 4000);
});

test("estimates: code boxes and tables are guessed at their drawn height (no wrap margin, no gap)", () => {
  // codeBox: 6 px margin + 10 px padding + 1 px border, each side; 21 px per line (a TextView line at 13 px).
  assert.equal(markdownHeight("```\na\nb\nc\n```", 600), 3 * 21 + 34);
  // table: 6 px margin + 1 px border each side; a row is 8 + 22 + 8 px plus a 1 px line (1 px high on the head row, on purpose).
  assert.equal(markdownHeight("| A | B |\n|---|---|\n| a | b |", 600), 14 + 17 + 22 + 17 + 22);
  // The prose gets a small pad at the end, once per text, so a long answer with code is not guessed far too tall.
  const prose = "word ".repeat(30);
  const code = "```\n" + "x = 1\n".repeat(30) + "```";
  const pad = markdownHeight("a", 600) - LH;
  // The blank lines around a box add nothing: the box's own margin is the gap.
  const both = markdownHeight(`${prose}\n\n${code}\n\n${prose}`, 600);
  assert.ok(Math.abs(both - (2 * markdownHeight(prose, 600) - pad + markdownHeight(code, 600))) <= 1, `${both}`);  // 1 px: rounding
  // Between two paragraphs the blank line stays a 10 px gap.
  assert.equal(markdownHeight("a\n\nb", 600), 2 * LH + 10 + pad);
});

test("chipIcon maps SF Symbols names to the mod's icons", () => {
  assert.match(chipIcon("terminal"), /terminal\.svg$/);
  assert.match(chipIcon("doc.text"), /doc\.svg$/);
  assert.match(chipIcon("magnifyingglass"), /search\.svg$/);
  assert.match(chipIcon("hammer"), /tool\.svg$/);
});

test("the chat loads the shown agent's feed, opens at the newest row, and passes the cursor back", async () => {
  fake.exec = (cmd, args) => {
    if (!args.includes("--cursor")) return jl(header, logLine("c1"), { type: "splice", at: 0, count: 3 }, user("u1", "Fix the login bug"), asst("a1", "Looking at it."), tools("a1-t2", false), end);
    return jl(header, logLine("c2"), { type: "splice", at: 2, count: 4 }, tools("a1-t2"), { type: "row", id: "f-a1", k: "footer", text: "01:41 · Worked 36s · 2 tools" }, end);
  };
  const cx = fakeCx();
  const v = new ChatView(cx); await cx.settle();
  const feeds = () => log.exec.filter(([, a]) => a[0] === "feed");
  const [cmd, args] = feeds()[0];
  assert.match(cmd, /flockbook\/bin\/flockbook-modfeed$/);
  assert.deepEqual(args.slice(0, 3), ["feed", "--terminal", "t1"]);
  v.width = 900;
  v.render(cx);
  assert.equal(lastList._args.n, 4, "three rows and the end of the list");
  assert.equal(placeOf(v), "end");
  const rendered = lastList._args.render({ start: 0, end: 3 });
  assert.match(textOf(rendered[0]), /Fix the login bug/);
  assert.match(textOf(rendered[2]), /Ran 2 commands/);

  v.lastPoll = 0; await v.tick(cx); await cx.settle();
  assert.ok(feeds()[1][1].includes("c1"), "the second feed passes the cursor");
  v.render(cx);
  assert.equal(lastList._args.n, 5);
  assert.match(textOf(lastList._args.render({ start: 3, end: 4 })[0]), /Worked 36s/);
});

test("a click on a tool row shows its calls; the row grows", async () => {
  fake.exec = () => jl(header, logLine("c1"), { type: "splice", at: 0, count: 1 }, tools("a1-t2"), end);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  v.render(cx); const closed = lastList._args.sizes[0];
  lastList._h.on_item_click("a1-t2", cx);
  v.render(cx);
  assert.ok(lastList._args.sizes[0] > closed);
  assert.match(textOf(lastList._args.render({ start: 0, end: 1 })[0]), /git status/);
});

test("a tool call with a multi-line input shows one line, cut with …, and its row is clipped", async () => {
  const many = { type: "row", id: "a1-t3", k: "tools", ts: 3, chips: [{ symbol: "terminal", text: "Ran 3 commands\nmore",
    calls: [
      { name: "Bash", summary: "cd /x; python3 - <<'EOF'\np = 'a'\nprint(p)\nEOF", done: true, error: false },
      { name: "Bash", summary: "\r\n  \r\necho one\r\necho two", done: true, error: false },
      { name: "Bash", summary: "git status", done: true, error: false },
    ] }] };
  fake.exec = () => jl(header, logLine("c1"), { type: "splice", at: 0, count: 1 }, many, end);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  v.render(cx);
  lastList._h.on_item_click("a1-t3", cx);
  v.render(cx);
  const el = lastList._args.render({ start: 0, end: 1 })[0];
  const text = textOf(el);
  assert.ok(!/[\r\n]/.test(text), JSON.stringify(text));
  assert.match(text, /cd \/x; python3 - <<'EOF' …/);
  assert.match(text, /echo one …/);
  assert.match(text, /git status(?! …)/);
  assert.match(text, /Ran 3 commands …/);
  // Each call row is one line tall and clips what does not fit.
  const rows = [];
  const walk = (n) => { if (!n || typeof n !== "object") return; if (n._a?.h === 26) rows.push(n); (n.kids || []).forEach(walk); };
  walk(el);
  assert.equal(rows.length, 3);
  for (const r of rows) assert.ok("overflow_hidden" in r._a, "a call row clips its content");
  assert.equal(v.height(lastList._args.render ? v.feed().rows[0] : null), rowHeight(many, v.colWidth(), true));
  assert.equal(rowHeight(many, 760, true), 40 + 3 * 26 + 8);
});

test("a note from another agent (hc) is one short line with its sender; a click shows the whole note", async () => {
  const note = { type: "row", id: "n1", k: "user", from: "t2 docs-worker", text: "Done: notes updated.\n\nSee notes.md for the list.", ts: 2 };
  const bare = { type: "row", id: "n2", k: "user", from: "t3", text: "Short note", ts: 3 };
  fake.exec = () => jl(header, logLine("c1"), { type: "splice", at: 0, count: 3 }, user("u1", "Fix it"), note, bare, end);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  v.render(cx);
  const closed = lastList._args.sizes[1];
  let rendered = lastList._args.render({ start: 0, end: 3 });
  assert.match(textOf(rendered[0]), /Fix it/, "the owner's message stays a bubble");
  assert.match(textOf(rendered[1]), /↳ docs-worker: Done: notes updated\. …/, "the sender's name and the first line");
  assert.doesNotMatch(textOf(rendered[1]), /See notes\.md/);
  assert.match(textOf(rendered[2]), /↳ t3: Short note/, "no name: the terminal");
  assert.ok(closed < rowHeight({ k: "user", text: note.text }, v.colWidth()), "shorter than a bubble");
  lastList._h.on_item_click("n1", cx);
  v.render(cx);
  assert.ok(lastList._args.sizes[1] > closed, "open, the row grows");
  rendered = lastList._args.render({ start: 0, end: 3 });
  assert.match(textOf(rendered[1]), /See notes\.md for the list\./);
  assert.equal(v.height(v.feed().rows[1]), rowHeight(note, v.colWidth(), true));
  lastList._h.on_item_click("u1", cx);
  assert.ok(!v.open.has("u1"), "a click on the owner's message opens nothing");
});

test("oneLine keeps the first line with text and marks the rest with …", () => {
  assert.equal(oneLine("a\nb"), "a …");
  assert.equal(oneLine("\n\n  x  \r\n"), "x");
  assert.equal(oneLine("one"), "one");
  assert.equal(oneLine(""), "");
  assert.equal(oneLine(undefined), "");
  assert.equal(oneLine("tab\there"), "tab here");
});

test("scrolling up stops following and fades in the ↓ button; reaching the end follows again", async () => {
  fake.exec = () => jl(header, logLine("c1"), { type: "splice", at: 0, count: 2 }, user("u1", "a"), asst("a1", "b"), end);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  let el = v.render(cx);
  assert.equal(byId(el, "jump")._a.opacity, 0, "hidden while following");
  const find = (n) => (n?._h?.on_scroll_wheel ? n : (n?.kids ?? []).map(find).find(Boolean));
  find(el)._h.on_scroll_wheel({ delta: { x: 0, y: 40 } }, cx);
  el = v.render(cx);
  assert.equal(byId(el, "jump")._a.opacity, 1);
  assert.ok(byId(el, "jump").kids.some((k) => k.tag === "svg" && k._a.path.endsWith("arrow-down.svg")));
  byId(el, "jump")._h.on_click({}, cx);
  assert.equal(v.follow, true);
  assert.equal(placeOf(v), "end");
});

test("a tall row shows in full: its whole guessed height, no Show all", async () => {
  const long = "paragraph\n\n".repeat(300);
  fake.exec = () => jl(header, logLine("c1"), { type: "splice", at: 0, count: 1 }, asst("a1", long), end);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  v.render(cx);
  assert.ok(lastList._args.sizes[0] > 4000);
  assert.doesNotMatch(textOf(lastList._args.render({ start: 0, end: 1 })[0]), /Show all/);
});

test("messages for a missing sidecar, a wrong protocol and a non-agent terminal", async () => {
  const show = async (exec) => { reset(); fake.spaces = [space()]; fake.agents = [agent("t1", "idle")]; fake.exec = exec;
    const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); return textOf(v.render(cx)); };
  const missing = await show(null);
  assert.match(missing, /sidecar did not answer/);
  assert.match(missing, /helper is missing\. Install it with this command in a terminal:/);
  assert.match(missing, /curl -fsSL https:\/\/github\.com\/minchenlee\/flockbook\/releases\/latest\/download\/install\.sh \| sh/);
  assert.match(missing, /Copy install command/);
  assert.match(await show(() => jl({ ...header, protocol: 2 }, end)), /protocol 2; this mod needs 1/);
  assert.match(await show(() => jl(header, { type: "error", code: "not-agent", message: "t1 runs no agent" }, { type: "end", ok: false })), /runs no agent/);
  // Issue #17: no log found is not an empty conversation; say the log was not found.
  const nolog = await show(() => jl(header, logLine("c1", null), { type: "splice", at: 0, count: 0 }, end));
  assert.match(nolog, /has not found this agent's log/);
  assert.doesNotMatch(nolog, /No messages yet|Write the first one/);
});

test("a problem screen has what to do: copy the install command or the details, try again, open the terminal", async () => {
  const cx = fakeCx(); reset(); fake.spaces = [space()]; fake.agents = [agent("t1", "idle")];
  const copied = []; cx.write_to_clipboard = (x) => copied.push(x);
  const long = "x".repeat(300);
  fake.exec = () => jl(header, { type: "error", code: "read", message: `cannot read /l.jsonl: ${long}` }, { type: "end", ok: false });
  const v = new ChatView(cx); await cx.settle();
  let el = v.render(cx);
  assert.ok(byId(el, "problem-retry") && byId(el, "problem-terminal"), "Try again and Open terminal");
  assert.ok(!byId(el, "problem-details")._a.truncate, "the details are not cut off");
  assert.match(textOf(byId(el, "problem-details")), new RegExp(long));
  byId(el, "problem-copy")._h.on_click(null, cx);
  assert.deepEqual(copied, [`read: cannot read /l.jsonl: ${long}`]);
  assert.match(textOf(byId(v.render(cx), "problem-copy")), /Copied/);
  fake.exec = () => jl(header, logLine("c1"), { type: "splice", at: 0, count: 1 }, user("u1", "back"), end);
  await byId(v.render(cx), "problem-retry")._h.on_click(null, cx);
  v.width = 900; v.render(cx);
  assert.match(textOf(lastList._args.render({ start: 0, end: 1 })[0]), /back/, "Try again reads the conversation again");
  // Helper missing: the install command, copied whole; no Try again (it would fail the same way).
  fake.exec = null; reset(); fake.spaces = [space()]; fake.agents = [agent("t1", "idle")];
  const w = new ChatView(cx); await cx.settle();
  el = w.render(cx);
  assert.ok(!byId(el, "problem-retry"));
  byId(el, "problem-copy-install")._h.on_click(null, cx);
  assert.equal(copied.at(-1), installCommand());
  assert.match(copied.at(-1), /install\.sh \| sh$/);
  // On Windows the PowerShell line, whole, also for the Chat mod on its own.
  fake.window.platform = "windows";
  try {
    byId(w.render(cx), "problem-copy-install")._h.on_click(null, cx);
    assert.match(copied.at(-1), /^powershell -c "irm \S+\/install\.ps1 \| iex"$/);
    w.alone = { onScreen: () => true };
    byId(w.render(cx), "problem-copy-install")._h.on_click(null, cx);
    assert.match(copied.at(-1), /^powershell -c "& \(.*install\.ps1.*\) --helper-only"$/);
  } finally { fake.window.platform = "macos"; }
});

test("switching agents shows the other agent's rows", async () => {
  fake.agents = [agent("t1", "idle"), agent("t2", "idle")];
  fake.exec = (_c, args) => jl(header, logLine("c-" + args[2]), { type: "splice", at: 0, count: 1 }, user("u-" + args[2], "from " + args[2]), end);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  fake.shared["flockbook.agent"] = "t2";
  await v.tick(cx); await cx.settle();
  v.render(cx);
  assert.match(textOf(lastList._args.render({ start: 0, end: 1 })[0]), /from t2/);
});

test("a call without a result shows as running, not as an approval", async () => {
  fake.exec = () => jl(header, logLine("c1"), { type: "splice", at: 0, count: 1 },
    { type: "row", id: "p1", k: "perm", text: "Bash command", perm: { title: "Bash command", command: "swift test", tool: "Bash", toolUseId: "toolu_1", state: "pending" } }, end);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  v.render(cx);
  const text = textOf(lastList._args.render({ start: 0, end: 1 })[0]);
  assert.match(text, /Running · Bash command/);
  assert.doesNotMatch(text, /approval/i);
});

test("cmd-alt-up / down switch spaces from the chat; other keys pass", async () => {
  const { spaceKey } = await import("../mods/flockbook/chat.js");
  const m = (x) => ({ shift: false, control: false, alt: false, platform: false, function: false, ...x });
  assert.equal(spaceKey({ key: "up", modifiers: m({ platform: true, alt: true }) }), "space.prev");
  assert.equal(spaceKey({ key: "down", modifiers: m({ platform: true, alt: true }) }), "space.next");
  assert.equal(spaceKey({ key: "up", modifiers: m({ platform: true }) }), null);
  assert.equal(spaceKey({ key: "a", modifiers: m({ platform: true, alt: true }) }), null);
});

test("every chat opens at its newest row: switching back to a read chat, and coming back from another screen", async () => {
  fake.agents = [agent("t1", "idle"), agent("t2", "idle")];
  fake.exec = (_c, args) => jl(header, logLine("c-" + args[2]), { type: "splice", at: 0, count: 2 }, user("u-" + args[2], "a"), asst("a-" + args[2], "b"), end);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  fake.shared["flockbook.agent"] = "t2"; await v.tick(cx); await cx.settle();
  v.follow = false;                                  // scrolled up in t2
  fake.exec = () => jl(header, logLine("c-t1"), { type: "unchanged" }, end);
  calls.length = 0;
  fake.shared["flockbook.agent"] = "t1"; await v.tick(cx); await cx.settle();
  assert.equal(v.follow, true);
  assert.deepEqual(calls.find((c) => c[0] === "scroll_to_item"), ["scroll_to_item", 2, "top"], "t1 is read and unchanged, still at its end");
  fake.shared["flockbook.screen"] = "overview"; await v.tick(cx);
  v.follow = false; calls.length = 0;
  fake.shared["flockbook.screen"] = "chat"; await v.tick(cx);
  assert.equal(v.follow, true);
  assert.deepEqual(calls.find((c) => c[0] === "scroll_to_item"), ["scroll_to_item", 2, "top"]);
});

test("applyOlder puts older rows on top; a new tail start drops them; start 0 means the first row is shown", () => {
  const f = emptyFeed("t1");
  const tail = (start, ...rows) => parseAnswer(jl(header, { ...logLine("c1"), start }, { type: "splice", at: 0, count: rows.length }, ...rows, end).stdout);
  applyFeed(f, tail(5000, user("u3", "c"), asst("a3", "d")));
  assert.equal(olderFrom(f), 5000);
  const older = (start, ...rows) => parseAnswer(jl(header, { type: "older", path: "/logs/s.jsonl", start, count: rows.length }, ...rows, end).stdout);
  assert.equal(applyOlder(f, older(2000, user("u2", "b"), asst("a2", "x"), user("u3", "dup")), 5000), 2, "a row already shown is not added twice");
  assert.deepEqual(f.rows.map((r) => r.id), ["u2", "a2", "u3", "a3"]);
  assert.equal(olderFrom(f), 2000);
  assert.equal(applyOlder(f, older(0, user("u1", "a")), 5000), 0, "an answer for an old request is dropped");
  assert.equal(applyOlder(f, older(0, user("u1", "a")), 2000), 1);
  assert.equal(olderFrom(f), null);
  // A splice counts in tail rows; the index it returns counts what is shown.
  assert.equal(applyFeed(f, parseAnswer(jl(header, { ...logLine("c2"), start: 5000 }, { type: "splice", at: 1, count: 2 }, asst("a3", "d!"), end).stdout)), 4);
  assert.deepEqual(f.rows.map((r) => r.id), ["u1", "u2", "a2", "u3", "a3"]);
  applyFeed(f, tail(9000, user("u9", "z")));
  assert.deepEqual(f.rows.map((r) => r.id), ["u9"]); assert.equal(olderFrom(f), 9000);
});

test("reaching the top asks for older rows once and keeps the same row in view", async () => {
  fake.exec = (_c, args) => args.includes("--before")
    ? jl(header, { type: "older", path: "/logs/s.jsonl", start: 0, count: 2 }, user("u0", "old"), asst("a0", "older"), end)
    : jl(header, { ...logLine("c1"), start: 4000 }, { type: "splice", at: 0, count: 2 }, user("u1", "a"), asst("a1", "b"), end);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  await v.tick(cx); await cx.settle();   // the chat screen is up (its first tick opens it at the end)
  v.autoOlder = 5;   // loads by themselves used up (they fill a short chat): here only the wheel loads
  let el = v.render(cx); lastList._args.render({ start: 0, end: 1 });
  assert.ok(!v.wantOlder, "the first row on screen alone loads nothing");
  const wheel = (n) => (n?._h?.on_scroll_wheel ? n : (n?.kids ?? []).map(wheel).find(Boolean));
  wheel(el)._h.on_scroll_wheel({ delta: { x: 0, y: -40 } }, cx);
  assert.ok(!v.wantOlder, "scrolling down loads nothing");
  wheel(el)._h.on_scroll_wheel({ delta: { x: 0, y: 40 } }, cx);
  assert.equal(v.wantOlder, true);
  calls.length = 0; smallScreen(v); v.scroll.offset = () => ({ x: 0, y: 7 }); v.scroll.content_size = () => ({ width: 900, height: 130 });
  await v.tick(cx); await cx.settle();
  assert.deepEqual(v.feed().rows.map((r) => r.id), ["u0", "a0", "u1", "a1"]);
  assert.equal(placeOf(v), v.heightOf(2) + 7, "7 px into the first row, as before");
  const asks = log.exec.filter((e) => e[1]?.includes?.("--before") || JSON.stringify(e).includes("--before"));
  assert.equal(asks.length, 1);
  assert.equal(olderFrom(v.feed()), null);
});

// A log whose last 2 MB holds few rows (big tool results): rows before `start`, read 2 MB at a time.
const shortTail = (olderAnswers) => {
  const asked = [];
  fake.exec = (_c, args) => {
    const i = args.indexOf("--before");
    if (i < 0) return jl(header, { ...logLine("c1"), start: 9000 }, { type: "splice", at: 0, count: 1 }, asst("a9", "last"), end);
    const before = Number(args[i + 1]); asked.push(before);
    const [start, rows] = olderAnswers(before);
    return jl(header, { type: "older", path: "/logs/s.jsonl", start, count: rows.length }, ...rows, end);
  };
  return asked;
};
const runTicks = async (v, cx, n = 12) => { for (let k = 0; k < n; k++) { v.render(cx); lastList._args.render({ start: 0, end: lastList._args.n }); await v.tick(cx); await cx.settle(); } };

test("rows that all fit on screen load older rows by themselves, until the log's start", async () => {
  const asked = shortTail((before) => [before - 3000, [user(`u${before}`, "q"), asst(`a${before}`, "r")]]);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  await runTicks(v, cx);
  assert.deepEqual(asked, [9000, 6000, 3000]);
  assert.equal(v.feed().rows.length, 7);
  assert.equal(olderFrom(v.feed()), null, "the start of the log was reached");
});

test("loading older rows by themselves stops after 5 loads per open (a log of huge tool results)", async () => {
  const asked = shortTail((before) => [before - 1, []]);   // only tool output: no rows, every time
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  await runTicks(v, cx, 20);
  assert.deepEqual(asked, [9000, 8999, 8998, 8997, 8996], "a range with no rows goes on back, at most 5 times");
});

test("the first row on screen is the top, also when the last row is on screen too", async () => {
  shortTail(() => [0, []]);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  v.render(cx); lastList._args.render({ start: 0, end: 1 });
  assert.equal(v.topSeen, true);
});

test("older rows added while following the end keep the end in view and the ↓ button hidden", async () => {
  shortTail((before) => [0, [user("u0", "q"), asst("a0", "r")]]);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  calls.length = 0;
  await runTicks(v, cx, 3);
  assert.equal(v.feed().rows.length, 3);
  assert.equal(v.follow, true);
  assert.equal(placeOf(v), "end", "the newest row, not the old first one");
  assert.equal(byId(v.render(cx), "jump")._a.opacity, 0);
});

test("no element above a chat reply's text stops the press (Herdr 0.1.13: that makes the text unselectable)", async () => {
  fake.exec = () => jl(header, logLine("c1"), { type: "splice", at: 0, count: 2 }, user("u1", "hi"), asst("a1", "Some **text** to select."), end);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  const root = v.render(cx);
  const stops = [];
  const walk = (el, above) => {
    if (!el || typeof el !== "object") return;
    if (el.tag === "md") {
      for (const a of above) {
        const down = a._h?.on_mouse_down;
        if (!down) continue;
        let stopped = false;
        down({ button: "left", position: { x: 0, y: 0 } }, { stop_propagation: () => { stopped = true; }, notify() {} });
        if (stopped) stops.push(a.tag + (a._a?.id ? `#${a._a.id}` : ""));
      }
      return;
    }
    const kids = el.tag === "vl" ? el._args.render({ start: 0, end: el._args.n }) : (el.kids || []);
    for (const k of kids) walk(k, [...above, el]);
  };
  walk(root, []);
  assert.ok(lastList, "the chat drew its list");
  assert.deepEqual(stops, [], "an element above the reply text stops the left press");
});

test("right-click on a code box opens a menu with Copy code (that box as written) and Copy message", async () => {
  const { MenuView } = await import("../mods/flockbook/menu.js");
  const { BAR_H } = await import("../mods/flockbook/top.js");
  const { codeBlockAt } = await import("../mods/flockbook/mdblocks.js");
  const text = "Run:\n\n```\n  tailscale serve 8787\n```\nThen:\n\n```\necho two\n```";
  fake.exec = () => jl(header, logLine("c1"), { type: "splice", at: 0, count: 2 }, user("u1", "hi"), asst("a1", text), end);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  v.render(cx);
  const w = v.colWidth();
  const yOf = (want) => { for (let y = 0; y < 2000; y++) if (codeBlockAt(text, w, y) === want) return y + 3; return -1; };
  const press = (key, y) => lastList._h.on_item_secondary_click(key, { button: "right", position: { x: 0, y }, local_position: { x: 50, y } }, cx);
  const n0 = log.overlays.length;
  press("a1", 8 + yOf("echo two"));
  const o = log.overlays.at(-1);
  assert.equal(log.overlays.length, n0 + 1);
  assert.deepEqual(o.props.items.map((i) => i.label), ["Copy code", "Copy message"]);
  fake.props = { view: "menu", items: o.props.items, overlay: "o1" };
  let copied = null;
  const m = new MenuView(fakeCx()).render(fakeCx());
  byId(m, "menu-0")._h.on_click({}, { ...fakeCx(), write_to_clipboard: (s) => { copied = s; } });
  assert.equal(copied, "echo two");
  press("a1", 8 + yOf("  tailscale serve 8787"));
  assert.equal(log.overlays.at(-1).props.items[0].args.text, "  tailscale serve 8787");
  // On the prose, or on a user bubble without code: only Copy message. On an unknown row: no menu.
  press("a1", 8 + 4);
  assert.deepEqual(log.overlays.at(-1).props.items.map((i) => i.label), ["Copy message"]);
  press("u1", BAR_H + 20);
  assert.deepEqual(log.overlays.at(-1).props.items.map((i) => i.label), ["Copy message"]);
  const n1 = log.overlays.length;
  press("gone", 10);
  assert.equal(log.overlays.length, n1);
});

test("Copy message copies the row's markdown as written, for user, assistant and note rows; not for others", async () => {
  const { MenuView } = await import("../mods/flockbook/menu.js");
  const reply = "**Done.**\n\n- one\n- two\n\n```sh\nmake\n```";
  const note = { type: "row", id: "n1", k: "user", from: "t2 docs-worker", text: "Notes updated.\nSee notes.md" };
  fake.exec = () => jl(header, logLine("c1"), { type: "splice", at: 0, count: 4 }, user("u1", "Fix `a.rs`, please"), asst("a1", reply),
    note, { type: "row", id: "s1", k: "status", text: "Interrupted" }, end);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  v.render(cx);
  const copy = (key) => {
    const n = log.overlays.length;
    lastList._h.on_item_secondary_click(key, { button: "right", position: { x: 0, y: 200 }, local_position: { x: 50, y: 200 } }, cx);
    if (log.overlays.length === n) return null;
    const items = log.overlays.at(-1).props.items;
    fake.props = { view: "menu", items, overlay: "o1" };
    let copied = null;
    const m = new MenuView(fakeCx()).render(fakeCx());
    byId(m, `menu-${items.findIndex((i) => i.label === "Copy message")}`)._h.on_click({}, { ...fakeCx(), write_to_clipboard: (s) => { copied = s; } });
    return copied;
  };
  assert.equal(copy("u1"), "Fix `a.rs`, please");
  assert.equal(copy("a1"), reply);
  assert.equal(copy("n1"), "Notes updated.\nSee notes.md");
  assert.equal(copy("s1"), null, "a status row has no menu");
});

test("links in a reply: drawn as Markdown links; the row's height, Copy message and user rows stay as they were", async () => {
  const text = "PR: https://github.com/o/r/pull/9 and /home/me/plan.md";
  const links = [{ start: 4, end: 33, res: "pr", block: 0 }, { start: 38, end: 54, res: "doc", block: 0 }];
  fake.exec = () => jl(header, logLine("c1"), { type: "splice", at: 0, count: 2 }, user("u1", "see https://x.com"),
    { ...asst("a1", text), links }, end);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  v.render(cx);
  const rows = lastList._args.render({ start: 0, end: lastList._args.n });
  const views = (el) => { const out = []; (function walk(n) { if (!n) return; if (n.tag === "md") out.push(n._a.text); (n.kids ?? []).forEach(walk); })(el); return out; };
  const all = rows.flatMap(views);
  assert.ok(all.includes("PR: [https://github.com/o/r/pull/9](https://github.com/o/r/pull/9) and /home/me/plan.md"), JSON.stringify(all));
  assert.ok(all.includes("see https://x.com"), "a user row is not rewritten");
  const plain = rowHeight({ ...asst("a1", text) }, v.colWidth());
  assert.equal(v.height(v.feed().rows.find((r) => r.id === "a1")), plain, "the height is guessed from the text as written");
  lastList._h.on_item_secondary_click("a1", { button: "right", position: { x: 0, y: 10 }, local_position: { x: 50, y: 10 } }, cx);
  assert.equal(log.overlays.at(-1).props.items.at(-1).args.text, text, "Copy message copies the text as written");
});


test("a feed with a new cursor version drops the rows read with the old ids; Show in chat then finds the row (Codex R2 P1)", async () => {
  const { KEY_JUMP } = await import("../mods/flockbook/resources.js");
  const chat = new ChatView(fakeCx());
  const f = chat.feed();
  const codex = (cursor, start) => ({ ...logLine(cursor), agent: "codex", start });
  // Before the update: the tail and an older page, Codex ids numbered from each range's start.
  applyFeed(f, parseAnswer(jl(header, codex("1.9c1d.5000.9000.aa", 5000), { type: "splice", at: 0, count: 2 }, user("cx1", "old tail"), asst("cx2", "x"), end).stdout));
  applyOlder(f, parseAnswer(jl(header, { type: "older", path: "/logs/s.jsonl", start: 2000, count: 2 }, user("cx1-older", "a"), asst("cx3", "b"), end).stdout), 5000);
  assert.equal(f.rows.length, 4);
  // After it: the same log, the same start, a "2." cursor and offset ids. The older page had the old ids: gone.
  applyFeed(f, parseAnswer(jl(header, codex("2.9c1d.5000.9000.bb", 5000), { type: "splice", at: 0, count: 2 }, user("cx@5000", "old tail"), asst("cx@6100", "x"), end).stdout));
  assert.deepEqual(f.rows.map((r) => r.id), ["cx@5000", "cx@6100"]);
  assert.equal(olderFrom(f), 5000, "older rows are read again from the tail's start, with the new ids");
  // Resources names the row by its offset id: the chat scrolls to it.
  calls.length = 0;
  fake.shared[KEY_JUMP] = { terminal: "t1", row: "cx@6100", at: 7 };
  chat.screen = "chat"; fake.shared["flockbook.screen"] = "chat";
  smallScreen(chat).tick(fakeCx());
  assert.equal(calls.filter((c) => c[0] === "scroll_to_item").length, 1);
  assert.equal(placeOf(chat), chat.heightOf(1));
});


// Pictures (feat/chat-images): a terminal on this machine, a helper with `picture`.
const PIC = { digest: "d1", offset: 40, index: 0, width: 400, height: 200, mime: "image/png" };
function picHelper(opened) {
  return (cmd, args) => {
    if (cmd === "open" || cmd === "xdg-open") { opened.push(args); return { code: 0, stdout: "", stderr: "" }; }
    if (args[0] === "version") return jl({ ...header, command: "version" }, { type: "version", commands: ["feed", "picture"] }, end);
    if (args[0] === "picture") {
      const full = args.includes("--full");
      return jl({ ...header, command: "picture" }, { type: "picture", ok: true, path: `${fake.appHome}/flockbook/pictures/${full ? "full" : "t"}-d1.png` }, end);
    }
    return jl(header, logLine("c1"), { type: "splice", at: 0, count: 1 }, { ...user("u1", "look"), images: 1, pics: [PIC] }, end);
  };
}
const find = (el, tag) => (el?.tag === tag ? [el] : []).concat(...(el?.kids ?? []).map((k) => find(k, tag)));

test("pictures: a local feed asks for them; a tile waits, then draws the thumbnail", async () => {
  forgetCommands();
  const opened = []; fake.exec = picHelper(opened);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); await cx.settle(); v.width = 900;
  const feed = log.exec.find(([, a]) => a[0] === "feed");
  assert.ok(feed[1].includes("--pictures"));
  v.render(cx);
  let row = lastList._args.render({ start: 0, end: 1 })[0];
  assert.equal(find(row, "image").length, 0, "loading: a box, no picture yet");
  assert.doesNotMatch(textOf(row), /1 image/);
  v.lastPoll = Date.now(); await v.tick(cx); await cx.settle();
  const ask = log.exec.find(([, a]) => a[0] === "picture");
  assert.ok(ask[1].includes("--box"));
  v.render(cx);
  row = lastList._args.render({ start: 0, end: 1 })[0];
  assert.deepEqual(find(row, "image").map((e) => e._a.path), ["flockbook/pictures/t-d1.png"]);
});

test("pictures: a click on one opens the viewer on it; elsewhere it does not", async () => {
  forgetCommands();
  const opened = []; fake.exec = picHelper(opened);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); await cx.settle(); v.width = 900; v.render(cx);
  const row = v.feed().rows[0], w = v.colWidth();
  const b = pictureBox(row, w), pad = Math.max(GUTTER, Math.floor((900 - w) / 2));
  v.press = { x: pad + b.x + 5, y: b.y + 5, at: Date.now() };
  lastList._h.on_item_click("u1", cx); await cx.settle();
  const views = () => log.overlays.filter((o) => o.props?.view === "viewer");
  assert.equal(views().length, 1);
  assert.deepEqual([views()[0].kind, views()[0].width, views()[0].height, views()[0].props.i, views()[0].props.log], ["window", 1, 1, 0, v.feed().path]);
  assert.equal(views()[0].props.pics[0].digest, "d1");
  assert.deepEqual(opened, [], "the default app does not open");
  v.press = { x: pad + b.x + 5, y: 2, at: Date.now() };
  lastList._h.on_item_click("u1", cx); await cx.settle();
  assert.equal(views().length, 1);
});

test("pictures: a right-click on one puts Open picture first", async () => {
  forgetCommands();
  fake.exec = picHelper([]);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); await cx.settle(); v.width = 900; v.render(cx);
  const row = v.feed().rows[0], w = v.colWidth();
  const b = pictureBox(row, w), pad = Math.max(GUTTER, Math.floor((900 - w) / 2));
  lastList._h.on_item_secondary_click("u1", { local_position: { x: pad + b.x + 5, y: b.y + 5 } });
  const menu = log.overlays.at(-1);
  assert.equal(menu.props.items[0].label, "Open picture");
  assert.equal(menu.props.items[0].args.pic.digest, "d1");
});

test("pictures: Open picture in the menu is opened by the chat view, once; the popup only asks (owner check 4)", async () => {
  forgetCommands();
  const opened = []; fake.exec = picHelper(opened);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); await cx.settle(); v.width = 900; v.render(cx);
  const row = v.feed().rows[0], w = v.colWidth();
  const b = pictureBox(row, w), pad = Math.max(GUTTER, Math.floor((900 - w) / 2));
  lastList._h.on_item_secondary_click("u1", { local_position: { x: pad + b.x + 5, y: b.y + 5 } });
  const menu = log.overlays.at(-1);
  // The popup: a click closes it and runs nothing that must outlive it.
  fake.props = { view: "menu", items: menu.props.items, overlay: "o9" };
  const before = log.exec.length;
  byId(new MenuView(fakeCx()).render(fakeCx()), "menu-0")._h.on_click({}, fakeCx());
  await cx.settle();
  assert.equal(log.closed.at(-1), "o9");
  assert.equal(log.exec.length, before, "the popup calls no helper and no open");
  assert.deepEqual(opened, []);
  // The chat view takes the ask and opens the full picture.
  v.lastPoll = Date.now(); await v.tick(cx); await cx.settle(); await cx.settle();
  const full = log.exec.filter(([, a]) => a[0] === "picture" && a.includes("--full"));
  assert.equal(full.length, 1);
  assert.deepEqual(opened, [[`${fake.appHome}/flockbook/pictures/full-d1.png`]]);
  // Once: the next tick does not open it again.
  await v.tick(cx); await cx.settle();
  assert.equal(opened.length, 1);
});

test("Open picture: an old ask (kept over a restart) opens nothing", async () => {
  const { KEY_OPEN_PIC, takeOpenPicture } = await import("../mods/flockbook/menu.js");
  const calls = [];
  fake.shared[KEY_OPEN_PIC] = { log: "/l", pic: PIC, at: Date.now() - 60000 };
  assert.ok(takeOpenPicture(null, (...a) => { calls.push(a); return { path: "/x" }; }));
  assert.deepEqual(calls, []);
  assert.equal(fake.shared[KEY_OPEN_PIC] ?? null, null);
});

test("pictures: none for a terminal on another machine (no helper call either)", async () => {
  assert.equal(await ChatView.prototype.picturesOn.call({}, { address: "box2/t1" }), false);
});

test("pictures: a click hits the right one after scrolling, in a tool group folded and open", async () => {
  forgetCommands();
  const opened = [];
  const base = picHelper(opened);
  fake.exec = (cmd, args) => args?.[0] === "feed"
    ? jl(header, logLine("c1"), { type: "splice", at: 0, count: 3 }, user("u1", "one"), asst("a2", "two\n\nthree"), { ...tools("t3"), pics: [PIC, { ...PIC, digest: "d2", offset: 90 }] }, end)
    : base(cmd, args);
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); await cx.settle(); v.width = 900; v.render(cx);
  const S = 37; v.scroll.offset = () => ({ x: 0, y: S });
  const [r1, r2, row] = v.feed().rows, w = v.colWidth();
  const pad = Math.max(GUTTER, Math.floor((900 - w) / 2));
  const top = v.height(r1) + v.height(r2) - S;
  const pressAt = (b, tile) => { v.press = { x: pad + b.x + tile.x + 3, y: top + b.y + tile.y + 3, at: Date.now() }; };
  let b = pictureBox(row, w, false);
  pressAt(b, b.layout.tiles[1]);
  lastList._h.on_item_click("t3", cx); await cx.settle();
  const views = () => log.overlays.filter((o) => o.props?.view === "viewer");
  assert.equal(views().length, 1, "folded: the viewer opens");
  assert.equal(views()[0].props.pics[views()[0].props.i].digest, "d2", "on the second picture");
  assert.equal(v.open.has("t3"), false, "a picture click does not open the group");
  v.press = { x: pad + 3, y: top + 3, at: Date.now() };   // the chip
  lastList._h.on_item_click("t3", cx); await cx.settle();
  assert.equal(v.open.has("t3"), true);
  b = pictureBox(row, w, true);
  assert.ok(b.y > pictureBox(row, w, false).y, "open, the strip is under the calls");
  pressAt(b, b.layout.tiles[0]);
  lastList._h.on_item_click("t3", cx); await cx.settle();
  assert.equal(views().length, 2);
  assert.equal(views()[1].props.i, 0);
  assert.equal(v.open.has("t3"), true);
});
