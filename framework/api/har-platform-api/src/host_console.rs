/*
 * Copyright (C) 2026 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::io::AsRawFd;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Represents extensible message types to be published to the host console.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "message_type")]
pub enum HostConsoleMessage {
    /// Message to update window Z-order for touch input handover.
    TouchInput {
        /// The display ID.
        display_id: u32,
        /// The QNX window name.
        window_name: String,
        /// The touch input state ("active" or "inactive").
        touch_input: String,
    },
}

impl HostConsoleMessage {
    /// Formats the message into a key-value event string.
    ///
    /// Note: Manual formatting is used here because the host console protocol
    /// expects a specific comma-separated key-value format (`key=value,key=value\n`)
    /// that is not standard JSON. We keep the `Serialize`/`Deserialize` derives
    /// on the struct for potential other standard serialization uses (e.g. IPC or logging).
    pub fn to_event_string(&self) -> String {
        match self {
            HostConsoleMessage::TouchInput { display_id, window_name, touch_input } => {
                format!(
                    "message_type=touch_input,display_id={},window_name={},touch_input={}\n",
                    display_id, window_name, touch_input
                )
            }
        }
    }
}

/// Response received from the host console.
#[derive(Clone, Debug, PartialEq)]
pub enum HostConsoleResponse {
    /// The host processed the event successfully.
    Success,
    /// The host failed to process the event.
    Failure,
}

/// Client to handle communication with the host console.
#[derive(Clone, Debug)]
pub struct HostConsoleClient {
    target_path: String,
    file: Arc<Mutex<Option<File>>>,
}

impl HostConsoleClient {
    /// Creates a new host console client.
    pub fn new(target_path: String) -> Self {
        Self { target_path, file: Arc::new(Mutex::new(None)) }
    }

    /// Sends a message to the host console and waits for a response with a timeout.
    pub fn send_message(
        &self,
        message: HostConsoleMessage,
        timeout: Duration,
    ) -> Result<HostConsoleResponse, String> {
        let event_str = message.to_event_string();
        log::info!("Publishing to host console ({}): {}", self.target_path, event_str.trim());

        let mut file_guard = self.file.lock().unwrap();
        if file_guard.is_none() {
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .open(&self.target_path)
                .map_err(|e| format!("Failed to open host console: {:?}", e))?;

            // Set non-blocking mode to allow safe timeouts
            set_nonblocking(file.as_raw_fd(), true)?;

            *file_guard = Some(file);
        }
        let file = file_guard.as_mut().unwrap();

        file.write_all(event_str.as_bytes())
            .map_err(|e| format!("Failed to write to host console: {:?}", e))?;
        file.flush().map_err(|e| format!("Failed to flush host console: {:?}", e))?;

        // Read response with timeout
        let resp = read_line_timeout(file, timeout)?;

        if resp.trim().eq_ignore_ascii_case("success") {
            Ok(HostConsoleResponse::Success)
        } else {
            log::warn!("Host console responded with: {}", resp);
            Ok(HostConsoleResponse::Failure)
        }
    }
}

fn set_nonblocking(fd: libc::c_int, nonblocking: bool) -> Result<(), String> {
    // SAFETY: The file descriptor `fd` is guaranteed to be valid as it is owned by the `File`
    // instance which remains open for the lifetime of this operation. The flags used are
    // standard system constants and do not cause undefined behavior.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 {
        return Err(format!("fcntl F_GETFL failed: {}", std::io::Error::last_os_error()));
    }
    let new_flags = if nonblocking { flags | libc::O_NONBLOCK } else { flags & !libc::O_NONBLOCK };
    // SAFETY: Same as above.
    let res = unsafe { libc::fcntl(fd, libc::F_SETFL, new_flags) };
    if res < 0 {
        return Err(format!("fcntl F_SETFL failed: {}", std::io::Error::last_os_error()));
    }
    Ok(())
}

fn read_line_timeout(file: &mut File, timeout: Duration) -> Result<String, String> {
    let fd = file.as_raw_fd();
    let mut line = Vec::new();
    let start = Instant::now();

    loop {
        let elapsed = start.elapsed();
        if elapsed >= timeout {
            return Err("Timeout waiting for response".to_string());
        }
        let remaining = timeout - elapsed;

        let mut poll_fds = [libc::pollfd { fd, events: libc::POLLIN, revents: 0 }];

        let timeout_ms = remaining.as_millis() as libc::c_int;

        // SAFETY: libc::poll is safe when passed a valid pointer to a pollfd array and correct size.
        let ret = unsafe {
            libc::poll(poll_fds.as_mut_ptr(), poll_fds.len() as libc::nfds_t, timeout_ms)
        };

        if ret < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(format!("Poll failed: {}", err));
        } else if ret == 0 {
            return Err("Timeout waiting for response".to_string());
        }

        let revents = poll_fds[0].revents;
        if revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
            return Err("Poll detected error on host console connection".to_string());
        }
        if revents & libc::POLLIN != 0 {
            let mut buf = [0u8; 1];
            match file.read(&mut buf) {
                Ok(0) => return Err("EOF waiting for response".to_string()),
                Ok(1) => {
                    let byte = buf[0];
                    if byte == b'\n' {
                        break;
                    }
                    line.push(byte);
                }
                Ok(_) => unreachable!(),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    continue;
                }
                Err(e) => return Err(format!("Read failed: {:?}", e)),
            }
        }
    }

    String::from_utf8(line).map_err(|e| format!("Invalid UTF-8 response: {:?}", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn test_to_event_string() {
        let msg = HostConsoleMessage::TouchInput {
            display_id: 2,
            window_name: "sdv_media_main_display".to_string(),
            touch_input: "active".to_string(),
        };
        assert_eq!(
            msg.to_event_string(),
            "message_type=touch_input,display_id=2,window_name=sdv_media_main_display,touch_input=active\n"
        );
    }

    #[test]
    fn test_send_message_success() {
        let temp_dir = std::env::temp_dir();
        let temp_file_path = temp_dir.join("test_host_console_success");
        let _ = std::fs::remove_file(&temp_file_path);

        let msg = HostConsoleMessage::TouchInput {
            display_id: 2,
            window_name: "win".to_string(),
            touch_input: "active".to_string(),
        };
        let event_str = msg.to_event_string();

        {
            let mut f = OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .open(&temp_file_path)
                .unwrap();
            let padding = " ".repeat(event_str.len());
            f.write_all(padding.as_bytes()).unwrap();
            f.write_all(b"SUCCESS\n").unwrap();
        }

        let client = HostConsoleClient::new(temp_file_path.to_str().unwrap().to_string());
        let res = client.send_message(msg, Duration::from_secs(2));
        assert_eq!(res, Ok(HostConsoleResponse::Success));

        let _ = std::fs::remove_file(&temp_file_path);
    }

    #[test]
    fn test_send_message_failure() {
        let temp_dir = std::env::temp_dir();
        let temp_file_path = temp_dir.join("test_host_console_failure");
        let _ = std::fs::remove_file(&temp_file_path);

        let msg = HostConsoleMessage::TouchInput {
            display_id: 2,
            window_name: "win".to_string(),
            touch_input: "active".to_string(),
        };
        let event_str = msg.to_event_string();

        {
            let mut f = OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .open(&temp_file_path)
                .unwrap();
            let padding = " ".repeat(event_str.len());
            f.write_all(padding.as_bytes()).unwrap();
            f.write_all(b"FAILURE\n").unwrap();
        }

        let client = HostConsoleClient::new(temp_file_path.to_str().unwrap().to_string());
        let res = client.send_message(msg, Duration::from_secs(2));
        assert_eq!(res, Ok(HostConsoleResponse::Failure));

        let _ = std::fs::remove_file(&temp_file_path);
    }
}
