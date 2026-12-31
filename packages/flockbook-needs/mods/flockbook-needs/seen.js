// The green check is news: it stays until someone looks at the chat of that agent, then it is an empty circle, until the
// agent finishes again. Herdr clears it when it shows the agent's terminal, not when the chat is on screen, so the bar says
// it for the chat (the helper's `seen`). It is Herdr's own note on the terminal: one look clears it in every window, on
// every machine and on the phone page.
import { layout, shared, window } from "herdr";
import { currentAgent, KEY_SCREEN, viewOnScreen, windowUp } from "./state.js";
import { call, hasCommand } from "./sidecar.js";

const AGAIN_MS = 10_000;   // a machine that did not answer is asked again after this
let last = { key: "", at: 0 };

// The finished agent someone looks at now: its chat is on screen, in the window in front. The live layout says so: it
// can show another screen than the one this mod picked last. Herdr itself notes a terminal that is shown. A layout not
// known yet: the picked screen. A window that does not say whether it is in front (it just opened): nobody looks.
export function looking() {
  if (!windowUp() || window()?.active !== true) return null;
  if (layout() ? !viewOnScreen("chat") : !["chat", "tab"].includes(shared(KEY_SCREEN) ?? "chat")) return null;
  const a = currentAgent();
  return a?.status === "done" ? a : null;
}

export async function keepSeen(now = Date.now()) {
  const a = looking();
  if (!a) { last = { key: "", at: 0 }; return; }
  const key = `${a.address} ${a.since}`;
  if (last.key === key && now - last.at < AGAIN_MS) return;
  last = { key, at: now };
  if (await hasCommand("seen")) await call("seen", ["--terminal", a.address]);
}
