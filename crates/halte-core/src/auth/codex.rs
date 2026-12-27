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

const ACCOUNT_FAILURE: &str = "could not read the Codex account";
const THREADS_FAILURE: &str = "could not list Codex sessions";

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
    failure: &str,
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
            return Err(io::Error::other(failure.to_owned()));
        }
        return Ok(message["result"].take());
    }
    Err(io::Error::other(format!(
        "Codex closed the connection: {failure}"
    )))
}

fn initialize(
    input: &mut impl Write,
    lines: &mut impl Iterator<Item = io::Result<String>>,
) -> io::Result<()> {
    let initialize = json!({
        "id": 1,
        "method": "initialize",
        "params": {
            "clientInfo": { "name": "halte", "version": env!("CARGO_PKG_VERSION") }
        }
    });
    writeln!(input, "{initialize}")?;
    read_response(lines, 1, "could not start the Codex app server")?;
    writeln!(input, "{}", json!({"method": "initialized"}))
}

fn exchange(mut input: impl Write, output: impl io::Read, quota: bool) -> io::Result<Value> {
    let mut lines = BufReader::new(output).lines();
    initialize(&mut input, &mut lines)?;

    let query = json!({
        "id": 2,
        "method": "account/read",
        "params": { "refreshToken": false }
    });
    writeln!(input, "{query}")?;
    let mut result = read_response(&mut lines, 2, ACCOUNT_FAILURE)?;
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
        result["account"]["limits"] =
            read_response(&mut lines, 3, ACCOUNT_FAILURE)?["rateLimits"].take();
    }
    Ok(result["account"].take())
}

pub(super) fn read_account(data: Option<&Path>) -> io::Result<Option<Value>> {
    query(data, false)
}

pub(crate) fn query(data: Option<&Path>, quota: bool) -> io::Result<Option<Value>> {
    let command = Provider::Codex.query_command(data)?;
    let account = serve(command, "the Codex account", move |input, output| {
        exchange(input, output, quota)
    })?;
    Ok((!account.is_null()).then_some(account))
}

/// List threads through the app server's `thread/list` request.
pub(crate) fn list_threads(
    data: &Path,
    sqlite_home: &Path,
    params: Vec<Value>,
) -> io::Result<Vec<Value>> {
    let mut command = Provider::Codex.query_command(Some(data))?;
    command.env("CODEX_SQLITE_HOME", sqlite_home);
    let results = serve(command, "Codex sessions", move |input, output| {
        thread_exchange(input, output, &params).map(Value::Array)
    })?;
    match results {
        Value::Array(results) => Ok(results),
        _ => Err(io::Error::other(THREADS_FAILURE)),
    }
}

fn thread_exchange(
    mut input: impl Write,
    output: impl io::Read,
    params: &[Value],
) -> io::Result<Vec<Value>> {
    let mut lines = BufReader::new(output).lines();
    initialize(&mut input, &mut lines)?;
    let mut results = Vec::with_capacity(params.len());
    for (id, params) in (2..).zip(params) {
        let request = json!({ "id": id, "method": "thread/list", "params": params });
        writeln!(input, "{request}")?;
        results.push(read_response(&mut lines, id, THREADS_FAILURE)?);
    }
    Ok(results)
}

fn serve(
    mut command: std::process::Command,
    subject: &'static str,
    talk: impl FnOnce(std::process::ChildStdin, std::process::ChildStdout) -> io::Result<Value>
    + Send
    + 'static,
) -> io::Result<Value> {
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
        let result = talk(input, output).map_err(|error| {
            // Broken stdout is normal in a Unix pipeline. A closed RPC pipe is a failure.
            if error.kind() == io::ErrorKind::BrokenPipe {
                io::Error::other(format!("Codex closed the pipe while reading {subject}"))
            } else {
                error
            }
        });
        let _ = tx.send(result);
    });
    let result = rx.recv_timeout(Duration::from_secs(20));
    let _ = child.kill();
    child.wait()?;
    result.map_err(|_| io::Error::other(format!("timed out waiting for {subject}")))?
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
    fn thread_list_sends_each_request_after_initializing() {
        let replies = br#"{"id":1,"result":{}}
{"method":"notice"}
{"id":2,"result":{"data":[{"id":"t1"}]}}
{"id":3,"result":{"data":[]}}
"#;
        let mut input = Vec::new();
        let params = [
            json!({ "currentAccountOnly": false, "limit": 5 }),
            json!({ "currentAccountOnly": true, "limit": 5 }),
        ];
        let results = thread_exchange(&mut input, replies.as_slice(), &params).unwrap();
        assert_eq!(results[0]["data"][0]["id"], "t1");
        assert_eq!(results[1]["data"], json!([]));
        let requests: Vec<Value> = input
            .lines()
            .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
            .collect();
        assert_eq!(requests[0]["method"], "initialize");
        assert_eq!(requests[1]["method"], "initialized");
        for (request, (id, params)) in requests[2..].iter().zip((2..).zip(&params)) {
            assert_eq!(request["id"], id);
            assert_eq!(request["method"], "thread/list");
            assert_eq!(&request["params"], params);
        }
    }

    #[test]
    fn a_rejected_thread_list_reports_a_generic_error() {
        let replies = br#"{"id":1,"result":{}}
{"id":2,"error":{"message":"private provider data"}}
"#;
        let err = thread_exchange(io::sink(), replies.as_slice(), &[json!({})]).unwrap_err();
        assert_eq!(err.to_string(), "could not list Codex sessions");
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
