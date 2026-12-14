use crate::provider::Provider;
use serde_json::Value;
use std::ffi::OsString;
use std::io::{self, Read};
use std::path::Path;
use std::process::Stdio;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

pub(super) fn login(
    data: &Path,
    method: crate::accounts::SignIn,
    options: &[OsString],
) -> io::Result<()> {
    let env: &[(&str, &str)] = match method {
        crate::accounts::SignIn::Browser => &[],
        crate::accounts::SignIn::Link => &[("BROWSER", "true")],
    };
    let mut args = vec![OsString::from("auth"), OsString::from("login")];
    if options.is_empty() {
        args.push("--claudeai".into());
    } else {
        args.extend_from_slice(options);
    }
    Provider::Claude.authenticate(data, "login", &args, env)
}

pub(super) fn read_account(data: Option<&Path>) -> io::Result<Option<Value>> {
    let mut command = Provider::Claude.query_command(data)?;
    let mut child = command
        .args(["auth", "status", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("could not query Claude login status: {e}"),
            )
        })?;
    let stdout = child.stdout.take().expect("piped stdout");
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = stdout.take(1024 * 1024).read_to_end(&mut bytes);
        let _ = tx.send(result.map(|_| bytes));
    });
    // Drain stdout concurrently so a full pipe cannot block process exit.
    let deadline = Instant::now() + Duration::from_secs(20);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            child.wait()?;
            return Err(io::Error::other("Claude status timed out"));
        }
        thread::sleep(Duration::from_millis(10));
    };
    let bytes = rx
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .map_err(|_| io::Error::other("could not read Claude status"))??;
    let info: Value = serde_json::from_slice(&bytes).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid JSON from Claude auth status",
        )
    })?;
    if info["loggedIn"] == false {
        return Ok(None);
    }
    if !status.success() || info["loggedIn"] != true || info["authMethod"] != "claude.ai" {
        return Err(io::Error::other(
            "could not confirm the Claude subscription login",
        ));
    }
    Ok(Some(info))
}
