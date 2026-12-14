//! Add and remove only known Halte startup lines, including earlier zsh setups.
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

const POSIX: &str = r#"# >>> halte >>>
case "$PATH" in
  "$HOME/.halte/shims"|"$HOME/.halte/shims:"*) ;;
  *) export PATH="$HOME/.halte/shims:$PATH" ;;
esac
# <<< halte <<<
"#;
const FISH: &str = r#"# >>> halte >>>
fish_add_path --path --move "$HOME/.halte/shims"
# <<< halte <<<
"#;
const OLD_ZSH: &str = r#"# Halte account shims
if [[ -d "$HOME/.halte/shims" ]]; then
  path=("$HOME/.halte/shims" "${(@)path:#$HOME/.halte/shims}")
fi
"#;
const OLD_EXPORT: &str = "export PATH=\"$HOME/.halte/shims:$PATH\"\n";

pub fn home() -> io::Result<PathBuf> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| io::Error::other("expected an absolute HOME"))
}

fn profiles(home: &Path) -> Vec<(&'static str, PathBuf)> {
    let dir = |key: &str, fallback: &Path| {
        env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| fallback.to_owned())
    };
    vec![
        ("zsh", dir("ZDOTDIR", home).join(".zshrc")),
        ("bash", home.join(".bashrc")),
        ("sh", home.join(".profile")),
        (
            "fish",
            dir("XDG_CONFIG_HOME", &home.join(".config")).join("fish/conf.d/halte.fish"),
        ),
    ]
}

fn read(path: &Path) -> io::Result<String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        other => other,
    }
}

fn strip(text: &str) -> String {
    let mut result = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(tail) = [POSIX, FISH, OLD_ZSH, OLD_EXPORT]
            .iter()
            .find_map(|block| rest.strip_prefix(block))
        {
            rest = tail;
        } else {
            let end = rest.find('\n').map_or(rest.len(), |i| i + 1);
            result.push_str(&rest[..end]);
            rest = &rest[end..];
        }
    }
    result
}

pub fn setup() -> io::Result<PathBuf> {
    let home = home()?;
    let shell = env::var_os("SHELL").unwrap_or_else(|| "sh".into());
    let (name, path) = profiles(&home)
        .into_iter()
        .find(|(name, _)| Path::new(&shell).file_name().is_some_and(|v| v == *name))
        .ok_or_else(|| {
            io::Error::other("unsupported shell, add ~/.halte/shims to the front of PATH")
        })?;
    let text = read(&path)?;
    let mut next = strip(&text);
    if next.contains("# >>> halte >>>") {
        return Err(io::Error::other(format!(
            "check edited Halte block in {}",
            path.display()
        )));
    }
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    next.push_str(if name == "fish" { FISH } else { POSIX });
    if next != text {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, next)?;
    }
    Ok(path)
}

pub fn uninstall() -> io::Result<()> {
    for (name, path) in profiles(&home()?) {
        let text = read(&path)?;
        let next = strip(&text);
        if next != text {
            if name == "fish" && next.is_empty() {
                fs::remove_file(path)?;
            } else {
                fs::write(path, next)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removes_only_exact_integration_lines() {
        let script = format!("keep\n{OLD_ZSH}{POSIX}{FISH}{OLD_EXPORT}# {OLD_EXPORT}tail");
        assert_eq!(strip(&script), format!("keep\n# {OLD_EXPORT}tail"));
    }
}
