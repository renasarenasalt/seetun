//! The named pipe that Seetun talks to: one JSON line in, one JSON line out.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::io::FromRawHandle;
use std::sync::mpsc::channel;
use std::time::Duration;

use seetun_core::live::{decode_request, encode, Response, PIPE_NAME};
use windows::core::{HRESULT, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};

use crate::tray::{push, Job};

pub fn start() {
    std::thread::spawn(serve);
}

fn serve() {
    let name = HSTRING::from(PIPE_NAME);
    loop {
        let handle = unsafe {
            CreateNamedPipeW(
                PCWSTR(name.as_ptr()),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                64 * 1024,
                64 * 1024,
                0,
                None,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            std::thread::sleep(Duration::from_secs(1));
            continue;
        }
        let connected = unsafe {
            match ConnectNamedPipe(handle, None) {
                Ok(()) => true,
                Err(error) => error.code() == HRESULT::from_win32(ERROR_PIPE_CONNECTED.0),
            }
        };
        if !connected {
            unsafe {
                let _ = CloseHandle(handle);
            }
            continue;
        }
        let raw = handle.0 as isize;
        std::thread::spawn(move || {
            // SAFETY: the handle is ours and nothing else closes it.
            let file = unsafe { File::from_raw_handle(raw as *mut _) };
            talk(file);
        });
    }
}

fn talk(file: File) {
    let Ok(copy) = file.try_clone() else { return };
    let mut reader = BufReader::new(copy);
    let mut writer = file;
    loop {
        let mut line = String::new();
        match reader.by_ref().take(1 << 20).read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let response = match decode_request(&line) {
            Ok(request) => {
                let (reply, answer) = channel();
                push(Job {
                    request,
                    reply: Some(reply),
                });
                answer
                    .recv_timeout(Duration::from_secs(30))
                    .unwrap_or_else(|_| Response::Error {
                        message: "the player did not answer in time".into(),
                    })
            }
            Err(error) => Response::Error {
                message: format!("{error:#}"),
            },
        };
        if writer.write_all(encode(&response).as_bytes()).is_err() {
            return;
        }
    }
}
