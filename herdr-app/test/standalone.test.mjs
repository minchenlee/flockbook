// The chat and Resources as single blocks in a person's own layout (the gallery's mod cards), and the
// Flockbook layout as before: no layout.select on a stack that is not there, the Resources block says when there is
// no helper, and only the Resources window has a close button, Esc and takes the keyboard when it opens.
import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { fake, log, reset } from "./stub/herdr.mjs";
import { textOf, byId } from "./stub/ui.mjs";
import { fakeCx } from "./fake-cx.mjs";
import { agent, space } from "./fixtures.mjs";
import * as R from "../mods/flockbook/resources.js";
import { forgetCommands } from "../mods/flockbook/sidecar.js";
import { syncScreen } from "../mods/flockbook/top.js";
import { showScreen } from "../mods/flockbook/state.js";

const jl = (...lines) => ({ code: 0, stdout: lines.map((l) => JSON.stringify(l)).join("\n") + "\n", stderr: "" });
const header = (cmd) => ({ type: "header", protocol: 1, sidecar: "0.1.0", cmd });
const end = (cursor = "c1", full = true) => ({ type: "end", ok: true, ms: 1, cursor, full });
const res = (id, last_ts) => ({ type: "res", id, kind: "link", target: `https://x.com/${id}`, title: id, detail: "x.com", row: `r-${id}`, first_ts: last_ts, last_ts, mentions: 1 });
function helper(commands = ["version", "feed", "resources"], items = [res("a", 10)]) {
  fake.exec = (_cmd, args) => {
    if (args[0] === "version") return jl(header("version"), { type: "version", commands }, end());
    if (args[0] === "resources") return jl(header("resources"), ...items, end());
    return jl(header(args[0]), { type: "end", ok: true, ms: 1 });
  };
}
const fb = (id, view) => ({ id, type: "block", content: { mod: "flockbook", props: { view } } });
// A person's own layout: their tabs, and one Flockbook block beside them. No stack "screen".
const mine = (...views) => ({ id: "root", type: "row", children: [{ id: "panes", type: "block", content: { tab: "active" } }, ...views.map((v) => fb(`my-${v}`, v))] });
// The Flockbook layout's screens.
const own = () => ({ id: "root", type: "row", children: [{ id: "work", type: "column", children: [fb("top", "top"),
  { id: "screen", type: "stack", active: "chat", children: [fb("chat", "chat"), fb("needs", "needs"), { id: "tab", type: "column", children: [] }] }] }] });
const selects = () => log.run.filter(([n]) => n === "layout.select");
function cxWithFocus() {
  const cx = fakeCx();
  cx.focused = 0;
  cx.focus_handle = () => ({ focus() { cx.focused++; }, is_focused: () => false });
  return cx;
}
const runAfter = (cx, ms) => { for (const t of cx.timers.filter((t) => t.once && t.ms === ms)) t.f(cx); };

beforeEach(() => {
  reset(); forgetCommands(); R.forgetResources(); R.forgetCache();
  fake.spaces = [space("sp1", { tabs: [{ id: "tb-t1", index: 1, name: "1", active: true, status: "idle", panes: 1, settled: false }] })];
  fake.agents = [agent("t1", "idle")];
});

// G1
test("own layout with no stack 'screen': a tab change selects nothing", () => {
  fake.layout = mine("chat");
  syncScreen({});
  showScreen("chat");
  assert.deepEqual(selects(), []);
});

test("the Flockbook layout, and a layout not known yet: the screen is selected as before", () => {
  fake.layout = own();
  syncScreen({});
  assert.deepEqual(selects(), [["layout.select", { stack: "screen", child: "chat" }]]);
  log.run = []; fake.layout = null;
  syncScreen({});
  assert.deepEqual(selects(), [["layout.select", { stack: "screen", child: "chat" }]]);
});

// G2
test("Resources block, no helper: says so and where to get it, no endless 'Reading'", async () => {
  fake.layout = mine("resources"); fake.props = { view: "resources" };
  const cx = cxWithFocus();
  const v = new R.ResourcesView(cx);
  await cx.settle();
  const text = textOf(v.render(cx));
  assert.match(text, /No Flockbook helper/);
  assert.match(text, /flockbook\/releases/);
  assert.doesNotMatch(text, /Reading this chat/);
});

test("Resources block, a helper with no resources command: says it is too old", async () => {
  helper(["version", "feed"]);
  fake.layout = mine("resources"); fake.props = { view: "resources" };
  const cx = cxWithFocus();
  const v = new R.ResourcesView(cx);
  await cx.settle();
  assert.match(textOf(v.render(cx)), /Helper too old/);
});

test("Resources block: once the helper is there, the list shows", async () => {
  fake.layout = mine("resources"); fake.props = { view: "resources" };
  const cx = cxWithFocus();
  const v = new R.ResourcesView(cx);
  await cx.settle();
  helper();
  R.forgetResources();
  await R.pollResources(cx, true, true);
  const text = textOf(v.render(cx));
  assert.doesNotMatch(text, /No Flockbook helper/);
  assert.ok(byId(v.render(cx), "res-a"), "the item's row");
});

// G3
test("Resources block: no close button, Esc does nothing, it does not take the keyboard", async () => {
  helper();
  fake.layout = mine("resources"); fake.props = { view: "resources" };
  fake.shared[R.KEY_OPEN] = null;
  const cx = cxWithFocus();
  const v = new R.ResourcesView(cx);
  await cx.settle();
  runAfter(cx, 16);
  assert.equal(cx.focused, 0, "no focus on open");
  const root = v.render(cx);
  assert.equal(byId(root, "res-close"), null);
  root._h.on_key_down({ key: "escape" }, cx);
  assert.equal(log.closed, undefined);
});

test("Resources block with no chat in the layout: no 'Show in chat'", async () => {
  helper();
  fake.layout = mine("resources"); fake.props = { view: "resources" };
  const cx = cxWithFocus();
  const v = new R.ResourcesView(cx);
  await cx.settle();
  v.hover = "a";
  const root = v.render(cx);
  assert.ok(byId(root, "res-copy-a"));
  assert.equal(byId(root, "res-jump-a"), null);
  fake.layout = mine("resources", "chat");
  assert.ok(byId(v.render(cx), "res-jump-a"), "with a chat block: there");
});

test("Resources window (the Flockbook overlay): close button, Esc closes, it takes the keyboard, as before", async () => {
  helper();
  fake.layout = own(); fake.props = { view: "resources", drawer: false };
  fake.shared[R.KEY_OPEN] = "o1"; fake.shared[R.KEY_RUN] = R.RUN;
  const cx = cxWithFocus();
  const v = new R.ResourcesView(cx);
  await cx.settle();
  runAfter(cx, 16);
  assert.equal(cx.focused, 1, "focused after the first frame");
  v.hover = "a";
  const root = v.render(cx);
  assert.ok(byId(root, "res-close"));
  assert.ok(byId(root, "res-jump-a"));
  root._h.on_key_down({ key: "escape" }, cx);
  assert.deepEqual(log.closed, ["o1"]);
  assert.equal(fake.shared[R.KEY_OPEN], null);
});
