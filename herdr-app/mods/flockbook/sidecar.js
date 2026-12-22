// Calls the sidecar (docs/protocol.md): one command per exec, JSON Lines back.
import { exec, appHome, window } from "herdr";

export const PROTOCOL = 1;
export const sidecarPath = () => `${appHome()}/flockbook/bin/flockbook-modfeed`;
export const cachePath = () => `${appHome()}/flockbook/cache.json`;

// Splits an answer into its header, end, error and the lines between. Unknown types stay in `lines`.
export function parseAnswer(stdout) {
  const out = { header: null, end: null, error: null, lines: [] };
  for (const raw of String(stdout || "").split("\n")) {
    if (!raw.trim()) continue;
    let o; try { o = JSON.parse(raw); } catch { continue; }
    if (o.type === "header") out.header = o;
    else if (o.type === "end") out.end = o;
    else if (o.type === "error") out.error = o;
    else out.lines.push(o);
  }
  return out;
}

// Runs one command. Always resolves: a broken or missing sidecar comes back as `error`.
// Every call names this app's home (--home), so the helper follows the same flockbook/config.json. It goes
// last, and the helper reads the last --home, so a text that says "--home" is not taken for it.
export async function call(cmd, args = []) {
  const argv = [cmd, ...args, "--home", appHome()];
  let r;
  try { r = await exec(sidecarPath(), argv); }
  catch (e) { return { header: null, end: null, lines: [], error: { code: "no-sidecar", message: `The Flockbook sidecar could not start (${e}).` } }; }
  const a = parseAnswer(r && r.stdout);
  if (!a.header || !a.end) {
    const why = (r && (r.stderr || "").trim()) || `exit ${r ? r.code : "?"}`;
    a.error = a.error || { code: r && r.code === 127 ? "no-sidecar" : "sidecar", message: `The Flockbook sidecar did not answer: ${why}` };
    return a;
  }
  if (a.header.protocol !== PROTOCOL) {
    a.error = { code: "protocol", message: `The sidecar speaks protocol ${a.header.protocol}; this mod needs ${PROTOCOL}. Update both together.` };
  }
  return a;
}

// The commands this sidecar has (its `version` line), asked once. A failed ask is asked again next time.
// Older helpers have fewer: the mod hides what a missing command would do.
let known = null;
// Why the last `version` ask failed (its error code: "no-sidecar" when there is no helper), else null.
let versionError = null;
export const helperProblem = () => versionError;
export function hasCommand(name) {
  if (!known) {
    known = call("version").then((r) => {
      if (r.error) { versionError = r.error.code ?? "sidecar"; known = null; return null; }
      versionError = null;
      return new Set(r.lines.find((l) => l.type === "version")?.commands ?? []);
    });
  }
  return known.then((set) => Boolean(set?.has(name)));
}
// For tests: forget the answer.
export const forgetCommands = () => { known = null; versionError = null; };

// The commands, with the cache file the sidecar keeps.
// `pictures`: rows with pictures say where they are (`pics`); only for a terminal on this machine, when the helper has `picture`.
export const feed = (terminal, cursor, pictures = false) => call("feed", ["--terminal", terminal, "--cache", cachePath(), ...(cursor ? ["--cursor", cursor] : []), ...(pictures ? ["--pictures"] : [])]);
// --cache: the log is found as `feed` found it (the cache's entry), so the same log answers; these reads do not change the cache.
export const older = (terminal, before, path, pictures = false) => call("feed", ["--terminal", terminal, "--before", String(before), "--path", path, "--cache", cachePath(), ...(pictures ? ["--pictures"] : [])]);
// The jump window's rows after a place (docs/protocol.md `newer`), up to `until` (the tail's start).
export const newer = (terminal, after, until, path, pictures = false) => call("feed", ["--terminal", terminal, "--after", String(after),
  ...(until != null ? ["--until", String(until)] : []), "--path", path, "--cache", cachePath(), ...(pictures ? ["--pictures"] : [])]);
// One part of a search in the conversation, newest first (docs/protocol.md `hit`). `before`/`path`: the part
// before that place (the last `end`), null for the first one.
export const search = (terminal, q, before = null, path = null) => call("search", ["--terminal", terminal, "--q", String(q),
  ...(before != null ? ["--before", String(before)] : []), ...(path ? ["--path", path] : []), "--cache", cachePath()]);
// Makes ready what the first part of a search reads, so the first search is quick (an older helper: an error, no harm).
export const searchReady = (terminal) => call("search", ["--terminal", terminal, "--ready", "--cache", cachePath()]);
// One row picture as a file (docs/protocol.md, picture): a thumbnail that fits `box` ({ w, h } px), the viewer's
// size (`box` "view"), or the picture as it is (`box` null). Resolves the `picture` line, or null when the helper did not answer.
export const picturesDir = () => `${appHome()}/flockbook/pictures`;
export async function picture(log, pic, box = null) {
  const a = await call("picture", ["--log", log, "--pic", JSON.stringify(pic), "--dir", picturesDir(), ...(box === "view" ? ["--view"] : box ? ["--box", `${box.w}x${box.h}`] : ["--full"])]);
  return a.error ? null : a.lines.find((l) => l.type === "picture") ?? null;
}
// Opens a row picture at full size in the default app. Resolves { path } or { why }.
export async function openPicture(log, pic, run = exec, platform = window()?.platform) {
  const l = await picture(log, pic, null);
  if (l?.ok !== true || typeof l.path !== "string" || !l.path.startsWith("/")) return { why: l?.why || "The picture could not be opened." };
  let r = null;
  try { r = await run(platform === "macos" ? "open" : "xdg-open", [l.path]); } catch { r = null; }
  if (!r || r.code !== 0) return { why: platform === "macos" ? "No app opened the picture." : "No app opened the picture (xdg-open)." };
  return { path: l.path };
}
export const status = (terminal) => call("status", ["--terminal", terminal, "--cache", cachePath()]);
// `answers` (the `answer` format, the answers so far): the card's `blocked` also checks the own answers.
// `question` (full question kept from an earlier `--all`): lets `card` re-check `blocked` without sending keys.
export const card = (terminal, all = false, answers = null, question = null) => call("card", ["--terminal", terminal, ...(all ? ["--all"] : []),
  ...(answers ? ["--answers", JSON.stringify(answers)] : []),
  ...(question ? ["--question", JSON.stringify(question)] : []),
  "--cache", cachePath()]);
export const approve = (terminal, request, allow) => call("approve", ["--terminal", terminal, "--request", request, allow ? "--allow" : "--deny", "--cache", cachePath()]);
export const answer = (terminal, request, answers) => call("answer", ["--terminal", terminal, "--request", request, "--answers", JSON.stringify(answers), "--cache", cachePath()]);
// Only after the user pressed Install on the card; `sha256` is the one the card showed.
// `--cache`: the sidecar remembers machines beside it (a platform, a missing helper), and install or remove resets that.
export const installHelper = (machine, sha256) => call("helper", ["install", "--machine", machine, "--sha256", sha256, "--cache", cachePath()]);
export const removeHelper = (machine) => call("helper", ["remove", "--machine", machine, "--cache", cachePath()]);
// A newer Flockbook? `dismiss`: hide that version's line (docs/protocol.md, update).
export const updateCheck = (dismiss = null) => call("update-check", dismiss ? ["--dismiss", dismiss] : []);
// The phone page as a user service: status, on, off (docs/protocol.md, phone).
export const phone = (what) => call("phone", [what]);
// A Claude Code terminal's "/" commands (read from files; nothing goes to the agent).
export const commands = (terminal) => call("commands", ["--terminal", terminal, "--cache", cachePath()]);
export const pasteImage = () => call("paste-image", ["--dir", `${appHome()}/flockbook/paste`]);
// `seen`: the agent kind and the log the chat last showed; the sidecar refuses another agent or conversation.
// `--cache`: the sidecar looks the log up again and writes it there, so the next `feed` reads a new conversation at once.
export const send = (terminal, text, files = [], seen = null) => call("send", ["--terminal", terminal, "--text", text,
  ...files.flatMap((f) => ["--file", f]),
  ...(seen?.agent ? ["--expect-kind", seen.agent] : []), ...(seen?.path ? ["--expect-path", seen.path] : []),
  "--cache", cachePath()]);

// Stops the turn the agent works on (one Escape), on the person's press only. `seen`: as for send.
export const interrupt = (terminal, seen = null) => call("interrupt", ["--terminal", terminal,
  ...(seen?.agent ? ["--expect-kind", seen.agent] : []), ...(seen?.path ? ["--expect-path", seen.path] : []), "--cache", cachePath()]);
// The agent's own queue: messages it has not taken yet (docs/protocol.md, queued). Reads only.
export const queue = (terminal) => call("queue", ["--terminal", terminal, "--cache", cachePath()]);

// The sidecar's "changed" reply when another agent took the pane: nothing was sent.
export const AGENT_CHANGED = "Another agent is in this pane now. Nothing was sent.";
export const agentChanged = (done) => done?.result === "changed" && /another agent/i.test(done?.message ?? "");
// A gate stop after some keys of the answer went in: its own message must stay (AGENT_CHANGED says nothing was sent).
export const keysMayBeIn = (done) => agentChanged(done) && /some keys may already be in/i.test(done?.message ?? "");
// The same agent started a new conversation (`/clear`): nothing was sent; the chat reads the new log.
export const NEW_CONVERSATION = "The agent started a new conversation; the chat now shows it. Nothing was sent.";
export const newConversation = (done) => done?.result === "changed" && /new conversation/i.test(done?.message ?? "");
// What each agent's last turn did, by rules, from its log (docs/protocol.md, glance). Every agent on this
// machine in one call; nothing goes to an agent.
export const glance = () => call("glance", ["--cache", cachePath()]);
// Two lines about one agent's last turn, by that agent's small model (docs/protocol.md, summary). The helper
// refuses unless the setting Summaries is on.
// The models a program (claude, codex, pi) can run for a summary, for the settings' list. Nothing of an agent is read.
export const summaryModels = (by) => call("summary-models", ["--by", by]);
// How many times a model ran for a summary since each time in `since` (ms), and how much text went and came
// (docs/protocol.md, summary-usage). It reads the helper's count; nothing is sent.
export const summaryUsage = (since) => call("summary-usage", ["--cache", cachePath(), ...since.flatMap((s) => ["--since", String(s)])]);
export const summary = (terminal) => call("summary", ["--terminal", terminal, "--cache", cachePath()]);
// What the agent pointed to (Rust helper only; ask hasCommand("resources") first). `since`: the last `end` cursor.
// The real file a doc path opens (links followed), or why not: one `openable` line. Ask hasCommand("open-check") first.
export const openCheck = (path) => call("open-check", ["--path", path]);
// `chunk`: a long log read the first time comes in parts of about that many bytes, newest first (an older helper reads it
// whole: its answer has no `more`).
export const resources = (terminal, since = null, chunk = null) => call("resources", ["--terminal", terminal, "--cache", cachePath(), ...(since ? ["--since", since] : []), ...(chunk ? ["--chunk", String(chunk)] : [])]);
// What is left of each agent account's quota, as the provider reports it (docs/protocol.md, quota). It reads
// files on this machine; nothing goes to an agent or over the network. Refused while the setting Usage is off.
export const quota = () => call("quota", []);
// Flockbook's status line wrapper in Claude Code's settings (Rust helper; hasCommand("statusline")): "state", or "on"/"off"
// on the person's click only.
export const statusline = (what) => call("statusline", [what]);
// The conversations Claude Code and Codex kept on this computer, newest first (docs/protocol.md, history).
// `folder`: only those that ran there. `agent`: only "claude" or "codex". `from`/`scan`: a search in parts (the
// `scanned` line says where the next starts). Refused while the setting History is off.
export const history = (folder = null, limit = 200, query = null, { agent = null, from = null, scan = null } = {}) => call("history", [...(folder ? ["--folder", folder] : []),
  "--limit", String(limit), ...(query ? ["--query", query] : []), ...(agent ? ["--agent", agent] : []), ...(scan ? ["--from", String(from ?? 0), "--scan", String(scan)] : [])]);
// What GitHub says about one pull request (docs/protocol.md, pr-status): the helper runs the person's own `gh`, on the
// machine of the agent at `terminal`. Refused while the setting PR status is off.
export const prStatus = (url, terminal = null) => call("pr-status", ["--url", url, ...(terminal ? ["--terminal", terminal, "--cache", cachePath()] : [])]);
// The messages of one listed log: the last ones, or (`query`) the ones around its first message with the words.
export const historyShow = (path, query = null) => call("history-show", ["--path", path, ...(query ? ["--query", query] : [])]);
