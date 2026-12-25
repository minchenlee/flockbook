// The pieces every view draws with (docs/design/DESIGN.md): state marks, buttons, keycaps, monograms, the two-choice
// control, empty screens. One place for their sizes, corners and colours, so a button on the approval card is the
// same button as on History. Colours come from the person's theme; the tints below are made from it.
import { div, svg } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import { icon, SPIN_MS } from "./state.js";

const rgb = (c) => { const m = /^#([0-9a-f]{6})$/i.exec(String(c ?? "")); return m ? [0, 2, 4].map((i) => parseInt(m[1].slice(i, i + 2), 16)) : null; };
// A theme colour at `a` (0 to 1) of its strength. A colour that is not "#rrggbb" stays as it is.
export const alpha = (c, a) => (rgb(c) ? c + Math.round(a * 255).toString(16).padStart(2, "0") : c);
const luminance = (c) => { const v = rgb(c).map((x) => { x /= 255; return x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4; }); return 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]; };
const contrast = (a, b) => { const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
// The text on a filled colour: white where it reads (3:1), else near black. A theme may have a pale accent.
const INK = "#1d1d1f";
export const on = (fill, t) => (!rgb(fill) ? t.background : contrast(fill, "#ffffff") >= 3 ? "#ffffff" : INK);
// Fills by strength, over whatever is behind: 1 a quiet row, 2 a chip or a plain button, 3 a pressed or empty one.
export const fill = (t, n = 2) => (rgb(t.foreground) ? alpha(t.foreground, [0, 0.04, 0.075, 0.12][n]) : t.raised);
// A chosen option's background: a breath of the accent.
export const chosen = (t) => (rgb(t.accent) ? alpha(t.accent, 0.12) : t.selected);
const dark = (t) => rgb(t.background) && luminance(t.background) < 0.2;
// Maximum contrast for the outline and letters on an active workspace.
export const workspaceInk = (t) => !rgb(t.background) ? t.foreground : dark(t) ? "#ffffff" : "#000000";
// A field or a row set into a card. In a light theme with white cards the window's gray would look like a stain
// there, so it is a light tint.
export const well = (t) => (rgb(t.background) && !dark(t) && luminance(t.raised) > luminance(t.background) ? fill(t, 1) : t.background);
// What failed, and what deletes. Red, but in a theme without colours (its `blocked` is a gray) the text colour.
export const danger = (t) => { const c = rgb(t.blocked); return c && Math.max(...c) - Math.min(...c) < 12 ? t.foreground : "#ff453a"; };

// A state's mark (DESIGN.md 6): one shape and one colour each, so it reads without the colour too. Working is an arc
// that turns, needs you a disc with "!", done a disc with a check, idle (or no agent) an empty ring.
export function statusMark(status, t, size = 14) {
  if (status === "working") return svg(icon("spinner")).size(size - 1).m(0.5).flex_none().text_color(t.working).spin(SPIN_MS);
  if (status === "done") return svg(icon("mark-done")).size(size).flex_none().text_color(t.done);
  if (status === "blocked") return svg(icon("mark-blocked")).size(size).flex_none().text_color(t.blocked);
  return svg(icon("mark-idle")).size(size).flex_none().text_color(t.dim);
}

// A key as a keycap: "⌘K", "Esc", "1". `over`: the colour it sits on, when that is a filled button.
export const keycap = (t, key, over = null) => div().h(18).min_w(18).px(5).flex().items_center().justify_center().flex_none().rounded(5)
  .text_size(11).font_weight(500).bg(over ? alpha(on(over, t), 0.2) : fill(t, 2)).text_color(over ? on(over, t) : t.muted).child(String(key));
// Keys and what they do, in a row: [[["↑", "↓"], "pick"], …].
export const keyHints = (t, list) => h_flex().gap(12).items_center().text_size(11.5).text_color(t.muted)
  .children(list.map(([keys, what]) => h_flex().gap(4).items_center().flex_none().children(keys.map((k) => keycap(t, k))).child(div().pl(1).child(what))));

// A button. kind: "primary" (one on a card at most: the accent), "danger", "plain". `off`: it cannot be pressed now.
// `key`: its keycap. `act(cx)` runs on the click.
export function button(t, id, label, act, { kind = "plain", off = false, key = null, tip = null, small = false, stop = false } = {}) {
  const color = kind === "primary" ? t.accent : kind === "danger" ? danger(t) : null;
  return h_flex().id(id).h(small ? 26 : 30).px(small ? 10 : 14).gap(7).items_center().flex_none().rounded(small ? 7 : 8).text_size(small ? 12 : 13).font_weight(500)
    .bg(off ? fill(t, 1) : color ?? fill(t, 2)).text_color(off ? t.dim : color ? on(color, t) : t.foreground)
    .when(Boolean(tip), (el) => el.tooltip(tip))
    .when(stop, (el) => el.on_mouse_down("left", (_e, cx) => cx?.stop_propagation?.()))
    .when(!off, (el) => el.hover((s) => (color ? s.opacity(0.88) : s.bg(fill(t, 3)))).on_click((_e, cx) => act(cx)))
    .when(key != null, (el) => el.child(keycap(t, key, off ? null : color)))
    .child(label);
}

// A small square button with only an icon.
export const iconButton = (t, id, name, act, { size = 24, glyph = 14, tip = null, round = 6 } = {}) => div().id(id).size(size).flex_none().flex().items_center().justify_center().rounded(round)
  .text_color(t.muted).hover((s) => s.bg(fill(t, 2)).text_color(t.foreground)).when(Boolean(tip), (el) => el.tooltip(tip))
  .on_click((e, cx) => act(cx, e)).child(svg(icon(name)).size(glyph));

// A name's two letters on a gray chip. `strong`: the chosen one, inverted.
export const monogramChip = (t, text, { size = 22, strong = false } = {}) => div().size(size).flex_none().rounded(6).flex().items_center().justify_center()
  .text_size(size >= 22 ? 10.5 : 9.5).font_semibold().bg(strong ? t.foreground : fill(t, 3)).text_color(strong ? t.background : t.muted).child(text);

// How many: orange only for what waits for you.
export const countBadge = (t, n, color = t.blocked) => div().min_w(18).h(18).px(5).rounded(9).flex().items_center().justify_center().flex_none()
  .text_size(11).font_semibold().bg(color).text_color(on(color, t)).child(String(n));

// A list's small heading.
export const sectionLabel = (t, text) => div().text_size(11).font_semibold().text_color(t.muted).child(text);

// The track and the choices of a segmented control. A choice: segment(…).id(…).on_click(…).
export const segments = (t) => h_flex().flex_none().p(2).gap(2).rounded(9).bg(fill(t, 2));
export const segment = (t, chosen, { off = false } = {}) => div().h(26).px(12).flex().items_center().flex_none().rounded(7).text_size(12.5)
  .text_color(chosen ? t.foreground : off ? t.dim : t.muted)
  .when(chosen, (el) => el.bg(!rgb(t.background) ? t.selected : dark(t) ? alpha(t.foreground, 0.18) : "#ffffff").font_weight(500).shadow_sm())
  .when(!chosen && !off, (el) => el.hover((s) => s.text_color(t.foreground)));

// A tile with an icon: what a card or an empty screen is about. `color`: tinted with it (a state), else gray.
export const tile = (t, name, { size = 32, color = null } = {}) => div().size(size).flex_none().rounded(Math.round(size * 0.28)).flex().items_center().justify_center()
  .bg(color ? alpha(color, 0.16) : fill(t, 2)).child(svg(icon(name)).size(Math.round(size * 0.5)).text_color(color ?? t.muted));

// A screen with nothing on it: what this is, one line of why, and what to do.
export function emptyScreen(t, { name, color = null, title, line = null, actions = [] }) {
  return v_flex().size_full().items_center().justify_center().gap(14).px(32)
    .when(Boolean(name), (el) => el.child(tile(t, name, { size: 44, color })))
    .child(v_flex().gap(4).items_center().max_w(420)
      .child(div().text_size(15).font_semibold().text_color(t.foreground).text_center().child(title))
      .when(Boolean(line), (el) => el.child(div().text_size(13).text_color(t.muted).text_center().child(line))))
    .when(actions.length > 0, (el) => el.child(h_flex().pt(2).gap(8).items_center().children(actions)));
}
