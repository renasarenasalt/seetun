//! Talks to `seetun-live`, the resident process that plays live wallpapers.
//! One JSON line goes in and one comes out through a named pipe.

#[cfg_attr(not(any(windows, target_os = "linux")), allow(unused_imports))]
use std::io::{BufRead, BufReader, Write};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
#[cfg_attr(not(any(windows, target_os = "linux")), allow(unused_imports))]
use seetun_core::live::{self, Request, Response, Status};

/// How long to wait for a freshly started service to open its pipe.
const START_WAIT: Duration = Duration::from_secs(3);

#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
fn missing() -> anyhow::Error {
    anyhow!("seetun-live is not running, so live wallpapers cannot play")
}

/// Sends one request to a running service.
#[cfg(windows)]
fn exchange(request: &Request) -> Result<Response> {
    let pipe = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(live::PIPE_NAME)
        .map_err(|_| missing())?;
    let mut writer = &pipe;
    writer.write_all(live::encode(request).as_bytes())?;
    writer.flush()?;
    let mut line = String::new();
    BufReader::new(&pipe)
        .read_line(&mut line)
        .context("seetun-live did not answer")?;
    live::decode_response(&line)
}

/// Linux: the player listens on a Unix socket.
#[cfg(target_os = "linux")]
fn exchange(request: &Request) -> Result<Response> {
    let stream = std::os::unix::net::UnixStream::connect(live::socket_path()).map_err(|_| missing())?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut writer = &stream;
    writer.write_all(live::encode(request).as_bytes())?;
    writer.flush()?;
    let mut line = String::new();
    BufReader::new(&stream)
        .read_line(&mut line)
        .context("seetun-live did not answer")?;
    live::decode_response(&line)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn exchange(_request: &Request) -> Result<Response> {
    Err(unsupported())
}

#[cfg_attr(any(windows, target_os = "linux"), allow(dead_code))]
fn unsupported() -> anyhow::Error {
    anyhow!("Live wallpapers (seetun-live) are only available on Windows and Linux so far")
}

/// Starts `seetun-live --headless` from the folder of this program.
fn start() -> Result<()> {
    let exe = std::env::current_exe()?;
    let name = if cfg!(windows) {
        "seetun-live.exe"
    } else {
        "seetun-live"
    };
    let service = exe.with_file_name(name);
    if !service.exists() {
        bail!("seetun-live was not found next to Seetun ({})", service.display());
    }
    let mut command = std::process::Command::new(service);
    command.arg("--headless");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window, and not tied to this process.
        command.creation_flags(0x0800_0000 | 0x0000_0008);
    }
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    command.spawn().context("seetun-live could not be started")?;
    Ok(())
}

/// Sends a request, starting the service first when it is not running.
pub fn send(request: &Request) -> Result<Response> {
    if cfg!(not(any(windows, target_os = "linux"))) {
        return Err(unsupported());
    }
    match exchange(request) {
        Ok(response) => return unwrap(response),
        Err(_) => start()?,
    }
    let begun = Instant::now();
    loop {
        match exchange(request) {
            Ok(response) => return unwrap(response),
            Err(error) if begun.elapsed() > START_WAIT => return Err(error),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// Like `send`, but never starts the service. For screens that only look.
pub fn peek(request: &Request) -> Result<Response> {
    unwrap(exchange(request)?)
}

fn unwrap(response: Response) -> Result<Response> {
    match response {
        Response::Error { message } => bail!(message),
        other => Ok(other),
    }
}

/// The state of the service, without starting it. `None` when it is not running.
pub fn status() -> Option<Status> {
    match peek(&Request::Status) {
        Ok(Response::Status(status)) => Some(status),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_reports_missing_service_clearly() {
        let error = missing().to_string();
        assert!(error.contains("seetun-live"), "{error}");
        #[cfg(not(windows))]
        assert!(peek(&Request::Status).unwrap_err().to_string().contains("seetun-live"));
    }

    #[test]
    fn request_lines_use_core_encoding() {
        let line = live::encode(&Request::SetFps { fps: 30 });
        assert!(line.ends_with('\n'));
        assert_eq!(live::decode_request(&line).unwrap(), Request::SetFps { fps: 30 });
    }

    #[test]
    fn service_errors_become_errors() {
        let error = unwrap(Response::Error {
            message: "Windows cannot play this video".into(),
        })
        .unwrap_err();
        assert!(error.to_string().contains("cannot play"));
    }
}
