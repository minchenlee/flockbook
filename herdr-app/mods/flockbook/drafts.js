// Text typed in the reply box and not sent, kept in a file so it is there again after Herdr or the layout restarts.
// A draft belongs to a conversation (the log the chat showed), not to a terminal: after a restart the same terminal
// address can run another agent, and that one must not get the text.
import { appHome, readTextFile, writeTextFile } from "herdr";

export const draftsPath = () => `${appHome()}/flockbook/drafts.json`;
export const SAVE_MS = 1000;           // at most one write in this long
const KEEP_MS = 14 * 24 * 3600000;     // an older draft is dropped
const MAX = 50;

const isDraft = (d) => d && typeof d.path === "string" && typeof d.text === "string";

export class Drafts {
  constructor() {
    this.byPath = new Map();   // log path → { path, text, files, at }
    this.loaded = false; this.busy = false; this.at = 0;
    this.disk;                 // the file's text as last read or written
    this.saved = "[]";
  }

  async load(now = Date.now()) {
    if (this.loaded) return;
    let list = [];
    try { this.disk = await readTextFile(draftsPath()); list = JSON.parse(this.disk ?? "[]"); } catch { list = []; }
    for (const d of Array.isArray(list) ? list : []) {
      if (!isDraft(d) || !(now - d.at < KEEP_MS) || this.byPath.has(d.path)) continue;
      this.byPath.set(d.path, { path: d.path, text: d.text, files: Array.isArray(d.files) ? d.files.filter((f) => typeof f === "string") : [], at: d.at });
    }
    this.loaded = true;
    this.saved = this.json();
  }

  get(path) { return path ? this.byPath.get(path) ?? null : null; }

  // The conversation's draft now; blank text with no file: none.
  set(path, text, files, now = Date.now()) {
    if (!path) return;
    if (!text.trim() && !files.length) { this.byPath.delete(path); return; }
    const had = this.byPath.get(path);
    if (had && had.text === text && had.files.join("\n") === files.join("\n")) return;
    this.byPath.set(path, { path, text, files: [...files], at: now });
  }

  json() { return JSON.stringify([...this.byPath.values()].sort((a, b) => b.at - a.at).slice(0, MAX)); }

  // Writes the file when something changed. A failed write is tried again at the next change or call.
  async save(now = Date.now()) {
    if (!this.loaded || this.busy || now - this.at < SAVE_MS) return;
    const text = this.json();
    if (text === this.saved) return;
    this.busy = true; this.at = now;
    try {
      try { await writeTextFile(draftsPath(), text, this.disk ?? null); }
      catch { this.disk = await readTextFile(draftsPath()); await writeTextFile(draftsPath(), text, this.disk ?? null); }
      this.disk = text; this.saved = text;
    } catch { /* the drafts stay in memory */ } finally { this.busy = false; }
  }
}
