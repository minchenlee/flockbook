#!/bin/sh
# (Written by the Flockbook helper, `flockbook-modfeed statusline on`. The same script the Mac app puts on a host:
# RemoteHooks.statusLineScript in Sources/HerdrKit/RemoteHooks.swift; change both together.)
# Flockbook: Claude Code's statusLine command on this machine while "Show Claude Code status line" is on.
#   flockbook-statusline --dir <folder>
# Runs your own statusLine command (kept in <folder>/.original-command) with the same input, prints its output
# unchanged and exits with its status, so Claude Code shows what it showed before. Saves the input and the
# output in <folder> for Flockbook. No own command: prints nothing. A command still running after 10 s
# is stopped (status 124).
[ -n "${FLOCKBOOK_STATUSLINE+x}" ] && exit 0
[ "${1-}" = --dir ] && [ -n "${2-}" ] || exit 0
d=$2
exec 2>/dev/null
umask 077
cmd=
[ -f "$d/.original-command" ] && cmd=$(cat "$d/.original-command")
case $cmd in *flockbook-statusline*) cmd= ;; esac
FLOCKBOOK_STATUSLINE=1
export FLOCKBOOK_STATUSLINE
mkdir -p "$d"
in=$(mktemp "$d/.tmp.XXXXXX") || in=
if [ -z "$in" ]; then
  # Nothing can be saved here: the owner's command still runs, as before.
  [ -n "$cmd" ] || exit 0
  exec /bin/sh -c "$cmd"
fi
cat > "$in"
sid=$(head -c 262144 "$in" | tr -d '\r\n' | LC_ALL=C grep -o '"session_id"[[:space:]]*:[[:space:]]*"[A-Za-z0-9_-]*"' | head -n 1 | LC_ALL=C sed 's/^.*"\([A-Za-z0-9_-]*\)"$/\1/')
[ ${#sid} -le 128 ] || sid=
save() {
  t=$(mktemp "$d/.tmp.XXXXXX") || return 0
  if head -c "$2" "$1" > "$t" && mv -f "$t" "$d/$3"; then :; else rm -f "$t"; fi
}
[ -n "$sid" ] && save "$in" 262144 "$sid.json"
if [ -z "$cmd" ]; then
  [ -n "$sid" ] && save /dev/null 1 "$sid.out"
  rm -f "$in"
  exit 0
fi
out=$(mktemp "$d/.tmp.XXXXXX") || { /bin/sh -c "$cmd" < "$in"; st=$?; rm -f "$in"; exit $st; }
stop=$out.stop
p=
w=
quit() {
  [ -n "$p" ] && { kill -KILL -"$p" || kill -KILL "$p"; }
  [ -n "$w" ] && kill "$w"
  rm -f "$in" "$out" "$stop"
  exit "$1"
}
# Claude Code stops a run that a newer one replaces: the owner's command stops too.
trap 'quit 143' TERM
trap 'quit 130' INT
trap 'quit 129' HUP
# Its own process group where setsid exists, so a stop reaches what it started.
if command -v setsid >/dev/null; then
  setsid /bin/sh -c "$cmd" < "$in" > "$out" &
else
  /bin/sh -c "$cmd" < "$in" > "$out" &
fi
p=$!
(
  sleep 10
  : > "$stop"
  kill -TERM -"$p" || kill -TERM "$p"
  sleep 1
  kill -KILL -"$p" || kill -KILL "$p"
) < /dev/null > /dev/null &
w=$!
wait "$p"
st=$?
kill "$w"
[ -f "$stop" ] && st=124
head -c 1048576 "$out"
if [ "$st" -ne 124 ] && [ -n "$sid" ] && { [ "$st" -eq 0 ] || [ -s "$out" ]; }; then save "$out" 65536 "$sid.out"; fi
rm -f "$in" "$out" "$stop"
exit "$st"

