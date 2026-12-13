use halte_core::provider::Provider;
use std::io::{self, Write};

pub const EXPORT_FILE: &str = "HALTE_EXPORT_FILE";

pub fn export_line(provider: Provider, id: &str) -> String {
    format!(
        "export {}='{}'",
        provider.terminal_key(),
        id.replace('\'', "'\\''")
    )
}

pub fn unset_line(provider: Provider) -> String {
    format!("unset {}", provider.terminal_key())
}

pub fn shell_applies() -> bool {
    std::env::var_os(EXPORT_FILE).is_some()
}

pub fn emit(line: &str, out: &mut impl Write) -> io::Result<()> {
    match std::env::var_os(EXPORT_FILE) {
        Some(path) => {
            let mut file = std::fs::OpenOptions::new().append(true).open(path)?;
            writeln!(file, "{line}")
        }
        None => writeln!(out, "{line}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_line_quotes_ids() {
        let cases = [
            ("plain", "abc", "export HALTE_CODEX_PROFILE='abc'"),
            ("quote", "a'b", "export HALTE_CODEX_PROFILE='a'\\''b'"),
        ];
        for (name, id, expected) in cases {
            assert_eq!(export_line(Provider::Codex, id), expected, "{name}");
        }
    }
}
