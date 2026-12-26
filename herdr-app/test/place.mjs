// Where a chat's last scroll call puts the list, in px from its start: Herdr's rules, measured on 0.1.21. "center" puts
// the item's middle in the middle of the screen; the 1 px item after the last row is the end.
import { calls } from "./stub/ui.mjs";
// A screen of 30 px, so a chat of a few rows scrolls.
export const smallScreen = (v, height = 30) => { v.scroll.viewport_size = () => ({ width: 900, height }); return v; };
export function placeOf(v) {
  const [, i, how] = calls.filter((c) => c[0] === "scroll_to_item").at(-1), items = v.items(v.feed().rows);
  if (i === items.length) return "end";
  if (how !== "center") return `item ${i} at the ${how}: only brought into view`;
  return Math.round((items.slice(0, i).reduce((sum, it) => sum + it.h, 0) + items[i].h / 2 - v.viewHeight() / 2) * 100) / 100;
}
