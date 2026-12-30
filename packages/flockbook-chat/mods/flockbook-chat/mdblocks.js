// Markdown with our own code boxes and tables: herdr's TextView draws them square and takes no CSS,
// so the text is split into blocks (blocks.js, the same split estimate.js counts); code fences and tables
// are drawn here (rounded), the rest stays TextView markdown.
import { div } from "gpui-kit";
import { v_flex, h_flex, TextView } from "gpui-base";
import { colWidths, markdownHeight, proseSize } from "./estimate.js";
import { splitBlocks, tableCells } from "./blocks.js";

export { splitBlocks, tableCells };

// Links (Resources P0). The helper finds the targets in an assistant text and sends their places as the row's
// `links` ([{start, end, res, block}], UTF-16 offsets into `text`; docs/protocol.md). The chat draws them as Markdown
// links, and TextView opens them on a click (list rows cannot have handlers, so not cx.open_url). Only http(s):
// a file (`doc`) has no way to open from a mod yet and stays text. Pure: tests open nothing.
const WEB = new Set(["artifact", "pr", "issue", "ci", "link", "local"]);

// What a click opens: the target as written, with a scheme when the helper found it without one
// ("localhost:3000", "github.com/o/r/pull/3"). Null when it does not open.
export function linkHref(link, target) {
  if (!WEB.has(link?.res)) return null;
  const s = String(target ?? "");
  if (/^https?:\/\/[^\s/?#]/i.test(s)) return s;
  if (/^[a-z][a-z0-9+.-]*:\/\//i.test(s) || /^[a-z]+:[^0-9]/i.test(s)) return null;
  return (link.res === "local" ? "http://" : "https://") + s;
}

// The text with each link's range written as [visible](href). The visible text stays the same (markup in it
// escaped). Only a link whose `block` is `offset` is written: the helper set it where both the whole reply and this
// block read the range as plain text (not code, a link, a picture or HTML; mdsplit.rs). A link without `block` (an
// older helper, a cached row) stays text. Bad, overlapping or unknown ranges are skipped. `offset`: where `text`
// starts in the row's text (a block of it, from splitBlocks). `src` (find marks): gets, for each character of the
// answer, its offset in the row's text, or -1 for markup added here.
export function linkedMarkdown(text, links, offset = 0, src = null) {
  const s = String(text ?? "");
  const plain = (a, b) => { if (src) for (let i = a; i < b; i++) src.push(offset + i); };
  const added = (n) => { if (src) for (let i = 0; i < n; i++) src.push(-1); };
  if (!Array.isArray(links) || !links.length) { plain(0, s.length); return s; }
  const ls = links.filter((l) => Number.isInteger(l?.block) && l.block === offset)
    .map((l) => ({ ...l, start: l.start - offset, end: l.end - offset }))
    .filter((l) => Number.isInteger(l.start) && Number.isInteger(l.end) && l.start >= 0 && l.end <= s.length && l.start < l.end)
    .sort((a, b) => a.start - b.start);
  let out = "", at = 0;
  for (const l of ls) {
    if (l.start < at) continue;
    const seen = s.slice(l.start, l.end), href = linkHref(l, seen);
    if (!href) continue;
    // Backslash before & and \ so an entity ("&amp;") or an escape is not read in the address.
    const raw = href.replace(/[\\&]/g, (c) => "\\" + c);
    const dest = /[()\s<>]/.test(href) ? `<${raw}>` : raw;
    plain(at, l.start); added(1);
    if (src) for (let i = 0; i < seen.length; i++) { if (/[\\[\]*_~`<>]/.test(seen[i])) src.push(-1); src.push(offset + l.start + i); }
    added(2 + dest.length + 1);
    out += s.slice(at, l.start) + "[" + seen.replace(/[\\[\]*_~`<>]/g, (c) => "\\" + c) + "](" + dest + ")";
    at = l.end;
  }
  plain(at, s.length);
  return out + s.slice(at);
}

// The block as written, for Copy: CRs dropped, normal spaces and tabs.
export function codeCopyText(b) {
  return b.text.split("\n").map((l) => l.replace(/\r$/, "")).join("\n");
}

// The block as one markdown paragraph, so a drag selects across its lines: every ASCII punctuation
// escaped (drawn as text, not markup), leading spaces as no-break spaces (markdown drops them), tabs
// as 4, an empty line as one no-break space (else the paragraph ends), lines joined by hard breaks.
// `src` (find marks): gets each character's offset in the row's text (`base`: where the box's first line starts
// there), or -1 for one added here.
const NBSP = "\u00a0";
const PUNCT = /[!-/:-@[-`{-~]/;
export function codeMarkdown(text, src = null, base = 0) {
  const out = [];
  let pos = 0;
  String(text ?? "").split("\n").forEach((raw, n) => {
    if (n) { out.push("\\\n"); src?.push(-1, base + pos - 1); }
    const l = raw.replace(/\r$/, "");
    let lead = true;
    for (let i = 0; i < l.length; i++) {
      const c = l[i], at = base + pos + i;
      if (c === " " || c === "\t") {
        const sp = lead ? NBSP : " ";
        for (let j = c === "\t" ? 4 : 1; j > 0; j--) { out.push(sp); src?.push(at); }
        continue;
      }
      lead = false;
      if (PUNCT.test(c)) { out.push("\\"); src?.push(-1); }
      out.push(c); src?.push(at);
    }
    if (!l.length) { out.push(NBSP); src?.push(-1); }
    pos += raw.length + 1;
  });
  return out.join("");
}

// Find marks (find.js): a match's colour, and the one shown's. Fixed, like a browser's find, so they read the same
// in every theme.
export const MARK = "#facc1566", MARK_CURRENT = "#f97316b3";

// Where each mark ([{start, end, current}], offsets in the row's text) is in a view's markdown: [a, b) over the
// characters whose `src` is in the mark. A mark that no character of the view shows is left out.
export function markRanges(src, marks) {
  const out = [];
  for (const m of marks ?? []) {
    let a = -1, b = -1;
    for (let j = 0; j < src.length; j++) if (src[j] >= m.start && src[j] < m.end) { if (a < 0) a = j; b = j + 1; }
    if (a >= 0) out.push({ start: a, end: b, current: Boolean(m.current) });
  }
  return out;
}

// Paints the marks on a TextView (a Herdr without highlight_range draws none). The one shown last, over the others.
function marked(view, src, marks) {
  if (!marks?.length || !src || typeof view?.highlight_range !== "function") return view;
  const rs = markRanges(src, marks).sort((x, y) => Number(x.current) - Number(y.current));
  for (const r of rs) view = view.highlight_range(r.start, r.end, r.current ? MARK_CURRENT : MARK);
  return view;
}

// The code box under `y` (px from the text's top, at `width`), as written for Copy; null when `y` is not
// on one. Box places are the estimate's, the same guess the row heights use.
export function codeBlockAt(text, width, y, k = 1, zoom = 1) {
  const spans = [];
  markdownHeight(String(text ?? ""), width, spans, k, zoom);
  const s = spans.find((b) => y >= b.top && y <= b.bottom);
  return s ? s.lines.join("\n") : null;
}

function codeBox(key, b, t, k, marks) {
  const src = marks && b.start != null ? [] : null;
  const md = codeMarkdown(b.text, src, b.start ?? 0);
  return v_flex().w_full().my(6).px(14).py(10).rounded(12).bg(t.raised).border(1).border_color(t.border)
    .font_family("Menlo").text_size(13 * k).text_color(t.foreground)
    .child(marked(TextView.markdown(key, md).selectable(true), src, marks));
}

// Cells get a fixed width: a TextView in a flexible cell keeps its full one-line width and spills
// out of the table. Widths follow the content (colWidths); estimate.js guesses the row heights from
// the same widths.
function table(id, b, t, width, k, whole = "", marks = null) {
  const n = Math.max(b.head.length, ...b.rows.map((r) => r.length));
  const ws = colWidths(width, [b.head, ...b.rows], n, k);
  // With marks: each cell's characters in the row's text, from its line again.
  const srcs = marks && b.at ? b.at.map((s) => {
    const e = whole.indexOf("\n", s), out = [];
    tableCells(whole.slice(s, e < 0 ? whole.length : e), out);
    return out.map((cs) => cs.map((x) => s + x));
  }) : null;
  const cellSrc = (r, c) => srcs?.[r === "h" ? 0 : r + 1]?.[c] ?? null;
  const cell = (key, text, c, head, r) => div().w(ws[c]).flex_none().overflow_hidden().px(12).py(8)
    .when(b.align[c] === "right", (el) => el.text_right()).when(b.align[c] === "center", (el) => el.text_center())
    .when(head, (el) => el.font_semibold())
    .child(marked(TextView.markdown(key, text ?? "").selectable(true), cellSrc(r, c), marks));
  const row = (cells, r, head) => h_flex().w_full().items_start()
    .when(head, (el) => el.bg(t.raised).rounded_t(11))
    .when(!head, (el) => el.border_t(1).border_color(t.border))
    .children(Array.from({ length: n }, (_v, c) => cell(`${id}-c${r}-${c}`, cells[c], c, head, r)));
  return v_flex().w_full().my(6).rounded(12).border(1).border_color(t.border).text_size(13.5 * k).overflow_hidden()
    .child(row(b.head, "h", true))
    .children(b.rows.map((r, i) => row(r, i, false)));
}

// The whole text: one element. `id` keeps the TextView ids unique per row; `width` is the text's
// width in px (tables need it). A text block's id is always md-<id>-<i>, one block or many: a message that
// grows a code box while the agent writes keeps its first view (and the selection in it).
// `k`: the chat's text size over the default 16 px (settings: text_size); `zoom`: Herdr's zoom, which prose does
// not follow (estimate.js proseSize). With both at 1 nothing sets a size.
// `links`: the row's links (assistant rows), drawn in prose blocks only. Heights and Copy use the text as it is.
// `marks`: the find bar's matches in this text (find.js marksFor), or null.
export function markdownView(id, text, t, width, k = 1, links = null, marks = null, zoom = 1) {
  const whole = String(text ?? "");
  const blocks = splitBlocks(whole);
  const prose = (key, b) => {
    const src = marks ? [] : null;
    const view = marked(TextView.markdown(key, linkedMarkdown(b.text, links, b.start ?? 0, src)).selectable(true), src, marks);
    return k === 1 && zoom === 1 ? view : view.text_size(proseSize(k, zoom));
  };
  if (blocks.length === 1 && blocks[0].k === "md") return prose(`md-${id}-0`, blocks[0]);
  return v_flex().w_full().children(blocks.map((b, i) =>
    b.k === "code" ? codeBox(`md-${id}-k${i}`, b, t, k, marks)
      : b.k === "table" ? table(`md-${id}-t${i}`, b, t, width, k, whole, marks)
        : prose(`md-${id}-${i}`, b)));
}
