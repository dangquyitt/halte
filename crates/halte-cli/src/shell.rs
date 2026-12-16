//! Add and remove Halte startup blocks.
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

const POSIX: &str = r#"# >>> halte >>>
case "$PATH" in
  "${HALTE_HOME:-$HOME/.halte}/shims"|"${HALTE_HOME:-$HOME/.halte}/shims:"*) ;;
  *) export PATH="${HALTE_HOME:-$HOME/.halte}/shims:$PATH" ;;
esac
# <<< halte <<<
"#;
const FISH: &str = r#"# >>> halte >>>
if test -n "$HALTE_HOME"
    fish_add_path --path --move "$HALTE_HOME/shims"
else
    fish_add_path --path --move "$HOME/.halte/shims"
end
# <<< halte <<<
"#;

pub fn home() -> io::Result<PathBuf> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| io::Error::other("expected an absolute HOME"))
}

// Terminals on macOS start bash as a login shell, which reads only the first of these.
const BASH_LOGIN: [&str; 3] = [".bash_profile", ".bash_login", ".profile"];

fn bash_startup(home: &Path, login_shell: bool) -> PathBuf {
    if !login_shell {
        return home.join(".bashrc");
    }
    let existing = BASH_LOGIN.iter().find(|name| home.join(name).is_file());
    home.join(existing.unwrap_or(&BASH_LOGIN[0]))
}

fn directory(key: &str, fallback: PathBuf) -> PathBuf {
    env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or(fallback)
}

fn fish_startup(home: &Path) -> PathBuf {
    directory("XDG_CONFIG_HOME", home.join(".config")).join("fish/conf.d/halte.fish")
}

fn zsh_startup(home: &Path) -> PathBuf {
    directory("ZDOTDIR", home.to_owned()).join(".zshrc")
}

fn startup_file(shell: &str, home: &Path) -> Option<PathBuf> {
    Some(match shell {
        "zsh" => zsh_startup(home),
        "bash" => bash_startup(home, cfg!(target_os = "macos")),
        "sh" => home.join(".profile"),
        "fish" => fish_startup(home),
        _ => return None,
    })
}

fn with_path(error: &io::Error, path: &Path) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

// Startup files can contain any bytes, so never require UTF-8.
fn read(path: &Path) -> io::Result<Vec<u8>> {
    match fs::read(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        other => other.map_err(|e| with_path(&e, path)),
    }
}

fn strip(text: &[u8]) -> Vec<u8> {
    let mut result = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(tail) = [POSIX, FISH]
            .iter()
            .find_map(|block| rest.strip_prefix(block.as_bytes()))
        {
            rest = tail;
        } else {
            let end = rest
                .iter()
                .position(|byte| *byte == b'\n')
                .map_or(rest.len(), |i| i + 1);
            result.extend_from_slice(&rest[..end]);
            rest = &rest[end..];
        }
    }
    result
}

pub fn setup() -> io::Result<PathBuf> {
    let home = home()?;
    let shell = env::var_os("SHELL").unwrap_or_else(|| "sh".into());
    let name = Path::new(&shell).file_name().and_then(|name| name.to_str());
    let path = name
        .and_then(|name| startup_file(name, &home))
        .ok_or_else(|| {
            io::Error::other("unsupported shell, add ~/.halte/shims to the front of PATH")
        })?;
    let text = read(&path)?;
    let mut next = strip(&text);
    let marker = b"# >>> halte >>>";
    if next.windows(marker.len()).any(|part| part == marker) {
        return Err(io::Error::other(format!(
            "check edited Halte block in {}",
            path.display()
        )));
    }
    if next.last().is_some_and(|byte| *byte != b'\n') {
        next.push(b'\n');
    }
    let block = if name == Some("fish") { FISH } else { POSIX };
    next.extend_from_slice(block.as_bytes());
    if next != text {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, next).map_err(|e| with_path(&e, &path))?;
    }
    Ok(path)
}

pub fn uninstall() -> io::Result<()> {
    let home = home()?;
    let fish = fish_startup(&home);
    let mut paths = vec![zsh_startup(&home), home.join(".bashrc"), fish.clone()];
    paths.extend(BASH_LOGIN.map(|name| home.join(name)));
    for path in paths {
        let text = read(&path)?;
        let next = strip(&text);
        if next == text {
            continue;
        }
        if path == fish && next.is_empty() {
            fs::remove_file(path)?;
        } else {
            fs::write(&path, next).map_err(|e| with_path(&e, &path))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removes_only_exact_integration_lines() {
        let mut script = b"caf\xe9\n".to_vec();
        script.extend(format!("keep\n{POSIX}{FISH}# {POSIX}tail").bytes());
        let mut expected = b"caf\xe9\n".to_vec();
        expected.extend(format!("keep\n# {POSIX}tail").bytes());
        assert_eq!(strip(&script), expected);
    }

    #[test]
    fn login_bash_uses_the_file_it_already_reads() {
        let home = env::temp_dir().join(format!("halte-bash-{}", std::process::id()));
        fs::create_dir(&home).unwrap();
        assert_eq!(bash_startup(&home, false), home.join(".bashrc"));
        assert_eq!(bash_startup(&home, true), home.join(".bash_profile"));
        for name in [".profile", ".bash_login", ".bash_profile"] {
            fs::write(home.join(name), "").unwrap();
            assert_eq!(bash_startup(&home, true), home.join(name));
        }
        fs::remove_dir_all(home).unwrap();
    }
}
