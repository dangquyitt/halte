use crate::provider::Provider;
use serde_json::{Value, json};
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::process::Stdio;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

pub(crate) const LOGIN_CONFIG: &str = "cli_auth_credentials_store = \"file\"\n";

pub(super) fn login(data: &Path, method: crate::accounts::SignIn) -> io::Result<()> {
    fs::write(data.join("config.toml"), LOGIN_CONFIG)?;
    let args: &[&str] = match method {
        crate::accounts::SignIn::Browser => &["login"],
        crate::accounts::SignIn::Link => &["login", "--device-auth"],
    };
    Provider::Codex.authenticate(data, "login", args, &[])
}

// The server can emit notifications between a request and its response.
fn read_response(
    lines: &mut impl Iterator<Item = io::Result<String>>,
    id: u32,
) -> io::Result<Value> {
    for line in lines {
        let mut message: Value = serde_json::from_str(&line?).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid JSON from the Codex app server",
            )
        })?;
        if message["id"] != id {
            continue;
        }
        if !message["result"].is_object() {
            return Err(io::Error::other("could not read the Codex account"));
        }
        return Ok(message["result"].take());
    }
    Err(io::Error::other(
        "Codex closed the connection before sending account information",
    ))
}

fn exchange(mut input: impl Write, output: impl io::Read, quota: bool) -> io::Result<Value> {
    let mut lines = BufReader::new(output).lines();
    let initialize = json!({
        "id": 1,
        "method": "initialize",
        "params": {
            "clientInfo": { "name": "halte", "version": env!("CARGO_PKG_VERSION") }
        }
    });
    writeln!(input, "{initialize}")?;
    read_response(&mut lines, 1)?;
    writeln!(input, "{}", json!({"method": "initialized"}))?;

    let query = json!({
        "id": 2,
        "method": "account/read",
        "params": { "refreshToken": false }
    });
    writeln!(input, "{query}")?;
    let mut result = read_response(&mut lines, 2)?;
    if result.get("account").is_some_and(Value::is_null) {
        return Ok(Value::Null);
    }
    if result["account"]["type"] != "chatgpt" {
        return Err(io::Error::other(
            "could not confirm the ChatGPT subscription login",
        ));
    }
    if quota {
        writeln!(
            input,
            "{}",
            json!({"id":3,"method":"account/rateLimits/read","params":{}})
        )?;
        result["account"]["limits"] = read_response(&mut lines, 3)?["rateLimits"].take();
    }
    Ok(result["account"].take())
}

pub(super) fn read_account(data: Option<&Path>) -> io::Result<Option<Value>> {
    query(data, false)
}

pub(crate) fn query(data: Option<&Path>, quota: bool) -> io::Result<Option<Value>> {
    let mut command = Provider::Codex.query_command(data)?;
    let mut child = command
        .arg("app-server")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("could not start the Codex app server: {e}"),
            )
        })?;
    let input = child.stdin.take().expect("piped stdin");
    let output = child.stdout.take().expect("piped stdout");
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let result = exchange(input, output, quota).map_err(|error| {
            // Broken stdout is normal in a Unix pipeline. A closed RPC pipe is a failure.
            if error.kind() == io::ErrorKind::BrokenPipe {
                io::Error::other("Codex closed the account query pipe")
            } else {
                error
            }
        });
        let _ = tx.send(result);
    });
    let result = rx.recv_timeout(Duration::from_secs(20));
    let _ = child.kill();
    child.wait()?;
    let account =
        result.map_err(|_| io::Error::other("timed out waiting for the Codex account"))??;
    Ok((!account.is_null()).then_some(account))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_query_ignores_notifications_and_disables_refresh() {
        let replies = br#"{"id":1,"result":{}}
{"method":"notice"}
{"id":2,"result":{"account":{"type":"chatgpt","email":"user@example.com"}}}
"#;
        let mut input = Vec::new();
        let account = exchange(&mut input, replies.as_slice(), false).unwrap();
        assert_eq!(account["email"], "user@example.com");
        let requests: Vec<Value> = input
            .lines()
            .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
            .collect();
        assert_eq!(requests[0]["method"], "initialize");
        assert_eq!(requests[1]["method"], "initialized");
        assert_eq!(requests[2]["method"], "account/read");
        assert_eq!(requests[2]["params"]["refreshToken"], false);
    }

    #[test]
    fn a_rejected_query_does_not_expose_the_provider_response() {
        let replies = br#"{"id":1,"result":{}}
{"id":2,"error":{"message":"private provider data"}}
"#;
        let err = exchange(io::sink(), replies.as_slice(), false).unwrap_err();
        assert_eq!(err.to_string(), "could not read the Codex account");
    }
}
