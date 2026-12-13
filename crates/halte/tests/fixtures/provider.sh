#!/bin/sh
set -eu
test -z "${OPENAI_API_KEY:-}${ANTHROPIC_API_KEY:-}${CLAUDE_CODE_OAUTH_TOKEN:-}"
dir=${CODEX_HOME:-${CLAUDE_CONFIG_DIR:-}}
case "$dir" in "$HOME"/*/data) ;; *) exit 9;; esac
case "$*" in
  login|"auth login --claudeai")
    test "$EMAIL" != cancel || exit 3
    printf %s "$EMAIL" > "$dir/email" ;;
  app-server)
    read -r init
    echo '{"id":1,"result":{}}'
    read -r initialized
    read -r account
    echo '{"method":"notice"}'
    if [ "$EMAIL" = expired ]; then
      echo '{"id":2,"result":{"account":null}}'
      exit 0
    fi
    printf '{"id":2,"result":{"account":{"type":"chatgpt","email":"%s","planType":"plus"}}}\n' "$(cat "$dir/email")" ;;
  "auth status --json")
    case "$EMAIL" in
      expired) echo '{"loggedIn":false}'; exit 1;;
      invalid) echo 'sensitive provider response'; exit 1;;
      mismatch) echo '{"loggedIn":true,"authMethod":"claude.ai","email":"other@example.com"}'; exit 0;;
    esac
    printf '{"loggedIn":true,"authMethod":"claude.ai","email":"%s"}\n' "$(cat "$dir/email")" ;;
  logout|"auth logout")
    test "$EMAIL" != reject || exit 5
    case "$0:$*" in */codex:logout|*/claude:"auth logout") ;; *) exit 7;; esac
    printf '%s' "$dir" > "$HOME/logout-path"
    mv "$dir/email" "$dir/session" ;;
  "") cat "$dir/email";;
  *) exit 8;;
esac
