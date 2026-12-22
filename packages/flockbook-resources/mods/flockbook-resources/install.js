// The one-line install to show when the helper is missing or of another version (update.rs ONE_LINE is the same
// line): install.sh, or install.ps1 on Windows, where the line works in PowerShell and in cmd.
import { window } from "herdr";
import { MOD } from "./modname.js";

const RELEASE = "https://github.com/minchenlee/flockbook/releases/latest/download";

// `alone`: a gallery mod without the Flockbook layout. The install puts in the helper only.
export function installCommand(alone = MOD !== "flockbook", platform = window()?.platform) {
  if (platform === "windows") {
    return alone
      ? `powershell -c "& ([scriptblock]::Create((irm ${RELEASE}/install.ps1))) --helper-only"`
      : `powershell -c "irm ${RELEASE}/install.ps1 | iex"`;
  }
  return `curl -fsSL ${RELEASE}/install.sh | sh${alone ? " -s -- --helper-only" : ""}`;
}
