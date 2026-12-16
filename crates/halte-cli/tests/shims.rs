#![cfg(unix)]
use std::{fs, os::unix::fs::PermissionsExt, process::Command};

#[test]
fn shims_follow_local_selection_without_touching_native_logins() {
    run_shims(
        "switch",
        r#"

halte setup
if halte doctor codex; then exit 1; fi
. "$HOME/.zshrc"
halte setup
for p in codex claude; do
    test "$(command -v "$p")" = "$HOME/.halte/shims/$p"
    mkdir -p "$HOME/.$p"
    echo a@example.com > "$HOME/.$p/auth.json"
    if "$p"; then exit 8; fi
    test "$(halte current "$p")" = unselected
    EMAIL=a@example.com halte auth login "$p"
    test "$(cat "$HOME/.$p/auth.json")" = a@example.com
    test "$("$p")" = a@example.com
    mkdir -p "$HOME/.$p"
    echo original@example.com > "$HOME/.$p/auth.json"
    EMAIL=b@example.com halte auth login "$p"
    : > "$HOME/calls"
    halte use "$p" b@example.com
    test ! -s "$HOME/calls"
    test "$(halte current "$p")" = b@example.com
    test "$("$p")" = b@example.com
    test "$("$p" --help -- 'a b')" = 'a b'
    if [ "$p" = codex ]; then
        test "$(codex resume --last)" = b@example.com
        test "$(codex --no-daemon)" = b@example.com
        test "$(halte codex fork)" = b@example.com
    fi
    test "$(cat "$HOME/.$p/auth.json")" = original@example.com
    if halte use "$p" --native; then exit 9; fi
    test "$("$p")" = b@example.com
    halte use "$p" a@example.com
    test "$("$p")" = a@example.com
    if PATH="$HOME/.halte/shims" "$p"; then exit 1; else test "$?" = 127; fi
    if [ "$p" = codex ]; then codex logout; else claude auth logout; fi
    test "$(halte current "$p")" = b@example.com
    halte auth list "$p" --signed-out | grep -q a@example.com
    if [ "$p" = codex ]; then halte codex logout; else halte claude auth logout; fi
    test "$(halte current "$p")" = unselected
    test "$(cat "$HOME/.$p/auth.json")" = original@example.com
done
halte doctor
test "$(grep -c '^# >>> halte >>>' "$HOME/.zshrc")" = 1
data=$(halte doctor --paths | awk -F '\t' '$1=="data" {print $2}')
test -d "$data/accounts"
ln -s "$HOME/.codex" "$data/accounts/linked-home"
mkdir -p "$HOME/.codex/sessions"
echo keep > "$HOME/.codex/sessions/history"
if halte uninstall </dev/null; then exit 1; fi
test -e "$HOME/bin/halte"
test -L "$HOME/.halte/shims/codex"
halte uninstall --yes
test ! -e "$HOME/bin/halte"
test ! -d "$HOME/.halte"
test ! -d "$data"
test "$(cat "$HOME/.codex/sessions/history")" = keep
test "$(cat "$HOME/.zshrc")" = "echo keep"
for p in codex claude; do
    test -x "$HOME/$p"
    test "$(cat "$HOME/.$p/auth.json")" = original@example.com
done
"#,
    );
}

#[test]
fn refuses_to_replace_unrelated_files() {
    run_shims(
        "conflict",
        r#"
mkdir -p "$HOME/.halte/shims"
echo keep > "$HOME/.halte/shims/claude"
if halte setup; then exit 1; fi
test ! -L "$HOME/.halte/shims/codex"
test "$(cat "$HOME/.halte/shims/claude")" = keep
"#,
    );
}

#[test]
fn setup_keeps_existing_logins_separate_from_managed_profiles() {
    run_shims(
        "sync",
        r#"
for p in codex claude; do
    mkdir -p "$HOME/.$p"
    echo original@example.com > "$HOME/.$p/auth.json"
done
halte setup
export PATH="$HOME/.halte/shims:$PATH"
for p in codex claude; do
    test -z "$(halte auth list "$p")"
    if halte use "$p" original@example.com; then exit 1; fi
    if halte quota "$p"; then exit 1; fi
    test "$(halte current "$p")" = unselected
    EMAIL=original@example.com "$p" login
    test "$("$p")" = original@example.com
    EMAIL=second@example.com "$p" login
    test "$(halte current "$p")" = second@example.com
    test "$("$p")" = second@example.com
    if [ "$p" = claude ]; then
        EMAIL=third@example.com claude auth login --email third@example.com
    else
        EMAIL=third@example.com codex login --device-auth
        codex login status
    fi
    test "$("$p")" = third@example.com
    test "$(halte auth list "$p" | wc -l | tr -d ' ')" = 3
    if EMAIL=cancel "$p" login; then exit 1; fi
    if EMAIL=second@example.com "$p" login; then exit 1; fi
    if EMAIL=original@example.com "$p" login; then exit 1; fi
    test "$(halte auth list "$p" | wc -l | tr -d ' ')" = 3
    test "$(halte current "$p")" = third@example.com
    halte use "$p" second@example.com
    test "$("$p")" = second@example.com
    halte use "$p" original@example.com
    test "$("$p")" = original@example.com
    test "$(cat "$HOME/.$p/auth.json")" = original@example.com
done
"#,
    );
}

#[test]
fn upgrades_follow_relinked_provider_binaries_and_preserve_selection() {
    run_shims(
        "upgrade",
        r#"
halte setup
. "$HOME/.zshrc"
for p in codex claude; do
    EMAIL=work@example.com "$p" login
    mkdir -p "$HOME/Caskroom/$p/1" "$HOME/Caskroom/$p/2"
    mv "$HOME/$p" "$HOME/Caskroom/$p/1/$p"
    ln -s "$HOME/Caskroom/$p/1/$p" "$HOME/$p"
    test "$("$p")" = work@example.com
    cat > "$HOME/Caskroom/$p/2/$p" <<'SCRIPT'
#!/bin/sh
case "$1" in
    update|upgrade) test -z "${HALTE_PROFILE_DIR:-}" && echo updated ;;
    *) printf 'v2 '; cat "$HALTE_PROFILE_DIR/auth.json" ;;
esac
SCRIPT
    chmod +x "$HOME/Caskroom/$p/2/$p"
    ln -sf "$HOME/Caskroom/$p/2/$p" "$HOME/$p"
    test "$("$p" update)" = updated
    test "$("$p")" = "v2 work@example.com"
    test "$(halte current "$p")" = work@example.com
done
test "$(claude upgrade)" = updated
halte doctor
"#,
    );
}

#[test]
fn shims_survive_a_packaged_halte_upgrade() {
    run_shims(
        "halte-upgrade",
        r#"
mkdir -p "$HOME/Cellar/1/bin" "$HOME/Cellar/2/bin"
mv "$HOME/bin/halte" "$HOME/Cellar/1/bin/halte"
ln -s ../Cellar/1/bin/halte "$HOME/bin/halte"
halte setup
. "$HOME/.zshrc"
for p in codex claude; do
    EMAIL=work@example.com "$p" login
    test "$(readlink "$HOME/.halte/shims/$p")" = "$HOME/bin/halte"
done
mv "$HOME/Cellar/1/bin/halte" "$HOME/Cellar/2/bin/halte"
ln -sf ../Cellar/2/bin/halte "$HOME/bin/halte"
for p in codex claude; do test "$("$p")" = work@example.com; done
halte doctor

for p in codex claude; do ln -sf "$HOME/Cellar/1/bin/halte" "$HOME/.halte/shims/$p"; done
if halte doctor; then exit 1; fi
halte setup
halte doctor
for p in codex claude; do test "$("$p")" = work@example.com; done

ln -sf "$HOME/codex" "$HOME/.halte/shims/codex"
if halte setup; then exit 1; fi
test "$(readlink "$HOME/.halte/shims/codex")" = "$HOME/codex"
"#,
    );
}

#[test]
fn bash_finds_the_shims_after_setup_and_uninstall_restores_its_files() {
    run_shims(
        "bash",
        r#"
export SHELL=/bin/bash
if [ "$(uname)" = Darwin ]; then start=-lc; else start=-ic; fi
printf 'name=caf\351\n' | tee "$HOME/.bashrc" "$HOME/.profile" > "$HOME/original"
halte setup
halte setup
bash "$start" 'command -v codex' 2>/dev/null | grep -qx "$HOME/.halte/shims/codex"
test ! -e "$HOME/.bash_profile"
halte uninstall --yes
cmp "$HOME/original" "$HOME/.bashrc"
cmp "$HOME/original" "$HOME/.profile"
"#,
    );
}

fn run_shims(case: &str, script: &str) {
    let root = std::env::current_dir()
        .unwrap()
        .join(format!("../../target/shims-{case}-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    fs::create_dir(root.join("bin")).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_halte"), root.join("bin/halte")).unwrap();
    fs::write(root.join(".zshrc"), "echo keep\n").unwrap();
    for name in ["codex", "claude"] {
        let path = root.join(name);
        fs::write(&path, include_str!("fixtures/shim.sh")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let output = Command::new("/bin/sh")
        .env_clear()
        .env("HOME", &root)
        .env("SHELL", "/bin/zsh")
        .env("PATH", format!("{0}/bin:{0}:/usr/bin:/bin", root.display()))
        .args(["-ec", script])
        .output()
        .unwrap();
    fs::remove_dir_all(&root).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
