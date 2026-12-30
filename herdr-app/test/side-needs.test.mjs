import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { fake, log, reset } from "./stub/herdr.mjs";
import { textOf, byId } from "./stub/ui.mjs";
import { fakeCx } from "./fake-cx.mjs";
import { agent, space } from "./fixtures.mjs";
import { SideView, tabMarks, monogram } from "../mods/flockbook/side.js";
import { NeedsView } from "../mods/flockbook/needs.js";
import { KEY_AGENT } from "../mods/flockbook/state.js";

const tab = (id, status) => ({ id, status });

beforeEach(() => {
  reset();
  fake.spaces = [space("sp1", { name: "flock book", tabs: [tab("a", "working"), tab("b", null)] }),
    space("sp2", { name: "api", active: false, tabs: [1, 2, 3, 4, 5, 6].map((i) => tab(`x${i}`, "done")) })];
  fake.agents = [agent("t1", "blocked", { tab_name: "fix login" }), agent("t2", "working"), agent("t3", "blocked", { space: "sp2", space_name: "api" })];
});

test("the three sidebar preferences work independently in docked and floating views", () => {
  const choices = ["off", "on"];
  fake.shared["flockbook.expandedSpaces"] = ["sp1"];
  for (const peek of [false, true]) {
    fake.props = { peek };
    const view = new SideView(fakeCx());
    for (const compact of choices) {
      for (const expand of choices) {
        for (const highlight of choices) {
          const file = { compact_workspaces: compact, expandable_workspaces: expand, highlight_workspaces: highlight };
          fake.shared["flockbook.config"] = { file };
          const el = view.render(fakeCx());
          const header = byId(el, "space-sp1");
          const agent = byId(el, "agent-content-t1");
          assert.equal(header._a.h, compact === "on" ? 28 : 34);
          assert.match(textOf(header), /flock book/);
          assert.equal(header.kids[0]._a.border_color, highlight === "on" ? "#foreground" : undefined);
          assert.equal(!!byId(el, "agents-toggle-sp1"), expand === "on");
          assert.equal(!!agent, expand === "on");
          assert.equal(header._a.bg, agent ? "#chrome" : "#selected");
          if (agent) {
            assert.equal(agent._a.h, compact === "on" ? 24 : 28);
            assert.equal(agent._a.bg, "#selected");
          }
        }
      }
    }
  }
});

test("hover initials to expand a workspace, open a named agent and collapse without selecting the workspace", () => {
  fake.shared["flockbook.config"] = { file: { expandable_workspaces: "on" } };
  fake.spaces.push(space("empty", { name: "No agents", active: false }));
  fake.agents[1].pane_name = "Build runner";
  const cx = { ...fakeCx(), stop_propagation() {} }, view = new SideView(cx);
  const render = () => view.render(cx);
  const toggle = () => byId(render(), "agents-toggle-sp1");
  assert.equal(byId(render(), "agents-toggle-empty"), null);
  assert.equal(textOf(toggle()), "FB");
  toggle()._h.on_hover(true, cx);
  assert.equal(textOf(toggle()), "+");
  toggle()._h.on_click({}, cx);
  assert.equal(textOf(toggle()), "−");
  assert.equal(log.run.length, 0);
  toggle()._h.on_hover(false, cx);
  assert.equal(textOf(toggle()), "FB");
  assert.match(textOf(byId(render(), "side-agent-t1")), /fix login/);
  assert.equal(byId(render(), "side-agent-t3"), null);
  const named = byId(render(), "side-agent-t2");
  assert.match(textOf(named), /Build runner/);
  named._h.on_click({}, cx);
  assert.equal(fake.shared[KEY_AGENT], "t2");
  toggle()._h.on_click({}, cx);
  assert.equal(byId(render(), "side-agent-t1"), null);
});

test("expanded sidebar highlights only the current agent and follows tab changes", () => {
  fake.shared["flockbook.config"] = { file: { expandable_workspaces: "on" } };
  const cx = { ...fakeCx(), stop_propagation() {} }, view = new SideView(cx);
  fake.shared["flockbook.expandedSpaces"] = ["sp1", "sp2"];
  const row = id => byId(view.render(cx), "agent-content-" + id);
  byId(view.render(cx), "side-agent-t2")._h.on_click({}, cx);
  const outer = byId(view.render(cx), "side-agent-t2");
  assert.equal(outer._a.bg, undefined);
  assert.equal(outer._a.pl, 32);
  assert.equal(row("t2")._a.pl, undefined);
  assert.equal(row("t2")._a.bg, "#selected");
  const header = () => byId(view.render(cx), "space-sp1")._a.bg;
  assert.equal(header(), "#chrome");
  const toggle = () => byId(view.render(cx), "agents-toggle-sp1")._h.on_click({}, cx);
  toggle();
  assert.equal(header(), "#selected");
  toggle();
  assert.equal(header(), "#chrome");
  assert.equal(row("t2")._a.text_color, "#foreground");
  assert.equal(row("t1")._a.bg, undefined);
  fake.spaces[0].tabs = [{ id: "tb-t1", active: true }];
  assert.equal(row("t1")._a.bg, "#selected");
  assert.equal(row("t2")._a.bg, undefined);
  assert.equal(row("t3")._a.bg, undefined);
  fake.shared["flockbook.screen"] = "overview";
  assert.equal(row("t1")._a.bg, undefined);
  assert.equal(header(), "#selected");
});

test("show nested live helpers once, peek a remote helper and follow a kept child to chat", () => {
  fake.shared["flockbook.config"] = { file: { expandable_workspaces: "on" } };
  fake.agents = [agent("ghost/t2", "blocked"), agent("ghost/t1", "working")];
  fake.terminals = [
    {address:"ghost/t2", parent:"ghost/t1", name:"Reviewer", state:"live"},
    {address:"ghost/t3", parent:"ghost/t2", name:"Test writer", state:"live", status:"working"},
    {address:"ghost/t4", parent:"ghost/t1", name:"Finished", state:"exited"},
  ];
  const cx = { ...fakeCx(), stop_propagation() {} }, view = new SideView(cx);
  byId(view.render(cx), "agents-toggle-sp1")._h.on_click({}, cx);
  const el = new SideView(cx).render(cx);
  const labels = textOf(byId(el, "spaces"));
  assert.match(labels, /Reviewer.*Test writer/);
  assert.equal(labels.match(/Reviewer/g).length, 1);
  assert.doesNotMatch(labels, /Finished/);
  byId(el, "side-agent-ghost/t3")._h.on_click({}, cx);
  assert.deepEqual(log.run.at(-1), ["terminal.peek", { terminal:"ghost/t3" }]);
  byId(el, "side-agent-ghost/t2")._h.on_click({}, cx);
  assert.equal(fake.shared[KEY_AGENT], "ghost/t2");
  fake.terminals[1].state = "exited";
  assert.equal(byId(view.render(cx), "side-agent-ghost/t3"), null);
});

test("a renamed tab has its new name in the list, also when its terminal was started with a name", () => {
  fake.shared["flockbook.config"] = { file: { expandable_workspaces: "on" } };
  fake.agents = [agent("t1", "working", { tab_name: "1" })];
  fake.terminals = [{ address: "t1", name: "release-lead", state: "live", parent: null }];
  const cx = { ...fakeCx(), stop_propagation() {} }, view = new SideView(cx);
  byId(view.render(cx), "agents-toggle-sp1")._h.on_click({}, cx);
  const name = (id) => textOf(byId(view.render(cx), "side-agent-" + id)).trim();
  assert.equal(name("t1"), "release-lead", "not renamed");
  fake.agents[0].tab_name = "Releases";
  assert.equal(name("t1"), "Releases");
  fake.agents[0].pane_name = "Old pane";
  assert.equal(name("t1"), "Releases", "alone in its tab");
  // A second agent in the tab keeps its own name; the tab's name is for the one that no other agent started.
  fake.agents.unshift(agent("t2", "idle", { tab: fake.agents[0].tab, tab_name: "Releases" }));
  fake.terminals.push({ address: "t2", name: "test-writer", state: "live", parent: "t1" });
  assert.deepEqual([name("t1"), name("t2")], ["Old pane", "test-writer"], "in a split tab a pane's name says more");
  delete fake.agents[1].pane_name;
  assert.deepEqual([name("t1"), name("t2")], ["Releases", "test-writer"]);
});

test("active initials and outlines follow the theme while idle initials stay muted", (t) => {
  t.after(() => { delete fake.theme; });
  fake.shared["flockbook.config"] = { file: { highlight_workspaces: "on", expandable_workspaces: "on" } };
  const cx = fakeCx(), view = new SideView(cx);
  for (const [background, foreground, ink] of [
    ["#ffffff", "#111111", "#000000"], ["#ececec", "#1d1d1f", "#000000"], ["#202020", "#eeeeee", "#ffffff"],
  ]) {
    fake.theme = { background, foreground, raised: background };
    const el = view.render(cx);
    const active = byId(el, "agents-toggle-sp1")._a;
    const idle = byId(el, "agents-toggle-sp2")._a;
    assert.equal(active.border_color, ink);
    assert.equal(active.text_color, ink);
    assert.equal(idle.border_color, undefined);
    assert.equal(idle.text_color, "#muted");
  }
});

test("highlighting works independently of expansion and includes live helpers", () => {
  const cx = fakeCx(), view = new SideView(cx);
  const header = () => byId(view.render(cx), "space-sp1");
  const file = { highlight_workspaces: "on" };
  fake.shared["flockbook.config"] = { file };
  assert.equal(header().kids[0]._a.border_color, "#foreground");
  assert.equal(byId(view.render(cx), "agents-toggle-sp1"), null);
  assert.equal(byId(view.render(cx), "side-agent-t2"), null);
  fake.agents[1].status = "done";
  assert.equal(header().kids[0]._a.border_color, undefined);
  assert.equal(header().kids[1]._a.text_color, "#foreground", "a workspace that waits for you (t1) is not dimmed");
  for (const a of fake.agents) if (a.status === "blocked") a.status = "idle";
  assert.equal(header().kids[1]._a.text_color, "#muted");
  fake.terminals = [{ address: "t4", parent: "t2", state: "live", status: "working" }];
  assert.equal(header().kids[0]._a.border_color, "#foreground");
  file.highlight_workspaces = "off";
  assert.equal(header().kids[0]._a.border_color, undefined);
  assert.equal(header()._a.bg, "#selected");
});

test("tab marks: up to 5 shown, else 3 and +N; monograms", () => {
  assert.equal(tabMarks([tab(1, "done"), tab(2, null)]).shown.length, 1);
  assert.deepEqual([tabMarks(Array(6).fill(tab(1, "done"))).shown.length, tabMarks(Array(6).fill(tab(1, "done"))).more], [3, 3]);
  // The 3 that matter most, in the tabs' order: a tab that waits is never behind the "+N".
  const many = ["done", null, null, "working", null, "blocked"].map((s, i) => ({ ...tab(i, s), agents: ["t1"] }));
  assert.deepEqual(tabMarks(many).shown.map((x) => x.status), ["done", "working", "blocked"]);
  assert.equal(monogram("flock book"), "FB");
  assert.equal(monogram("api"), "AP");
});

test("a space's initials are the Mac app's and the phone page's", async () => {
  // The cases of ChecksMonogram.swift and scripts/web-test.mjs, then names with a dash or a symbol between words.
  for (const [name, want] of [["Brandon's Brain", "BB"], ["Brandon’s Brain", "BB"], ["O'Neil Lab", "OL"], ["Don't Panic", "DP"],
    ["[ME] Meadow · Migration", "MM"], ["OpenAtlas", "OA"], ["flockbook", "FL"], ["[ME]", "ME"],
    ["Studio – North", "SN"], ["Studio — North", "SN"], ["Docs & Tests", "DT"], ["api_server", "AS"], ["", "?"]])
    assert.equal(monogram(name), want, name);
});

test("side: Needs you badge, one row per space, clicks run herdr commands", () => {
  const el = new SideView(fakeCx()).render(fakeCx());
  assert.match(textOf(byId(el, "side-needs")), /Needs you 2/);
  assert.match(textOf(byId(el, "space-sp2")), /\+3/);
  byId(el, "space-sp2")._h.on_click({}, fakeCx());
  assert.deepEqual(log.run.slice(-2), [["space.select", { id: "sp2" }], ["layout.select", { stack: "screen", child: "chat" }]],
    "a workspace click leaves Needs you for that workspace's chat");
  assert.equal(fake.shared["flockbook.agent"], null, "the chat starts at that workspace's first agent");
  byId(el, "space-new")._h.on_click({}, fakeCx());
  assert.deepEqual(log.run.at(-1), ["space.new", undefined]);
  byId(el, "side-needs")._h.on_click({}, fakeCx());
  assert.deepEqual(log.run.at(-1), ["layout.select", { stack: "screen", child: "needs" }]);
});

test("needs: blocked agents of every space; pick one; open its chat", () => {
  const v = new NeedsView(fakeCx());
  let el = v.render(fakeCx());
  assert.match(textOf(byId(el, "needs-list")), /Needs you 2/);
  assert.ok(byId(el, "need-t1") && byId(el, "need-t3") && !byId(el, "need-t2"));
  assert.match(textOf(byId(el, "needs-detail")), /fix login/);
  const cx = fakeCx();
  byId(el, "need-t3")._h.on_click({}, cx);
  assert.equal(cx.notified, 1);
  el = v.render(fakeCx());
  byId(el, "needs-open")._h.on_click({}, fakeCx());
  assert.equal(fake.shared[KEY_AGENT], "t3");
});

test("needs: nothing waits, All clear", () => {
  fake.agents = [agent("t2", "working")];
  assert.match(textOf(new NeedsView(fakeCx()).render(fakeCx())), /All clear/);
});
