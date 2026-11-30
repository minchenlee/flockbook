// Chat search in the mod: the jump window (feedstate.js), the find bar's state (find.js) and the marks
// (mdblocks.js: where a match in a row's text is in each TextView's markdown).
import { test } from "node:test";
import assert from "node:assert/strict";
import { emptyFeed, applyFeed, applyOlder, olderFrom, openWindow, newerFrom, applyNewer, closeWindow, liveRows } from "../mods/flockbook/feedstate.js";
import { newFind, searchFrom, applySearch, label, step, current, marksFor, progress, LIMIT } from "../mods/flockbook/find.js";
import { codeMarkdown, codeCopyText, linkedMarkdown, markRanges, markdownView, splitBlocks, tableCells, MARK, MARK_CURRENT } from "../mods/flockbook/mdblocks.js";

const row = (id, text = id) => ({ type: "row", id, k: "assistant", text });
const feed = (start, ids, path = "/l", size = 9000) => ({ lines: [{ type: "log", path, start, size, cursor: "3.a." + start + "." + size + ".x" }, { type: "splice", at: 0, count: ids.length }, ...ids.map((i) => row(i))] });
const older = (start, ids, path = "/l") => ({ lines: [{ type: "older", path, start, count: ids.length }, ...ids.map((i) => row(i))] });
const newer = (start, end, more, ids, path = "/l") => ({ lines: [{ type: "newer", path, start, end, more, count: ids.length }, ...ids.map((i) => row(i))] });
const ids = (f) => f.rows.map((r) => r.id);

test("a jump window shows the part around a hit, pages both ways, and joins the tail", () => {
  const f = emptyFeed("t1");
  applyFeed(f, feed(8000, ["t1", "t2", "t3"]));
  assert.ok(openWindow(f, older(1000, ["a", "hit"]), 2000));
  assert.deepEqual(ids(f), ["a", "hit"]);
  assert.deepEqual(liveRows(f).map((r) => r.id), ["t1", "t2", "t3"]);
  // Up: the page before the window, on top of it.
  assert.equal(olderFrom(f), 1000);
  assert.equal(applyOlder(f, older(0, ["z"]), 1000), 1);
  assert.deepEqual(ids(f), ["z", "a", "hit"]);
  assert.equal(olderFrom(f), null);
  // The tail goes on while the window is open, and nothing drawn changes.
  const grow = { lines: [{ type: "log", path: "/l", start: 8000, size: 9500, cursor: "3.a.8000.9500.y" }, { type: "splice", at: 3, count: 4 }, row("t4")] };
  assert.equal(applyFeed(f, grow), -1);
  assert.deepEqual(ids(f), ["z", "a", "hit"]);
  assert.deepEqual(liveRows(f).map((r) => r.id), ["t1", "t2", "t3", "t4"]);
  // Down: an answer for another place is dropped; the right one goes under.
  assert.deepEqual(newerFrom(f), { after: 2000, until: 8000 });
  assert.equal(applyNewer(f, newer(2000, 5000, true, ["b"]), 1234), 0);
  assert.equal(applyNewer(f, newer(2000, 5000, true, ["b"]), 2000), 1);
  assert.deepEqual(ids(f), ["z", "a", "hit", "b"]);
  // The last page reaches the tail's start: one list, the tail's copy of a row both have.
  const kept = f.rows[1];
  assert.equal(applyNewer(f, newer(5000, 8000, false, ["c", "t1"]), 5000), 2);
  assert.equal(f.win, null);
  assert.deepEqual(ids(f), ["z", "a", "hit", "b", "c", "t1", "t2", "t3", "t4"]);
  assert.equal(f.rows[1], kept);
  assert.equal(f.rows[5], f.tail[0]);
  assert.equal(olderFrom(f), null);
});

test("the tail moves on while the window pages: it pages on to the new start", () => {
  const f = emptyFeed("t1");
  applyFeed(f, feed(8000, ["t1"]));
  openWindow(f, older(1000, ["hit"]), 2000);
  // A new tail range: further on in the log.
  applyFeed(f, feed(12000, ["u1"], "/l", 13000));
  assert.ok(f.win);
  applyNewer(f, newer(2000, 8000, false, ["b"]), 2000);
  assert.ok(f.win, "8000 is not the tail's start any more");
  assert.deepEqual(newerFrom(f), { after: 8000, until: 12000 });
  applyNewer(f, newer(8000, 12000, false, ["c"]), 8000);
  assert.equal(f.win, null);
  assert.deepEqual(ids(f), ["hit", "b", "c", "u1"]);
});

test("a hit near the end joins the tail at once; another log or Back to newest closes the window", () => {
  const f = emptyFeed("t1");
  applyFeed(f, feed(8000, ["t1", "t2"]));
  assert.ok(openWindow(f, older(6000, ["x", "t1"]), 8100));
  assert.equal(f.win, null);
  assert.deepEqual(ids(f), ["x", "t1", "t2"]);
  // Nothing came, another log: no window.
  assert.equal(openWindow(f, older(0, []), 10), false);
  assert.equal(openWindow(f, older(0, ["q"], "/other"), 10), false);
  openWindow(f, older(100, ["q"]), 200);
  assert.ok(f.win);
  assert.equal(applyFeed(f, feed(0, ["n1"], "/new")), 0);
  assert.equal(f.win, null);
  assert.deepEqual(ids(f), ["n1"]);
  applyFeed(f, feed(500, ["n2"], "/new"));
  openWindow(f, older(0, ["q"], "/new"), 100);
  assert.ok(f.win);
  assert.ok(closeWindow(f));
  assert.deepEqual(ids(f), ["n2"]);
  assert.equal(closeWindow(f), false);
});

const hit = (row, at, line = 0) => ({ type: "hit", row, k: "assistant", at, line, upto: line + 1 });
const part = (hits, end) => ({ lines: hits, end: { type: "end", ok: true, path: "/l", hits: hits.length, capped: false, ...end } });

test("the find bar counts newest first while the parts come in, from the top once all are read", () => {
  const s = newFind("  word ", 1);
  assert.equal(s.q, "word");
  assert.deepEqual(searchFrom(s), { before: null, path: null });
  assert.equal(label(s).searching, "Searching… 0%");
  assert.equal(applySearch(s, part([hit("r9", [[0, 4], [10, 14]]), hit("r5", [[3, 7]])], { before: 600, size: 1000, more: true }), { before: null, path: null }), 3);
  assert.deepEqual(s.matches.map((m) => [m.row, m.start]), [["r9", 10], ["r9", 0], ["r5", 3]]);
  assert.deepEqual(label(s), { count: "1 / 3", searching: "Searching… 40%" });
  // An answer for another part is dropped.
  assert.equal(applySearch(s, part([hit("x", [[0, 1]])], { before: 0, size: 1000, more: false }), { before: 999, path: "/l" }), 0);
  assert.deepEqual(searchFrom(s), { before: 600, path: "/l" });
  // Next goes older and stops at the oldest found so far while parts are left.
  step(s, 1); step(s, 1); step(s, 1);
  assert.equal(current(s).row, "r5");
  applySearch(s, part([hit("r1", [[1, 5]])], { before: 0, size: 1000, more: false }), { before: 600, path: "/l" });
  assert.equal(progress(s), 1);
  // r5 is the third newest of 4: the second from the top.
  assert.deepEqual(label(s), { count: "2 / 4", searching: "" });
  assert.equal(step(s, 1).row, "r1");
  assert.equal(step(s, 1).row, "r9", "wraps once all is read");
  assert.equal(step(s, -1).row, "r1");
  assert.deepEqual(marksFor(s, "r9"), [{ start: 10, end: 14, current: false }, { start: 0, end: 4, current: false }]);
  assert.deepEqual(marksFor(s, "r1"), [{ start: 1, end: 5, current: true }]);
  assert.equal(marksFor(s, "none"), null);
  assert.equal(searchFrom(s), null);
});

test("the find bar stops at 500 matches, says so, and reads nothing for an empty query", () => {
  const s = newFind("a");
  const many = Array.from({ length: 300 }, (_v, i) => hit("r" + i, [[0, 1], [2, 3]]));
  applySearch(s, part(many, { before: 500, size: 1000, more: true }), { before: null, path: null });
  assert.equal(s.matches.length, LIMIT);
  assert.equal(s.capped, true);
  assert.equal(searchFrom(s), null);
  assert.equal(label(s).count, "1 / 500+");
  const e = newFind("   ");
  assert.equal(searchFrom(e), null);
  assert.deepEqual(label(e), { count: "", searching: "" });
  const none = newFind("zz");
  applySearch(none, part([], { before: 0, size: 10, more: false }), { before: null, path: null });
  assert.equal(label(none).count, "No results");
  const bad = newFind("zz");
  applySearch(bad, { error: { code: "read" }, lines: [] }, { before: null, path: null });
  assert.equal(label(bad).count, "Search failed");
});

test("the same log rewritten shorter closes the window; a tail that only grows keeps it", () => {
  const f = emptyFeed("t1");
  applyFeed(f, feed(8000, ["t1", "t2"]));
  assert.ok(openWindow(f, older(1000, ["a", "hit"]), 2000));
  applyFeed(f, { lines: [{ type: "log", path: "/l", start: 8000, size: 9600, cursor: "3.a.8000.9600.y" }, { type: "splice", at: 2, count: 3 }, row("t3")] });
  assert.ok(f.win, "a longer log keeps the window");
  assert.equal(applyFeed(f, feed(100, ["n1"], "/l", 400)), 0);
  assert.equal(f.win, null);
  assert.deepEqual(ids(f), ["n1"]);
  assert.equal(olderFrom(f), 100);
  // A page asked for before the rewrite comes late: it is of the old log and opens nothing.
  const gen = f.gen;
  applyFeed(f, feed(50, ["r1"], "/l", 200));
  assert.equal(openWindow(f, older(0, ["old"]), 100, gen), false);
  assert.equal(applyOlder(f, older(0, ["old"]), olderFrom(f), gen), 0);
  assert.deepEqual(ids(f), ["r1"]);
  assert.ok(openWindow(f, older(0, ["new"]), 100, f.gen), "a page of this log still opens");
});

// codeMarkdown as it was before marks, to check the new one writes the same.
const NB = String.fromCharCode(0xa0);
const oldCode = (text) => codeCopyText({ text }).split("\n").map((l) => {
  const e = l.replace(/\t/g, "    ").replace(/[!-/:-@[-`{-~]/g, "\\$&");
  return e.replace(/^ +/, (s) => NB.repeat(s.length)) || NB;
}).join("\\\n");

test("a code box's markdown is the same as before, and each character knows its place", () => {
  for (const t of ["", "a", "  two\n\tone tab\r\n\nend", "x = [1, 2]; // *ok*", "\t\tif (a) {\n    b();\n}", "中文 `code` 한국어", "   \n  x  "]) {
    const src = [];
    assert.equal(codeMarkdown(t, src, 7), oldCode(t), JSON.stringify(t));
    assert.equal(src.length, codeMarkdown(t).length);
  }
  const t = "let a = b*c;\n\tgo(a)";
  const src = [], md = codeMarkdown(t, src, 100);
  const [r] = markRanges(src, [{ start: 100 + t.indexOf("b*c"), end: 100 + t.indexOf("b*c") + 3 }]);
  assert.equal(md.slice(r.start, r.end), "b\\*c");
  const [g] = markRanges(src, [{ start: 100 + t.indexOf("go"), end: 100 + t.indexOf("go") + 2 }]);
  assert.equal(md.slice(g.start, g.end), "go");
});

test("prose marks skip the markup a link adds; a match inside a link marks its shown text", () => {
  const t = "See https://x.com/a_b now, a_b";
  const at = t.indexOf("https"), u = "https://x.com/a_b";
  const links = [{ start: at, end: at + u.length, res: "link", block: 0 }];
  const src = [], md = linkedMarkdown(t, links, 0, src);
  assert.equal(md, linkedMarkdown(t, links));
  assert.equal(src.length, md.length);
  const last = t.lastIndexOf("a_b");
  const [r] = markRanges(src, [{ start: last, end: last + 3 }]);
  assert.equal(md.slice(r.start, r.end), "a_b");
  const inLink = t.indexOf("a_b");
  const [l] = markRanges(src, [{ start: inLink, end: inLink + 3 }]);
  assert.equal(md.slice(l.start, l.end), "a\\_b", "the shown text, not the address");
  assert.deepEqual(markRanges(src, [{ start: 999, end: 1000 }]), []);
});

test("table cells know where they are in the line, an escaped pipe too", () => {
  const line = "  | a \\| b | `x|y` |  c |";
  const src = [];
  const cells = tableCells(line, src);
  assert.deepEqual(cells, tableCells(line));
  assert.deepEqual(cells, ["a | b", "`x|y`", "c"]);
  cells.forEach((c, i) => { assert.equal(src[i].length, c.length); for (let j = 0; j < c.length; j++) assert.equal(line[src[i][j]], c[j]); });
});

test("markdownView paints each match where it is drawn: prose, a code box, a table cell, CJK", () => {
  const text = "前言 搜尋 here\n\n```\nfind(搜尋)\n```\n\n| k | v |\n|---|---|\n| 搜尋 | 2 |\n";
  const all = []; let i = -1;
  while ((i = text.indexOf("搜尋", i + 1)) >= 0) all.push({ start: i, end: i + 2, current: all.length === 1 });
  const t = new Proxy({}, { get: () => "#000000" });
  const views = (el) => { const out = []; const walk = (e) => { if (!e || typeof e !== "object") return; if (e.tag === "md") out.push(e); (e.kids || []).forEach(walk); }; walk(el); return out; };
  const painted = views(markdownView("r", text, t, 600, 1, null, all)).filter((v) => v._a.marks).map((v) => v._a.marks.map(([a, b, c]) => [v._a.text.slice(a, b), c]));
  assert.deepEqual(painted, [[["搜尋", MARK]], [["搜尋", MARK_CURRENT]], [["搜尋", MARK]]]);
  // No marks: nothing painted.
  assert.ok(views(markdownView("r", text, t, 600)).every((v) => !v._a.marks));
  assert.equal(splitBlocks(text)[1].start, text.indexOf("find"));
});
