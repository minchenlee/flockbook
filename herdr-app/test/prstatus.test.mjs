// Pull request status in the Resources window (prstatus.js): the words, the asking, "Hand to agent".
import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { fake, reset } from "./stub/herdr.mjs";
import { textOf, byId } from "./stub/ui.mjs";
import { fakeCx } from "./fake-cx.mjs";
import { agent, space } from "./fixtures.mjs";
import * as P from "../mods/flockbook/prstatus.js";
import * as R from "../mods/flockbook/resources.js";
import { Composer } from "../mods/flockbook/composer.js";
import { parseConfig, KEY_CONFIG } from "../mods/flockbook/config.js";
import * as sidecar from "../mods/flockbook/sidecar.js";

const jl = (...lines) => ({ code: 0, stdout: lines.map((l) => JSON.stringify(l)).join("\n") + "\n", stderr: "" });
const header = (cmd) => ({ type: "header", protocol: 1, sidecar: "0.1.0", cmd });
const end = { type: "end", ok: true };
const URL = "https://github.com/acme/app/pull/12";
const STATUS = { type: "pr", url: URL, repo: "acme/app", number: 12, title: "Fix the login flow", state: "open", draft: false, review: "changes_requested",
  reviews: [{ author: "ann", state: "changes_requested" }], mergeable: "mergeable",
  checks: { state: "failure", passed: 4, failed: 2, pending: 0, skipped: 1, failing: [{ name: "tests", url: "https://x/2" }, { name: "lint", url: null }] },
  threads: { unresolved: 3, items: [{ path: "src/login.rs", line: 40, outdated: false, author: "ann", text: "This can be empty." }, { path: null, line: null, outdated: true, author: null, text: "Why?" }] } };
const ITEM = { type: "res", id: "r1", kind: "pr", title: "Fix the login flow", target: `${URL}/files`, detail: "acme/app #12", last_ts: 5 };
let calls, answer;
beforeEach(() => {
  reset(); sidecar.forgetCommands(); P.forgetPrs(); R.forgetResources(); R.forgetCache(); calls = []; answer = STATUS;
  fake.spaces = [space("sp1", { tabs: [] })];
  fake.agents = [agent("t1", "idle")];
  fake.exec = (_c, args) => {
    calls.push(args.slice(0, -2));
    if (args[0] === "version") return jl(header("version"), { type: "version", commands: ["feed", "resources", "pr-status"] }, end);
    if (args[0] === "pr-status") return answer.type === "error" ? jl(header("pr-status"), answer, { type: "end", ok: false }) : jl(header("pr-status"), answer, end);
    if (args[0] === "resources") return jl(header("resources"), ITEM, { type: "end", ok: true, cursor: "c1", full: true });
    return jl(header(args[0]), end);
  };
});
const asked = () => calls.filter((c) => c[0] === "pr-status");

test("a pull request's address", () => {
  assert.equal(P.prUrl(`${URL}/files#diff`), URL);
  assert.equal(P.prUrl(URL), URL);
  assert.equal(P.prUrl("https://github.com/acme/app/issues/12"), null);
  assert.equal(P.prUrl("https://github.com.evil.io/acme/app/pull/12"), null);
});

test("the words and the mark", () => {
  assert.deepEqual(P.prParts(STATUS).map((p) => p.text), ["2 checks failing", "Changes requested", "3 unresolved"]);
  assert.equal(P.prTone(STATUS), "bad");
  const ok = { ...STATUS, review: "approved", checks: { passed: 5, failed: 0, pending: 0 }, threads: { unresolved: 0, items: [] } };
  assert.deepEqual(P.prParts(ok).map((p) => p.text), ["Checks pass", "Approved"]);
  assert.equal(P.prTone(ok), "good");
  assert.equal(P.prNeedsWork(ok), false);
  const running = { ...ok, draft: true, review: "review_required", checks: { passed: 1, failed: 0, pending: 1 }, mergeable: "conflicting" };
  assert.deepEqual(P.prParts(running).map((p) => p.text), ["Draft", "1 check running", "Review needed", "Conflicts"]);
  assert.equal(P.prTone({ ...ok, review: "review_required", checks: { passed: 0, failed: 0, pending: 2 } }), "wait");
  assert.deepEqual(P.prParts({ ...STATUS, state: "merged" }).map((p) => p.text), ["Merged"], "merged: its last failing checks are no longer shown");
  assert.equal(P.prTone({ ...STATUS, state: "merged" }), "good");
  assert.equal(P.prLine({ ...ok, review: "none", checks: { passed: 0, failed: 0, pending: 0 } }), "#12 · No checks", "a pull request without checks says so");
  assert.equal(P.prNeedsWork({ ...STATUS, state: "merged" }), false);
  assert.deepEqual(P.prParts(null), []);
  assert.equal(P.prLine(STATUS), "#12 · 2 checks failing · Changes requested · 3 unresolved", "the number, as the text for the agent names it");
  assert.deepEqual(P.prNotes(STATUS), ["Changes were requested by ann."]);
  assert.deepEqual(P.prNotes(running), ["A draft: not marked ready for review yet.", "It has merge conflicts with its base branch.", "It waits for a review.", "1 check is still running."]);
  assert.deepEqual(P.prNotes({ ...STATUS, state: "merged" }), []);
  assert.equal(P.prWhy({ code: "gh-failed", message: "To get started with GitHub CLI, please run:  gh auth login" }), "gh is not signed in: run gh auth login in a terminal");
  assert.match(P.handText({ ...running, number: 15, url: "u", reviews: [], threads: { unresolved: 0, items: [] } }), /It is still a draft\.\nIt has merge conflicts with its base branch\.\nFind the cause, fix it, and tell me what you changed\.$/);
  assert.equal(P.prWhy({ code: "no-gh", message: "x" }), "gh is not installed");
});

test("the text for the agent says what GitHub says", () => {
  const text = P.handText(STATUS);
  assert.match(text, /^Please look at pull request #12 \(https:\/\/github\.com\/acme\/app\/pull\/12\)\./);
  assert.match(text, /Failing checks:\n- tests(: https:\/\/\S+)?\n- lint/);
  assert.match(text, /Changes were requested by ann\./);
  assert.match(text, /Unresolved review comments \(3\):\n- src\/login\.rs:40 \(ann\): This can be empty\.\n- \(no file\) \(outdated\): Why\?\n- and 1 more/);
});

test("asked one at a time, again only after a minute, never with the setting off", async () => {
  const items = [ITEM, { ...ITEM, id: "r2", target: "https://github.com/acme/app/pull/13" }, { ...ITEM, id: "r3", kind: "link", target: "https://example.com" }];
  assert.equal(await P.pollPrs(fakeCx(), items, "t1", 1_000_000), true);
  assert.deepEqual(asked().map((c) => c[2]), [URL]);
  assert.equal(P.prFor(ITEM.target, "t1").status.number, 12);
  await P.pollPrs(fakeCx(), items, "t1", 1_000_100);
  assert.deepEqual(asked().map((c) => c[2]), [URL, "https://github.com/acme/app/pull/13"]);
  assert.equal(await P.pollPrs(fakeCx(), items, "t1", 1_030_000), false, "nothing is due");
  assert.equal(asked().length, 2);
  // A failure later keeps the last answer.
  answer = { type: "error", code: "gh-failed", message: "HTTP 502" };
  await P.pollPrs(fakeCx(), [ITEM], "t1", 1_070_000);
  assert.equal(P.prFor(URL, "t1").status.number, 12);
  assert.equal(P.prFor(URL, "t1").error.code, "gh-failed");
  // The same pull request for an agent on another machine: that machine is asked too.
  assert.equal(P.prFor(URL, "box/t2"), null);
  fake.shared[KEY_CONFIG] = parseConfig(JSON.stringify({ pr_status: "off" }));
  const n = asked().length;
  assert.equal(await P.pollPrs(fakeCx(), items, "t1", 9_000_000), false);
  assert.equal(asked().length, n);
});

test("the Resources row: the status line, the details in place, Hand to agent fills the reply box and sends nothing", async () => {
  const cx = fakeCx();
  await R.pollResources(cx, true, true);
  const v = new R.ResourcesView(cx);
  await P.pollPrs(cx, [ITEM], v.address);
  let el = v.render(cx);
  assert.equal(textOf(byId(el, "res-pr-line-r1")), "#12 2 checks failing Changes requested 3 unresolved", "each word its own piece: they wrap, none is cut");
  assert.match(textOf(byId(el, "res-r1")), /acme\/app #12/, "the repository stays on the row");
  assert.equal(byId(el, "res-pr-r1"), null, "closed until asked");
  byId(el, "res-pr-line-r1")._h.on_click({}, cx);
  el = v.render(cx);
  assert.match(textOf(byId(el, "res-pr-r1")), /Changes were requested by ann\..*Failing checks.*tests.*lint.*Unresolved review comments.*src\/login\.rs:40.*ann: This can be empty\..*outdated.*and 1 more unresolved.*Hand to agent/s);
  const sends = () => calls.filter((c) => c[0] === "send").length;
  byId(el, "res-pr-hand-r1")._h.on_click({}, cx);
  assert.equal(sends(), 0, "nothing is sent");
  assert.equal(P.takeFill("someone-else"), null);
  const text = P.takeFill(v.address);
  assert.match(text, /^Please look at pull request #12/);
  assert.equal(P.takeFill(v.address), null, "taken once");
  // The setting off: the row is as before.
  fake.shared[KEY_CONFIG] = parseConfig(JSON.stringify({ pr_status: "off" }));
  el = v.render(cx);
  assert.equal(byId(el, "res-pr-line-r1"), null);
  assert.match(textOf(byId(el, "res-r1")), /acme\/app #12/);
});

test("the reply box takes the text after what is typed", () => {
  const c = new Composer(fakeCx());
  const a = agent("t1", "idle");
  c.box(a);
  c.setText("my note");
  P.fillReply(a.address, "Please look at pull request #12");
  c.box(a);
  assert.equal(c.input.value(), "my note\n\nPlease look at pull request #12");
  c.box(a);
  assert.equal(c.input.value(), "my note\n\nPlease look at pull request #12", "once");
});

test("failing checks open their page; gh signed out is said once over the group", async () => {
  const s = { ...STATUS, checks: { ...STATUS.checks, failing: [{ name: "tests", url: "https://ci.example/run/2" }, { name: "lint", url: null }] } };
  assert.match(P.handText(s), /- tests: https:\/\/ci\.example\/run\/2\n- lint\n/);
  assert.deepEqual(P.sharedWhy({ code: "gh", message: "gh: To get started with GitHub CLI, please run:  gh auth login" }).copy, "gh auth login");
  assert.equal(P.sharedWhy({ code: "none", message: "No answer." }), null);
});

test("the Resources window: gh signed out once over the group with its command; a check opens its page", async () => {
  answer = { type: "error", code: "gh", message: "gh: To get started with GitHub CLI, please run:  gh auth login" };
  const cx = fakeCx();
  await R.pollResources(cx, true, true);
  const v = new R.ResourcesView(cx);
  await P.pollPrs(cx, [ITEM], v.address);
  let el = v.render(cx);
  assert.match(textOf(byId(el, "res-pr-why")), /gh is not signed in.*gh auth login/s);
  assert.doesNotMatch(textOf(byId(el, "res-r1")), /not signed in/, "not on the row again");
  P.forgetPrs(); answer = STATUS;
  await P.pollPrs(cx, [ITEM], v.address);
  el = v.render(cx);
  assert.equal(byId(el, "res-pr-why"), null);
  byId(el, "res-pr-line-r1")._h.on_click({}, cx);
  el = v.render(cx);
  const opened = [];
  byId(el, "res-pr-check-r1-0")._h.on_click({}, { ...cx, open_url: (u) => opened.push(u), stop_propagation() {} });
  assert.deepEqual(opened, ["https://x/2"]);
  assert.equal(byId(el, "res-pr-check-r1-1")._h.on_click, undefined, "no address: nothing to open");
});
