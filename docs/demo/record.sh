#!/bin/sh
# Record docs/images/halte.gif with made-up accounts and usage.
#
# Needs cargo, python3, tmux, uv (for `uvx asciinema`) and agg.
# Nothing outside a temporary directory is read or changed.
set -eu

repo=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
home=$work/home
bin=$work/bin
cast=$work/demo.cast
gif=${1:-$repo/docs/images/halte.gif}
trap 'tmux -L halte-demo kill-server 2>/dev/null || true; rm -rf "$work"' EXIT

cargo build --quiet --release -p halte-cli --manifest-path "$repo/Cargo.toml"
mkdir -p "$home" "$bin"
ln -s "$repo/target/release/halte" "$bin/halte"

cat > "$bin/codex" <<'EOF'
#!/bin/sh
dir=${CODEX_HOME:-$HOME/.codex}
while [ "${1:-}" = "-c" ]; do shift 2; done
if [ "${1:-}" = "--no-daemon" ]; then shift; fi
case "${1:-}" in
  login) printf %s "$EMAIL" > "$dir/email" ;;
  app-server)
    read -r _
    echo '{"id":1,"result":{}}'
    read -r _
    while read -r request; do
      id=$(printf %s "$request" | sed 's/.*"id":\([0-9]*\).*/\1/')
      email=$(cat "$dir/email")
      case "$request" in
        *account/read*)
          printf '{"id":%s,"result":{"account":{"type":"chatgpt","email":"%s","planType":"pro"}}}\n' "$id" "$email" ;;
        *rateLimits/read*)
          now=$(date +%s)
          case "$email" in
            personal@*) five=18 week=41 ;;
            *) five=64 week=12 ;;
          esac
          printf '{"id":%s,"result":{"rateLimits":{"primary":{"usedPercent":%s,"resetsAt":%s},"secondary":{"usedPercent":%s,"resetsAt":%s}}}}\n' \
            "$id" "$five" $((now + 11400)) "$week" $((now + 288000)) ;;
        *) printf '{"id":%s,"result":{"data":[]}}\n' "$id" ;;
      esac
    done ;;
  *) echo "Codex would start here" ;;
esac
EOF

cat > "$bin/claude" <<'EOF'
#!/bin/sh
dir=${CLAUDE_CONFIG_DIR:-$HOME/.claude}
case "$*" in
  "auth login"*) printf %s "$EMAIL" > "$dir/email" ;;
  "auth status --json")
    printf '{"loggedIn":true,"authMethod":"claude.ai","email":"%s"}\n' "$(cat "$dir/email")" ;;
  "report "*)
    now=$(date +%s)
    printf '{"rate_limits":{"five_hour":{"used_percentage":%s,"resets_at":%s},"seven_day":{"used_percentage":%s,"resets_at":%s}}}' \
      "$2" $((now + 7900)) "$3" $((now + 349000)) | halte quota claude --record ;;
  *) echo "Claude Code would start here" ;;
esac
EOF
chmod +x "$bin/codex" "$bin/claude"

demo() {
  env -i HOME="$home" PATH="$bin:/usr/bin:/bin" TERM=xterm-256color LANG=en_US.UTF-8 EMAIL="${EMAIL:-}" "$@"
}

for provider in claude codex; do
  EMAIL=personal@example.com demo halte auth login "$provider" >/dev/null 2>&1
  EMAIL=work@example.com demo halte auth login "$provider" >/dev/null 2>&1
  demo halte use "$provider" work@example.com >/dev/null
done
demo halte group codex personal@example.com team >/dev/null
demo halte group codex work@example.com team >/dev/null
demo halte --account personal@example.com claude report 7 23 >/dev/null
demo halte --account work@example.com claude report 32 55 >/dev/null

python3 - "$home" <<'EOF'
import datetime, json, os, random, sys, uuid

home = sys.argv[1]
dumps = lambda value: json.dumps(value, separators=(",", ":"))
rng = random.Random(7)
today = datetime.date.today()
claude_models = ["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"]
projects = os.path.join(home, ".claude", "projects", "-work-app")
os.makedirs(projects, exist_ok=True)
for back in range(75):
    day = today - datetime.timedelta(days=back)
    if back and rng.random() < 0.25:
        continue
    stamp = f"{day.isoformat()}T01:00:00Z"
    lines = []
    for i in range(rng.randint(20, 60)):
        model = rng.choices(claude_models, weights=[6, 2, 1])[0]
        usage = {
            "input_tokens": rng.randint(20, 400),
            "output_tokens": rng.randint(300, 6000),
            "cache_creation_input_tokens": rng.randint(0, 30000),
            "cache_read_input_tokens": rng.randint(50000, 400000),
        }
        lines.append(dumps({
            "timestamp": stamp,
            "requestId": f"req_{back}_{i}",
            "message": {"id": f"msg_{back}_{i}", "model": model, "usage": usage},
        }))
    with open(os.path.join(projects, f"{uuid.UUID(int=rng.getrandbits(128))}.jsonl"), "w") as f:
        f.write("\n".join(lines) + "\n")

    if back and rng.random() < 0.3:
        continue
    sessions = os.path.join(home, ".codex", "sessions", f"{day:%Y}", f"{day:%m}", f"{day:%d}")
    os.makedirs(sessions, exist_ok=True)
    events = [dumps({"type": "turn_context", "payload": {"model": "gpt-6.2-sol"}})]
    total = {"input_tokens": 0, "cached_input_tokens": 0, "output_tokens": 0}
    for i in range(rng.randint(10, 40)):
        cached = rng.randint(50000, 200000)
        last = {
            "input_tokens": cached + rng.randint(1000, 20000),
            "cached_input_tokens": cached,
            "output_tokens": rng.randint(200, 3000),
        }
        total = {key: total[key] + last[key] for key in total}
        events.append(dumps({
            "timestamp": f"{day.isoformat()}T01:{i % 60:02d}:00Z",
            "type": "event_msg",
            "payload": {"type": "token_count", "info": {"total_token_usage": total, "last_token_usage": last}},
        }))
    name = f"rollout-{day.isoformat()}T11-00-00-{uuid.UUID(int=rng.getrandbits(128))}.jsonl"
    with open(os.path.join(sessions, name), "w") as f:
        f.write("\n".join(events) + "\n")
EOF

demo halte usage daily --today >/dev/null

tmux -L halte-demo new-session -d -x 118 -y 34 \
  "uvx asciinema rec --quiet --overwrite --command 'env -i HOME=$home PATH=$bin:/usr/bin:/bin TERM=xterm-256color LANG=en_US.UTF-8 halte' $cast"
keys() {
  for key in "$@"; do
    tmux -L halte-demo send-keys "$key"
    sleep 0.8
  done
}
sleep 4
keys Up Down
sleep 1.5
keys Tab Up
sleep 1
keys g
sleep 2
keys Escape Down
sleep 1.5
keys u
sleep 3
keys Down Down Tab
sleep 1.5
keys Tab
sleep 1.5
keys Right Right
sleep 1.5
keys Escape
sleep 2
keys q
while tmux -L halte-demo has-session 2>/dev/null; do sleep 0.5; done

agg --font-size 16 --idle-time-limit 2 --last-frame-duration 3 \
  --theme 24283b,c0caf5,1d202f,f7768e,9ece6a,e0af68,7aa2f7,bb9af7,7dcfff,a9b1d6,414868,f7768e,9ece6a,e0af68,7aa2f7,bb9af7,7dcfff,c0caf5 \
  "$cast" "$gif"
echo "Wrote $gif"
