// Row heights for the virtual list, guessed from the text (the list needs them before layout).
// Body text as TextView draws it (measured in the app): 16 px (1rem), 26 px per line (gpui's line
// height, about 1.618 × the size). Over-guessing leaves a gap; under-guessing cuts the row, so the
// guesses lean high: prose wraps by unit (a Latin word or an inline code span does not break, closing
// full-width punctuation stays with the character before it, opening punctuation with the one after),
// letters are counted per character a little wide, and END_PAD px go on the end.
// No percentage on top: on a long pasted message 8% of the height was many lines of empty space.
import { splitBlocks, tableCells } from "./blocks.js";
import { ROW_PAD_Y, BUBBLE_PAD_X, BUBBLE_PAD_Y, bubbleTextWidth, BUBBLE_GAP, IMAGES_LINE_H, CHIP_ROW, CHIP_H, CHIP_PAD_Y, CHIP_GAP, OPEN_INDENT, CALL_H, CALLS_PAD,
  SEP_H, FOOTER_H, STATUS_H, CARD_ROW_H, OTHER_H } from "./metrics.js";
import { showsPictures, stripLayout } from "./pictures.js";

export const READ_W = 760;  // the reading column's width at most
export const GUTTER = 24;   // each side of the column

const isWide = (c) => c >= 0x1100 && (c <= 0x115f || (c >= 0x2e80 && c <= 0xa4cf) || (c >= 0xac00 && c <= 0xd7a3) ||
  (c >= 0xf900 && c <= 0xfaff) || (c >= 0xfe30 && c <= 0xfe4f) || (c >= 0xff00 && c <= 0xff60) || (c >= 0xffe0 && c <= 0xffe6));

// Body text size and line height, in px.
export const FS = 16, LH = 26;
// Headings 1 to 6 at the default text size: the text's size for the wrapping, counted a little wide, and a line's
// height on screen; the whole gap above one that follows other text (none after a code box or a table), and above one
// right under another heading. RULE_H: a horizontal rule with its gaps. Measured on Herdr 0.1.21 at Small, Default
// and Large: all follow the text size, not the zoom.
const HEAD_FS = [30, 25, 20, 18, 17, 16], HEAD_LH = [36, 29, 24.5, 22, 20, 19], HEAD_TOP = [32, 34.5, 26, 23, 21.5, 20], HEAD_NEXT = 16;
const RULE_H = 53;
// Kept under the prose, for what the count misses (a bold word, an emoji). Small: the guess is meant to
// be within a line of the drawn height.
const END_PAD = 6;
// Latin letters in prose: Helvetica's widths (1/1000 em, ASCII 33-126), 6% wider. The Mac's system font draws
// a hyphenated lowercase word 6% wider than Helvetica and digits 0.6 em (measured, Herdr app 0.1.13); a flat 0.5 em was
// narrower than drawn on digits and capitals, and a line that just fit in the guess wrapped on screen.
const HELV = [278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278,
  556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015,
  667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611,
  278, 278, 278, 469, 556, 333,
  556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500,
  334, 260, 334, 584];
const LATIN_SCALE = 1.06;  // more puts the long VM-measured message (Linux font) a line over
// Other narrow characters (an en dash, an accented letter): 0.6 em.
const latinWidth = (u, fs) => {
  let w = 0;
  for (const ch of u) { const c = ch.codePointAt(0); w += c >= 33 && c <= 126 ? HELV[c - 33] : 600; }
  return w * LATIN_SCALE * fs / 1000;
};
// Prose keeps its size on screen whatever Herdr's zoom (TextView's own size, 1rem, does not follow it; measured on
// Herdr 0.1.21), so in layout px it shrinks as the zoom grows. mdblocks.js states the same size. Code boxes, tables,
// gaps and the column do follow the zoom.
export const proseSize = (k = 1, zoom = 1) => FS * k / zoom;
// A Markdown link draws its text only: "[text](address)" → "text". Not in inline code, drawn as written.
// Counted with its address, one long link left a thousand px empty under a reply.
const LINK = /(`[^`]*`)|!?\[((?:[^[\]`]|`[^`]*`)*)\]\((?:<[^<>\n]*>|(?:[^()\s<>]|\([^()\s]*\))+)(?:\s+"[^"\n]*")?\)/g;
export const linkText = (text) => { const s = String(text); return s.includes("](") ? s.replace(LINK, (all, code, seen) => (code ? all : seen)) : s; };
// Inline code: Menlo at 14 px, 0.6 em a character, 4 px padding each side.
const CODE_CH = 14 * 0.6, CODE_PAD = 8;
// Full-width punctuation that may not start a line: it goes down with the character before it.
const NO_START = new Set("，。、；：？！）」』】〉》〕｝％…—～·");
// Full-width punctuation that may not end a line: it goes down with the character after it.
const NO_END = new Set("（「『【〈《〔｛");

// Lines of prose drawn `width` px wide at `fs` px. gpui fills a line to its full width and lets
// punctuation start a line (measured in the VM: 35 full-width characters fit 564 px, 36 wrap), so no
// slack is kept: a character of slack per line counted a line too many on 5 of 54 measured paragraphs
// and none too few without it. Latin letters, counted wide, keep their own margin.
// `k`: the chat's text size over the default 16 px (settings: text_size); inline code scales with it.
export function proseLines(text, width, fs = FS, k = 1) {
  width = Math.max(fs, width);
  // A word: letters, digits, brackets and the marks gpui keeps inside one. A slash starts a new word:
  // gpui breaks "HC_SESSION/HC_SOCKET" before the slash (measured in the VM).
  const units = String(text).match(/`[^`]+`|\/?[A-Za-z0-9_\-+.:@#%&=?!'"$<>~^*()[\]{}]+|\s+|./gsu) ?? [];
  const wide = (u) => isWide(u.codePointAt(0));
  const size = (u) => u[0] === "`" && u.length > 1 ? (u.length - 2) * CODE_CH * k + CODE_PAD
    : /^\s+$/.test(u) ? fs * 0.3 * u.length
      : wide(u) ? fs : latinWidth(u, fs);
  let n = 1, w = 0;
  for (let i = 0; i < units.length; i++) {
    let u = units[i], uw = size(u);
    // Keep opening punctuation with the unit after it, and a run of no-start punctuation with the unit before it.
    while (NO_END.has(u) && i + 1 < units.length && !/^\s+$/.test(units[i + 1])) { u = units[++i]; uw += size(u); }
    while (i + 1 < units.length && NO_START.has(units[i + 1])) { uw += fs; i++; }
    if (w > 0 && w + uw > width) {
      if (/^\s+$/.test(u)) { n++; w = 0; continue; }  // a space at the break is not drawn
      n++; w = 0;
    }
    // Wider than the line (a long word or span): it breaks where it must.
    while (uw > width) { n++; uw -= width; }
    w += uw;
  }
  return n;
}

// Lines of a table cell (13.5 px) as gpui fills it, measured on a 2× screenshot of a 760 px column (11-10):
// character by character to the cell's width; a line may break at a space, after a hyphen, or next to a
// full-width character, and a word with none of these breaks where it must. A full-width ） that does
// not fit goes to a line of its own. Inline code: Menlo 11.8 px (7.05 px a character) and about 4.5 px
// padding each side; counted a little wide.
const CELL_CODE_CH = 7.1, CELL_CODE_PAD = 5;
export function cellLines(text, width, fs = 13.5, k = 1) {
  const gs = [];
  let code = false;
  for (const ch of linkText(text).replace(/\*\*/g, "")) {
    if (ch === "`") { code = !code; gs.push({ ch: "", w: CELL_CODE_PAD }); continue; }
    const wide = isWide(ch.codePointAt(0));
    gs.push({ ch, wide, w: code ? CELL_CODE_CH * k : wide ? fs : ch === " " ? fs * 0.3 : latinWidth(ch, fs) });
  }
  let n = 1, x = 0, candX = -1;  // candX: where the line may break, in px from its start
  for (let i = 0; i < gs.length; i++) {
    const g = gs[i], prev = gs[i - 1];
    if (x > 0 && (prev.ch === " " || prev.ch === "-" || prev.wide || g.wide)) candX = x;
    if (x > 0 && x + g.w > width) {
      n++;
      x = candX > 0 ? x - candX : 0;
      candX = -1;
    }
    x += g.w;
  }
  return n;
}

export function wrapLines(text, width, fs = 14) {
  let w = 0, n = 1;
  for (let i = 0; i < text.length; i++) {
    const cw = isWide(text.charCodeAt(i)) ? fs : fs * 0.58;
    if (w + cw > width) { n++; w = cw; } else w += cw;
  }
  return n;
}

// `spans`, when given, gets each code box as drawn: { top, bottom, lines } in px from the text's top
// (the box itself, without its 6 px margin) and its source lines, for finding the box under a point.
// A line as gpui draws it: 1.618 × the text size, rounded to the screen's pixels, so at a zoom the rounding
// is in zoomed px: whole px on a 1× screen, half px on a 2× one (measured on 2×: 26, 21 and 22 px for prose
// (16), code (13) and table text (13.5) at zoom 1; code 19 px at zoom 0.9, not 18.9; Small code 16.5 px at
// zoom 0.9). The scale is not known here, so the larger of the two roundings is counted: never under what
// either screen draws, at most half a px a line over. Counted as 18.9, a 113-line code box came out 12 px
// short at zoom 0.9.
export function lineHeight(size, zoom = 1) {
  const v = size * zoom * 1.618;
  return Math.max(Math.round(v), Math.round(v * 2) / 2) / zoom;
}

// `k`: the chat's text size over the default 16 px (settings: text_size); `zoom`: Herdr's zoom. Text and its
// line heights scale by k; padding and margins stay. Headings and list indents are counted at no less than
// their default size, so a guess never comes out shorter than drawn.
export function markdownHeight(text, width, spans = null, k = 1, zoom = 1) {
  const CODE_LH = lineHeight(13 * k, zoom);    // TextView at 13 px (Menlo): its own line height
  const CELL_LH = lineHeight(13.5 * k, zoom);  // table text at 13.5 px (measured 11-10)
  const pk = k / zoom, fs = proseSize(k, zoom), lh = lineHeight(fs, zoom), up = Math.max(1, k) / zoom;
  let h = 0, p = 0, prevBlank = true;  // h: drawn exactly; p: prose, wraps
  // A blank line is a 10 px paragraph gap, but not next to a code box or table: their margin is the gap.
  let gap = 0;
  const box = () => { h -= gap; gap = 0; };
  // The open paragraph, list item or quote. Markdown joins a line that starts no new block to it (a soft
  // break draws as a space), so its lines are counted once, joined: counted one by one, a long pasted
  // message with short source lines came out many lines too tall.
  let para = null, lastLevel = null;  // lastLevel: the last list item's nesting, while in a list
  // "**" (bold) is markup, not drawn.
  const close = () => { if (para) p += proseLines(linkText(para.text).replace(/\*\*/g, ""), para.width, para.fs, pk) * para.lh + para.extra; para = null; };
  // The blocks mdblocks.js draws (blocks.js): code boxes and tables on their own, the rest markdown.
  for (const b of splitBlocks(text)) {
    if (b.k === "code") {
      // A code box as mdblocks.js draws it: 6 px margin, 10 px padding and a 1 px border, each side.
      close(); lastLevel = null; box();
      if (spans) spans.push({ top: h + p + 6, bottom: 0, lines: [] });
      h += 34;
      for (const raw of b.lines) {
        if (spans) spans.at(-1).lines.push(raw.replace(/\r$/, ""));
        h += CODE_LH * Math.max(1, wrapLines(raw.replace(/\t/g, "    "), width - 30, 13 * k));
      }
      if (spans) spans.at(-1).bottom = h + p - 6;
      prevBlank = true;
      continue;
    }
    if (b.k === "table") {
      // A table as mdblocks.js draws it: 6 px above and below, a 1 px frame; each row 8 px padding top
      // and bottom plus a 1 px line (none on the header), as tall as its tallest cell at the colWidths widths.
      close(); lastLevel = null;
      const rows = [b.head, ...b.rows];
      const n = Math.max(...rows.map((r) => r.length));
      const ws = colWidths(width, rows, n, k);
      // The paragraph gap above a table stays (unlike a code box's): as counted before the shared parser.
      gap = 0; h += 14;
      for (const r of rows) h += 17 + CELL_LH * Math.max(1, ...ws.map((w, c) => cellLines(r[c] ?? "", w - 24, 13.5 * k, k)));
      prevBlank = true;
      continue;
    }
    let last = null;   // what this block drew last: "head", "text", or nothing yet
    let hard = false;  // the line before ended in a hard break: two or more spaces, or a backslash
    for (const raw of b.text.split("\n")) {
      const line = raw.replace(/\t/g, "    ");
      const brk = hard, tight = !prevBlank;  // tight: no blank line above
      hard = / {2,}$|\\$/.test(raw);
      if (!line.trim()) { close(); if (!prevBlank) { h += 10; gap = 10; } prevBlank = true; continue; }
      prevBlank = false; gap = 0;
      let m;
      const after = last;
      last = "text";
      if ((m = /^(#{1,6})\s+/.exec(line))) {
        close(); lastLevel = null; last = "head";
        const n = m[1].length - 1;
        // The blank line above counted 10 px of the gap.
        if (after) p += Math.max(0, (after === "head" ? HEAD_NEXT : HEAD_TOP[n]) * pk - (tight ? 0 : 10));
        p += proseLines(linkText(line.slice(m[0].length)).replace(/\*\*/g, ""), width, HEAD_FS[n] * pk, pk) * Math.ceil(HEAD_LH[n] * k) / zoom;
        continue;
      }
      if (tight && after === "head") p += 10;
      if ((m = /^(\s*)([-*+]|\d+\.)\s/.exec(line))) {
        // Text is 22 px in per level (measured). A list right under a paragraph (no blank line) still gets
        // the paragraph gap above it.
        // Items are 4 px apart; the first item of a list, nested ones too, has no gap above it (measured).
        const level = m[1].length ? Math.ceil(m[1].length / 4) : 0;
        if (para && !para.item) p += 10;
        else if (lastLevel !== null && level <= lastLevel) p += 4;
        lastLevel = level;
        close(); para = { text: line.slice(m[0].length), width: width - 22 * up * (1 + level), fs, lh, extra: 0, item: true };
        continue;
      }
      if (/^>\s?/.test(line)) {
        close(); lastLevel = null; para = { text: line.replace(/^>\s?/, ""), width: width - 24 * up, fs, lh, extra: 0 };
        continue;
      }
      // A rule: its gaps are in RULE_H, less the two blank lines' 10 px. A setext marker counts as one (rare in chat).
      if (/^\s*([-*_=])(\s*\1){2,}\s*$/.test(line)) { close(); lastLevel = null; p += RULE_H * pk - (tight ? 0 : Math.min(20, RULE_H * pk)); continue; }
      // A hard break starts a new line in the same paragraph (no gap); a soft break joins with a space.
      if (para && brk) { const q = para; close(); para = { ...q, text: line.trim(), extra: 0 }; continue; }
      if (para) { para.text += " " + line.trim(); continue; }
      lastLevel = null; para = { text: line, width, fs, lh, extra: 0 };
    }
  }
  close();
  return Math.ceil(h + p + (p > 0 ? END_PAD : 0));
}

export { tableCells };

// One line of text, in px at font size fs (markdown marks left out; leans wide like wrapLines).
export function textWidth(text, fs = 13.5) {
  let w = 0;
  for (const ch of linkText(text).replace(/\*\*|__|`/g, "")) w += isWide(ch.charCodeAt(0)) ? fs : fs * 0.58;
  return Math.ceil(w);
}

// Column widths for a table `width` px wide (1 px frame each side), from the cells' content, like an
// HTML table: each column wants its longest cell on one line (+24 px padding). If all fit, the space
// left is shared out in proportion. If not, the columns that fit their share keep their width and the
// rest split what is left in proportion to what they want, never under MIN_COL.
const MIN_COL = 64;
export function colWidths(width, rows, n, k = 1) {
  const inner = Math.max(n * MIN_COL, width - 2);
  const want = Array.from({ length: n }, (_v, c) => Math.max(MIN_COL, ...rows.map((r) => textWidth(r[c] ?? "", 13.5 * k) + 24 + 4)));
  const total = want.reduce((a, b) => a + b, 0);
  let ws;
  if (total <= inner) ws = want.map((w) => w + (inner - total) * w / total);
  else {
    const fixed = new Set();
    for (;;) {
      const room = inner - [...fixed].reduce((a, c) => a + want[c], 0);
      const open = want.map((w, c) => c).filter((c) => !fixed.has(c));
      const wantOpen = open.reduce((a, c) => a + want[c], 0);
      const fits = open.filter((c) => want[c] <= room / open.length);
      if (!fits.length) {
        ws = want.map((w, c) => fixed.has(c) ? w : Math.max(MIN_COL, room * w / wantOpen));
        break;
      }
      fits.forEach((c) => fixed.add(c));
    }
  }
  const out = ws.map(Math.floor);
  out[n - 1] += Math.max(0, inner - out.reduce((a, b) => a + b, 0));
  return out;
}

export const columnWidth = (paneWidth) => Math.max(240, Math.min(READ_W, (paneWidth || 800) - GUTTER * 2));

const callCount = (row) => (row.chips || []).reduce((n, c) => n + (c.calls || []).length, 0);

// Where a row's pictures are (pictures.js stripLayout), against the row's content box `width` wide (the reading
// column, the row's padding included): { x, y, layout }, or null for a row that shows none. A user row's strip
// sits at the bubble's right, under its text; a tools row's under the chips (and under the calls when open).
export function pictureBox(row, width, open = false, k = 1, zoom = 1) {
  if (!showsPictures(row) || row.from != null) return null;
  if (row.k === "user") {
    const tw = bubbleTextWidth(width), layout = stripLayout(row.pics, tw);
    const y = ROW_PAD_Y + BUBBLE_PAD_Y + markdownHeight(row.text || "", tw, null, k, zoom) + BUBBLE_GAP;
    return { x: width - BUBBLE_PAD_X - layout.w, y, layout };
  }
  if (row.k === "tools") {
    const layout = stripLayout(row.pics, width, !open);
    return { x: 0, y: CHIP_PAD_Y + CHIP_H + CHIP_GAP + (open ? callCount(row) * CALL_H + CHIP_GAP : 0), layout };
  }
  return null;
}

// The height of a row. `open`: its tool chip shows the calls, or its note from another agent the whole text.
// The sizes are the drawing's (metrics.js).
export function rowHeight(row, width, open = false, k = 1, zoom = 1) {
  switch (row.k) {
    case "shell": {
      // Two 1 px borders, 10 px vertical padding, a 20 px label and its gap.
      const lines = (row.text || "").split(/\r?\n/).reduce((n, line) =>
        n + Math.max(1, wrapLines(line.replace(/\t/g, "    "), width - 30, 13 * k)), 0);
      return 2 * ROW_PAD_Y + 22 + 20 + 4 + lines * lineHeight(13 * k, zoom);
    }
    case "user":
      if (row.from != null) return CHIP_ROW + (open ? markdownHeight(row.text || "", width - OPEN_INDENT, null, k, zoom) + CHIP_GAP : 0);
      // Pictures (a terminal on this machine, `feed --pictures`): their strip; else "N images", one line.
      return markdownHeight(row.text || "", bubbleTextWidth(width), null, k, zoom)
        + (showsPictures(row) ? BUBBLE_GAP + stripLayout(row.pics, bubbleTextWidth(width)).h : row.images ? BUBBLE_GAP + IMAGES_LINE_H : 0)
        + 2 * BUBBLE_PAD_Y + 2 * ROW_PAD_Y;
    case "assistant": return markdownHeight(row.text || "", width, null, k, zoom) + 2 * ROW_PAD_Y;
    case "tools": {
      // The pictures: CHIP_GAP under the chips (folded) or under the calls (open), then the strip.
      const pics = showsPictures(row) ? CHIP_GAP + stripLayout(row.pics, width, !open).h : 0;
      return CHIP_ROW + (open ? callCount(row) * CALL_H + CALLS_PAD : 0) + pics;
    }
    case "sep": return SEP_H;
    case "footer": return FOOTER_H;
    case "status": return STATUS_H;
    case "perm": case "question": return CARD_ROW_H;
    default: return OTHER_H;
  }
}

// Where the line with offset `at` (UTF-16, in the row's text) starts, from the top of the row, as rowHeight counts
// it: the text before that line, measured. A line in a table counts the table's rows above it.
export function textY(row, width, at, k = 1, zoom = 1) {
  const text = row.text || "";
  const from = at > 0 ? text.lastIndexOf("\n", at - 1) + 1 : 0;
  const pre = text.slice(0, from);
  // A long paragraph or list item is one source line that wraps to many: measure up to the match itself, less
  // one line (the match's own). A table row does not wrap that way: its start is the place.
  const inLine = at > from && !text.slice(from, at).trimStart().startsWith("|");
  const lh = lineHeight(proseSize(k, zoom), zoom);
  const above = (w) => {
    const y = pre ? markdownHeight(pre, w, null, k, zoom) : 0;
    return inLine ? Math.max(y, markdownHeight(text.slice(0, at), w, null, k, zoom) - lh) : y;
  };
  switch (row.k) {
    case "user":
      if (row.from != null) return CHIP_ROW + CHIP_GAP + above(width - OPEN_INDENT);
      return ROW_PAD_Y + BUBBLE_PAD_Y + above(bubbleTextWidth(width));
    case "assistant": return ROW_PAD_Y + above(width);
    default: return 0;
  }
}

export function sizes(rows, width, open = new Set(), k = 1, zoom = 1) {
  return rows.map((r) => rowHeight(r, width, open.has(r.id), k, zoom));
}
