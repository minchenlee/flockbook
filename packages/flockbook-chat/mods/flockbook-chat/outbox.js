// Messages sent from the reply box that the conversation does not show yet. The agent writes a message in its log only
// when it takes it: right away when it rests, at the end of a step or a turn when it works. Until then the chat shows
// it here, under the list, so a sent message never just disappears.
import { div } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import * as sidecar from "./sidecar.js";
import { fill } from "./ui.js";

export const QUEUE_MS = 4000;     // how often the agent's own queue is asked for, while a message waits
export const GONE_MS = 20000;     // a message neither in the log nor in the queue is not shown longer than this
const HEAD = 60;                  // characters compared: the log may cut or wrap the rest

const compact = (s) => String(s ?? "").replace(/\s+/g, "");
const own = (rows) => (rows ?? []).filter((r) => r.k === "user" && r.from == null);
// Whether `text` (a row, a queued message) is the message `m`. With no typed text (files only) any one is: agents show
// an attached picture in their own words.
const is = (m, text) => compact(text).startsWith(compact(m.typed).slice(0, HEAD));
// The agents whose queue the helper reads; for others only the log tells.
const QUEUES = ["claude", "codex", "grok"];
// A command ("/compact", "!ls") is not a message: the log shows it in other words, or not at all.
export const isCommand = (text) => /^(\/[\w:.-]+(\s|$)|!)/.test(String(text ?? "").trim());

export class Outbox {
  constructor() { this.items = []; this.n = 0; this.askedAt = 0; this.busy = false; }

  // A message goes out now: `typed` by the owner, `text` with the files' paths. `rows`: the chat's rows at this moment (a same text from before is not this one).
  add(address, typed, text, rows, now = Date.now()) {
    const m = { id: ++this.n, address, typed, text, at: now, state: "sending", had: new Set(own(rows).map((r) => r.id)) };
    this.items.push(m);
    return m;
  }
  drop(m) { this.items = this.items.filter((x) => x !== m); }
  sent(m, now = Date.now()) { m.state = "sent"; m.at = now; }
  of(address) { return this.items.filter((m) => m.address === address); }

  // Takes away what the log has now, and what is gone. True when something changed.
  // `agent`: { working, kind }. A working agent whose queue cannot be read may take it at the end of its turn.
  settle(address, rows, agent = {}, now = Date.now()) {
    const hold = agent.working && !QUEUES.includes(agent.kind);
    const fresh = own(rows), taken = new Set(), n = this.items.length;
    this.items = this.items.filter((m) => {
      if (m.address !== address) return true;
      const row = fresh.find((r) => !m.had.has(r.id) && !taken.has(r.id) && is(m, r.text));
      if (row) { taken.add(row.id); return false; }
      if (hold && m.state === "sent") m.at = now;
      return m.state !== "sent" || now - m.at < GONE_MS;
    });
    // A row one message took is not the next one's.
    if (taken.size) for (const m of this.items) for (const id of taken) m.had.add(id);
    return this.items.length !== n;
  }

  // Which of them wait in the agent's own queue (Claude Code, Codex and Grok Build show theirs).
  async poll(cx, address, working, now = Date.now()) {
    const list = this.of(address).filter((m) => m.state !== "sending");
    if (!list.length || this.busy || now - this.askedAt < QUEUE_MS) return;
    this.askedAt = now;
    if (!working) { for (const m of list) if (m.state === "queued") this.sent(m, now); return; }
    this.busy = true;
    try {
      if (!(await sidecar.hasCommand("queue"))) return;
      const r = await sidecar.queue(address);
      if (r.error) return;
      const items = r.lines.find((l) => l.type === "queued")?.items ?? [];
      let changed = false;
      for (const m of list) {
        const waits = items.some((x) => x == null || is(m, x));
        if (waits && m.state !== "queued") { m.state = "queued"; changed = true; }
        // It left the queue: the log has it soon; the time counts from now.
        else if (!waits && m.state === "queued") { this.sent(m, now); changed = true; }
      }
      if (changed) cx.notify?.();
    } finally { this.busy = false; }
  }
}

const SAYS = { sending: "Sending…", sent: "Sent", queued: "Queued · the agent reads it when it gets there" };

// The waiting messages as bubbles, where the message will stand.
export function outboxView(items, t, width) {
  return v_flex().id("outbox").w_full().gap(6).items_end()
    .children(items.map((m) => v_flex().id(`out-${m.id}`).max_w(Math.floor(width * 0.78)).gap(4).items_end()
      .child(div().max_h(88).overflow_hidden().px(14).py(8).rounded(18).bg(fill(t, 1)).text_color(t.muted).text_size(14).child(m.text))
      .child(h_flex().px(4).text_size(11.5).text_color(t.dim).child(SAYS[m.state]))));
}
