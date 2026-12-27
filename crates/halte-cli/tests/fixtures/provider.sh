#!/bin/sh
set -eu
if env | grep -q '=leaked-login$'; then exit 6; fi
dir=${CODEX_HOME:-${CLAUDE_CONFIG_DIR:-}}
if [ -z "$dir" ] && [ -f "$HOME/native-email" ]; then
  native=$(cat "$HOME/native-email")
  case "$*" in
    app-server)
      read -r init
      echo '{"id":1,"result":{}}'
      read -r initialized
      read -r account
      printf '{"id":2,"result":{"account":{"type":"chatgpt","email":"%s"}}}\n' "$native" ;;
    "auth status --json") printf '{"loggedIn":true,"authMethod":"claude.ai","email":"%s"}\n' "$native" ;;
    *) exit 8;;
  esac
  exit 0
fi
case "$dir" in "$HOME"/*/data) ;; *) exit 9;; esac
if [ "${1:-}" = "-c" ]; then shift 2; fi
if [ "${1:-}" = "--no-daemon" ]; then shift; fi
case "$*" in
  login|"login --device-auth"|"auth login --claudeai")
    printf '%s|%s\n' "$*" "${BROWSER:-}" >> "$HOME/signin.log"
    test "$EMAIL" != cancel || exit 3
    if [ "$EMAIL" = interrupt ]; then echo secret > "$dir/auth.json"; kill -INT 0; sleep 5; fi
    if [ "$EMAIL" = slow@example.com ]; then
      : > "$HOME/waiting"
      while [ ! -e "$HOME/release" ]; do sleep 0.05; done
    fi
    printf %s "$EMAIL" > "$dir/email" ;;
  app-server)
    read -r init
    echo '{"id":1,"result":{}}'
    read -r initialized
    read -r account
    echo '{"method":"notice"}'
    case "$account" in
      *thread/list*)
        request=$account
        while :; do
          id=$(printf %s "$request" | sed 's/.*"id":\([0-9]*\).*/\1/')
          case "$request" in
            *'"currentAccountOnly":true'*) file="$HOME/own-thread" ;;
            *) file="$HOME/group-thread" ;;
          esac
          if [ -f "$file" ]; then
            printf '{"id":%s,"result":{"data":[{"id":"%s","preview":"p","cwd":"/w","updatedAt":1}]}}\n' "$id" "$(cat "$file")"
          else
            printf '{"id":%s,"result":{"data":[]}}\n' "$id"
          fi
          read -r request || exit 0
        done ;;
    esac
    if [ "$EMAIL" = expired ]; then
      echo '{"id":2,"result":{"account":null}}'
      exit 0
    fi
    printf '{"id":2,"result":{"account":{"type":"chatgpt","email":"%s","planType":"plus"}}}\n' "$(cat "$dir/email")"
    if read -r more; then
      case "$more" in *account/rateLimits/read*) ;; *) exit 2;; esac
      used=20
      if [ "$(cat "$dir/email")" = a@example.com ]; then used=100; fi
      printf '{"id":3,"result":{"rateLimits":{"primary":{"usedPercent":%s}}}}\n' "$used"
    fi ;;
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
  profile-root) printf %s "$dir";;
  history-root)
    if [ -n "${CODEX_HOME:-}" ]; then
      test "$(readlink "$dir/sessions")" = "$CODEX_SQLITE_HOME/sessions"
      printf %s "$CODEX_SQLITE_HOME"
    else
      dirname "$(readlink "$dir/projects")"
    fi ;;
  config) cat "$dir/config.toml";;
  "resume --last") cat "$dir/sessions/chat" "$dir/email";;
  "resume --last -C /tmp") printf unchanged;;
  "resume "*) printf 'resumed %s:' "$2"; cat "$dir/email";;
  resume) printf codex-picker;;
  dialog) printf %s "${CLAUDE_CODE_DISABLE_ACCOUNT_DIALOG:-unset}";;
  "--continue") cat "$dir/projects/chat" "$dir/email";;
  "report "*) printf '{"rate_limits":{"five_hour":{"used_percentage":%s}}}' "$2" | halte quota claude --record;;
  "") cat "$dir/email";;
  *) exit 8;;
esac
