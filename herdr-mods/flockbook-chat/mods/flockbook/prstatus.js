// What GitHub says about the pull requests in the Resources window (the helper's `pr-status`, docs/protocol.md):
// the checks, the review state, the unresolved review comments. The helper asks the person's own `gh`; the mod
// stores nothing. Asked only while the Resources window shows a pull request, one at a time, each at most once a
// minute, and never with the setting PR status off. "Hand to agent" only puts text in the reply box.
import { shared, setShared } from "herdr";
import * as sidecar from "./sidecar.js";
import { setting } from "./config.js";
import { machineOf } from "./state.js";

export const PR_MS = 60_000;      // one pull request is asked again after this
export const PR_MAX = 8;          // the newest pull requests of a list that are asked
export const KEY_FILL = "flockbook.composer.fill"; // { address, text }: the chat's reply box takes it once
export const prOn = () => setting("pr_status") === "on";

// "https://github.com/o/r/pull/12" for any address of that pull request (its files, a comment); null for others.
export function prUrl(target) {
  const m = /^https:\/\/github\.com\/([\w.-]+)\/([\w.-]+)\/pull\/(\d+)(?:[/?#]|$)/.exec(String(target ?? ""));
  return m ? `https://github.com/${m[1]}/${m[2]}/pull/${m[3]}` : null;
}

// (machine, url) → { at, status | error }: module data, shared by every copy of the mod in this run. The machine is
// the one whose `gh` answers (the agent's): another machine has another login, and maybe no `gh`.
const cache = new Map();
const keyOf = (url, address) => `${machineOf(address) ?? ""}\n${url}`;
let busy = false;
export const forgetPrs = () => { cache.clear(); busy = false; };
export const prFor = (target, address = null) => { const u = prUrl(target); return u ? cache.get(keyOf(u, address)) ?? null : null; };

// Asks the helper about the pull requests of `items` that are due: the newest first, one each call.
export async function pollPrs(cx, items, address, now = Date.now()) {
  if (!prOn() || busy) return false;
  const urls = [...new Set((items ?? []).filter((i) => i.kind === "pr").map((i) => prUrl(i.target)).filter(Boolean))].slice(0, PR_MAX);
  const due = urls.find((u) => now - (cache.get(keyOf(u, address))?.at ?? 0) >= PR_MS);
  if (!due) return false;
  busy = true;
  try {
    if (!(await sidecar.hasCommand("pr-status"))) { for (const u of urls) cache.set(keyOf(u, address), { at: now, error: { code: "old", message: "Update the Flockbook helper to see pull request status." } }); return false; }
    const r = await sidecar.prStatus(due, address);
    const line = r.lines?.find((l) => l.type === "pr");
    const had = cache.get(keyOf(due, address));
    // A failure keeps the last answer (shown as it was); with none, the reason shows.
    cache.set(keyOf(due, address), r.error || !line ? { at: now, status: had?.status ?? null, error: r.error ?? { code: "none", message: "No answer." } } : { at: now, status: line, error: null });
    cx?.notify?.();
    return true;
  } finally { busy = false; }
}

const n = (count, one, many) => `${count} ${count === 1 ? one : many}`;
// The words of a status, in reading order: [{ text, tone }] with tone "bad", "wait", "good" or "plain".
export function prParts(s) {
  if (!s) return [];
  const out = [];
  // A merged or closed one is over: its last checks and reviews are no longer something to act on.
  if (s.state === "merged") return [{ text: "Merged", tone: "good" }];
  if (s.state === "closed") return [{ text: "Closed", tone: "plain" }];
  if (s.draft) out.push({ text: "Draft", tone: "plain" });
  const c = s.checks ?? {};
  if (c.failed > 0) out.push({ text: `${n(c.failed, "check failing", "checks failing")}`, tone: "bad" });
  else if (c.pending > 0) out.push({ text: `${n(c.pending, "check running", "checks running")}`, tone: "wait" });
  else if (c.passed > 0) out.push({ text: "Checks pass", tone: "good" });
  else out.push({ text: "No checks", tone: "plain" });
  if (s.review === "approved") out.push({ text: "Approved", tone: "good" });
  else if (s.review === "changes_requested") out.push({ text: "Changes requested", tone: "bad" });
  else if (s.review === "review_required" && s.state === "open") out.push({ text: "Review needed", tone: "wait" });
  if (s.threads?.unresolved > 0) out.push({ text: `${s.threads.unresolved} unresolved`, tone: "bad" });
  if (s.mergeable === "conflicting" && s.state === "open") out.push({ text: "Conflicts", tone: "bad" });
  return out;
}
// The status line's text: the number first, so the row and the text for the agent name the same pull request.
export const prLine = (s) => (s ? [`#${s.number}`, ...prParts(s).map((p) => p.text)].join(" · ") : "");
// What the short words mean, as sentences for the details (the failing checks and the comments are listed apart).
export function prNotes(s) {
  if (!s || s.state !== "open") return [];
  const out = [];
  if (s.draft) out.push("A draft: not marked ready for review yet.");
  if (s.mergeable === "conflicting") out.push("It has merge conflicts with its base branch.");
  const by = (s.reviews ?? []).filter((r) => r.state === "changes_requested").map((r) => r.author).filter(Boolean);
  if (s.review === "changes_requested") out.push(`Changes were requested${by.length ? ` by ${by.join(", ")}` : ""}.`);
  else if (s.review === "review_required") out.push("It waits for a review.");
  if (!(s.checks?.failed > 0) && s.checks?.pending > 0) out.push(`${n(s.checks.pending, "check is", "checks are")} still running.`);
  return out;
}
// The row's mark: the worst tone of its parts.
export function prTone(s) {
  const tones = prParts(s).map((p) => p.tone);
  return ["bad", "wait", "good"].find((t) => tones.includes(t)) ?? "plain";
}
// Why there is no status, in a few words (the row's small line).
export function prWhy(error) {
  if (!error) return null;
  if (error.code === "no-gh") return "gh is not installed";
  if (error.code === "pr-status-off") return null;
  if (/gh auth login/.test(String(error.message ?? ""))) return "gh is not signed in: run gh auth login in a terminal";
  return String(error.message ?? "No status").split("\n")[0].slice(0, 80);
}
// A reason that is the same for every pull request (no `gh`, or `gh` not signed in): said once, over the group,
// with the command to copy, not on each row. { text, copy } or null.
export function sharedWhy(error) {
  if (!error) return null;
  if (error.code === "no-gh") return { text: "GitHub's gh is not installed, so pull request status cannot be read.", copy: null };
  if (/gh auth login/.test(String(error.message ?? ""))) return { text: "gh is not signed in. Run this in a terminal, then wait a minute:", copy: "gh auth login" };
  return null;
}
// Whether there is something to do: what "Hand to agent" is for.
export const prNeedsWork = (s) => Boolean(s) && s.state === "open" && ((s.checks?.failed ?? 0) > 0 || (s.threads?.unresolved ?? 0) > 0 || s.review === "changes_requested" || s.mergeable === "conflicting");

// The text "Hand to agent" puts in the reply box: what is wrong, as GitHub says it. The person reads it, changes it
// and sends it; nothing is sent from here.
export function handText(s) {
  const lines = [`Please look at pull request #${s.number} (${s.url}).`];
  const failing = s.checks?.failing ?? [];
  if (s.checks?.failed > 0) {
    lines.push(`Failing checks${s.checks.failed > failing.length ? ` (${s.checks.failed}; the first ${failing.length})` : ""}:`);
    for (const f of failing) lines.push(`- ${f.name}${f.url ? `: ${f.url}` : ""}`);
  }
  if (s.mergeable === "conflicting") lines.push("It has merge conflicts with its base branch.");
  if (s.review === "changes_requested") lines.push(`Changes were requested${(s.reviews ?? []).filter((r) => r.state === "changes_requested").length ? ` by ${s.reviews.filter((r) => r.state === "changes_requested").map((r) => r.author).join(", ")}` : ""}.`);
  const items = s.threads?.items ?? [];
  if (s.threads?.unresolved > 0) {
    lines.push(`Unresolved review comments (${s.threads.unresolved}):`);
    for (const t of items) lines.push(`- ${t.path ?? "(no file)"}${t.line ? `:${t.line}` : ""}${t.author ? ` (${t.author}${t.outdated ? ", outdated" : ""})` : t.outdated ? " (outdated)" : ""}: ${t.text}`);
    if (s.threads.unresolved > items.length) lines.push(`- and ${s.threads.unresolved - items.length} more`);
  }
  if (s.draft && s.state === "open") lines.splice(1, 0, "It is still a draft.");
  const things = (s.checks?.failed ?? 0) + (s.threads?.unresolved ?? 0) + (s.mergeable === "conflicting" ? 1 : 0);
  lines.push(things > 1 ? "Find the cause of each, fix what needs fixing, and tell me what you changed." : "Find the cause, fix it, and tell me what you changed.");
  return lines.join("\n");
}

// Puts `text` in the reply box of the agent at `address` (after what is there). Never sends.
export function fillReply(address, text) { if (address && text) setShared(KEY_FILL, { address, text, at: Date.now() }); }
// The chat's reply box takes a waiting text for its agent, once.
export function takeFill(address) {
  const f = shared(KEY_FILL);
  if (!f || !address || f.address !== address) return null;
  setShared(KEY_FILL, null);
  return f.text;
}
