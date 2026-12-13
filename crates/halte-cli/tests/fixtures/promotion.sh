#!/bin/sh
# A fake login contains just an email. Never run against a real provider home.
set -eu
umask 077
case "$0" in
  */codex) dir=${CODEX_HOME:-"$HOME/.codex"} ;;
  */claude) dir=${CLAUDE_CONFIG_DIR:-"$HOME/.claude"} ;;
  *) exit 1 ;;
esac
file="$dir/auth.json"
if [ "${1:-}" = "-c" ]; then shift 2; fi
case "$*" in
  login|"auth login --claudeai") printf %s "$EMAIL" > "$file" ;;
  "auth login --claudeai --email "*)
    mkdir -p "$dir"
    printf %s "$5" > "$file" ;;
  app-server)
    if [ -f "$HOME/watch" ]; then touch "$HOME/probed"; fi
    read -r init
    echo '{"id":1,"result":{}}'
    read -r initialized
    read -r account
    if [ ! -f "$file" ]; then
      echo '{"id":2,"result":{"account":null}}'
    else
      email=$(cat "$file")
      if [ -f "$HOME/check-pair" ]; then
        if [ "$dir" = "$HOME/.codex" ]; then role=native; else role=managed; fi
        touch "$HOME/$role-$email"
        if [ "$role" = native ]; then peer=managed; else peer=native; fi
        if [ "$email" = work@example.com ]; then other=other@example.com; else other=work@example.com; fi
        retries=100
        while [ ! -f "$HOME/$peer-$other" ]; do
          retries=$((retries-1))
          if [ "$retries" -eq 0 ]; then touch "$HOME/serial"; break; fi
          sleep 0.01
        done
        if [ "$role" = managed ] && [ "$email" = work@example.com ]; then email=wrong@example.com; fi
      fi
      if [ "$dir" = "$HOME/.codex" ] && [ -f "$HOME/mismatch" ]; then email=other@example.com; fi
      printf '{"id":2,"result":{"account":{"type":"chatgpt","email":"%s"}}}\n' "$email"
    fi ;;
  "auth status --json")
    if [ ! -f "$file" ]; then echo '{"loggedIn":false}'
    else printf '{"loggedIn":true,"authMethod":"claude.ai","email":"%s"}\n' "$(cat "$file")"; fi ;;
  logout|"auth logout") mv "$file" "$dir/previous" ;;
  "") cat "$file" ;;
  *) exit 2 ;;
esac
