#!/bin/sh
set -eu
echo call >> "$HOME/calls"
case "$0" in
  */codex) dir=${CODEX_HOME:-"$HOME/.codex"} ;;
  */claude) dir=${CLAUDE_CONFIG_DIR:-"$HOME/.claude"} ;;
esac
file="$dir/auth.json"
if [ "${1:-}" = "-c" ]; then shift 2; fi
# A shared daemon can retain a different login even after the home changes.
case "$0" in
  */codex)
    case "${1:-}" in
      --no-daemon) shift ;;
      ""|resume|fork) echo stale-daemon@example.com; exit 0 ;;
    esac ;;
esac
case "$*" in
  logout|"auth logout") mv "$file" "$dir/signed-out.json";;
  "login status") test -f "$file" ;;
  login|"login --device-auth"|"auth login --email third@example.com"|"auth login"|"auth login --claudeai") test "$EMAIL" != cancel || exit 3; printf %s "$EMAIL" > "$file" ;;
  app-server)
    read -r init
    echo '{"id":1,"result":{}}'
    read -r initialized
    read -r account
    if [ -f "$file" ]; then
      printf '{"id":2,"result":{"account":{"type":"chatgpt","email":"%s"}}}\n' "$(cat "$file")"
    else echo '{"id":2,"result":{"account":null}}'; fi ;;
  "auth status --json")
    if [ ! -f "$file" ]; then echo '{"loggedIn":false}'
    else printf '{"loggedIn":true,"authMethod":"claude.ai","email":"%s"}\n' "$(cat "$file")"; fi ;;
  ""|"resume --last"|fork) cat "$file" ;;
  "--help -- a b") test "$#" = 3 && printf %s "$3" ;;
  *) exit 2 ;;
esac
