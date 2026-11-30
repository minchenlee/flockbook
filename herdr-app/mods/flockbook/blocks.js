// Markdown split into the blocks the chat draws on its own: code fences and tables. One parser for both
// sides: mdblocks.js draws these blocks and estimate.js guesses their heights, so the two always see the
// same code boxes and tables. Pure (no gpui): the node tests import it as it is.

// A fence, as in CommonMark: ``` or ~~~ (3 or more), then an info string. The language is the info's first
// word ("```js title=a.js" is js). A backtick fence's info has no backtick.
const OPEN = /^\s*(`{3,}|~{3,})\s*([^`\s]*)[^`]*$/;
const TILDE_OPEN = /^\s*(~{3,})\s*(\S*).*$/;
// A closing fence: the same character, at least as many, nothing after it but spaces.
const closes = (line, fence) => {
  const m = /^\s*(`{3,}|~{3,})\s*$/.exec(line);
  return !!m && m[1][0] === fence[0] && m[1].length >= fence.length;
};

// A table's separator row: "| --- | :--: |".
export const TABLE_SEP = /^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?\s*$/;
// A table starts at a pipe line with a separator row under it.
export const tableStarts = (lines, i) => /^\s*\|/.test(lines[i]) && i + 1 < lines.length && TABLE_SEP.test(lines[i + 1]);

const alignOf = (cell) => {
  const c = cell.trim();
  return c.startsWith(":") && c.endsWith(":") ? "center" : c.endsWith(":") ? "right" : "left";
};

// "| a | b |" → ["a", "b"]. An escaped pipe and pipes inside `code` stay in the cell. `src` (find marks): gets one
// array per cell, where each of the cell's characters is in `line` (UTF-16).
export function tableCells(line, src = null) {
  const lead = line.length - line.trimStart().length;
  let s = line.trim(), from = lead;
  if (s.startsWith("|")) { s = s.slice(1); from++; }
  if (s.endsWith("|") && !s.endsWith("\\|")) s = s.slice(0, -1);
  const out = []; let cur = "", at = [], code = false;
  const push = () => {
    const t = cur.trim(), a = cur.length - cur.trimStart().length;
    out.push(t); if (src) src.push(at.slice(a, a + t.length));
    cur = ""; at = [];
  };
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (c === "\\" && s[i + 1] === "|") { cur += "|"; at.push(from + i + 1); i++; continue; }
    if (c === "`") code = !code;
    if (c === "|" && !code) { push(); continue; }
    cur += c; at.push(from + i);
  }
  push();
  return out;
}

// [{k:"md", text, start}, {k:"code", lang, text, lines, start}, {k:"table", head, align, rows, at}] in order. A
// markdown block's `start` is where its text begins in `text` (UTF-16), for the helper's link offsets; a code
// block's, where its first line begins (null for an empty box). A table's `at`: where its lines begin, the head's
// first, then each row's (the separator's is left out). A code block's
// `lines` are its source lines (none for an empty box; `text` cannot tell that from one empty line). An
// unclosed fence runs to the end. A markdown block of blank lines only is left out.
export function splitBlocks(text) {
  const lines = String(text ?? "").split("\n");
  const out = []; let md = [], mdStart = 0, pos = 0;
  const flush = () => { if (md.length && md.join("\n").trim()) out.push({ k: "md", text: md.join("\n"), start: mdStart }); md = []; };
  // Where each line starts in the text.
  const starts = []; for (const l of lines) { starts.push(pos); pos += l.length + 1; }
  for (let i = 0; i < lines.length; i++) {
    const f = OPEN.exec(lines[i]) ?? TILDE_OPEN.exec(lines[i]);
    if (f) {
      flush();
      const body = []; i++;
      const start = i < lines.length ? starts[i] : null;
      while (i < lines.length && !closes(lines[i], f[1])) body.push(lines[i++]);
      out.push({ k: "code", lang: f[2] || "", text: body.join("\n"), lines: body, start: body.length ? start : null });
      continue;
    }
    if (tableStarts(lines, i)) {
      flush();
      const head = tableCells(lines[i]), at = [starts[i]];
      const align = tableCells(lines[i + 1]).map(alignOf);
      const rows = []; i += 2;
      while (i < lines.length && /^\s*\|/.test(lines[i])) { at.push(starts[i]); rows.push(tableCells(lines[i++])); }
      i--;
      out.push({ k: "table", head, align, rows, at });
      continue;
    }
    if (!md.length) mdStart = starts[i];
    md.push(lines[i]);
  }
  flush();
  return out;
}
