// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/extensions/api/messaging/native_message_echo_host.{h,cc}`.
//!
//! A test native messaging host. It echoes the messages it receives back to the
//! caller, and it answers some special texts with an error, as the script
//! `chrome/test/data/native_messaging/native_hosts/echo.py` does. The
//! behaviour must match that script.
//!
//! The C++ `task_runner()` returns the current thread's default task runner.
//! The Rust host takes that runner in [`NativeMessageEchoHost::create`], since
//! `chromium-base` has no thread-default runner of its own.
//!
//! The C++ `browser_context` argument of `Create` is not used by the class, and
//! is not a parameter here.

use std::rc::Rc;

use chromium_base::value::{Dict, JsonOptions, Value};
use net_http_s10::native_message_host::{
    Client, NativeMessageHost, K_HOST_INPUT_OUTPUT_ERROR, K_NATIVE_HOST_EXITED,
};
use net_http_s10::SingleThreadTaskRunner;

/// `NativeMessageEchoHost::kHostName`. Must match the test's host name.
pub const HOST_NAME: &str = "com.google.chrome.test.echo";

/// `NativeMessageEchoHost::kOrigins`. Must match the test's extension ID.
pub const ORIGINS: [&str; 1] = ["chrome-extension://knldjmfmopnpolahpmmgbagdohdnhkik/"];

/// `extensions::NativeMessageEchoHost`.
pub struct NativeMessageEchoHost {
    /// Counter used to ensure message uniqueness for testing.
    message_number: i32,
    /// The client set by `start`. The C++ pointer must outlive the host.
    client: Option<Rc<dyn Client>>,
    task_runner: Rc<dyn SingleThreadTaskRunner>,
}

/// Returns true if `needle` occurs in `haystack`, as `std::string::find` does.
fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

impl NativeMessageEchoHost {
    /// `NativeMessageEchoHost::Create(browser_context)`. `task_runner` is the
    /// runner that the host reports from [`NativeMessageHost::task_runner`].
    pub fn create(task_runner: Rc<dyn SingleThreadTaskRunner>) -> Box<dyn NativeMessageHost> {
        Box::new(Self::new(task_runner))
    }

    /// `NativeMessageEchoHost()`.
    pub fn new(task_runner: Rc<dyn SingleThreadTaskRunner>) -> Self {
        Self {
            message_number: 0,
            client: None,
            task_runner,
        }
    }

    /// `client_->CloseChannel(message)`. Does nothing if `start` was not called.
    fn close_channel(&self, error_message: &str) {
        if let Some(client) = &self.client {
            client.close_channel(error_message);
        }
    }

    /// `ProcessEcho(request)`: sends back the request with its number and the
    /// caller URL.
    fn process_echo(&mut self, request: &Dict) {
        // `++message_number_` in C++ is a signed int, and wraps here.
        self.message_number = self.message_number.wrapping_add(1);
        let mut response = Dict::new();
        response.insert("id".to_owned(), Value::Int(self.message_number));
        response.insert("echo".to_owned(), Value::Dict(request.clone()));
        response.insert(
            "caller_url".to_owned(),
            Value::String(ORIGINS[0].to_owned()),
        );
        let text = Value::Dict(response).to_json();
        if let Some(client) = &self.client {
            client.post_message_from_native_host(text.as_bytes());
        }
    }

    /// `SendInvalidResponse()`: sends a malformed JSON string.
    fn send_invalid_response(&self) {
        if let Some(client) = &self.client {
            client.post_message_from_native_host(b"{");
        }
    }
}

impl NativeMessageHost for NativeMessageEchoHost {
    /// `Start(client)`.
    fn start(&mut self, client: Rc<dyn Client>) {
        self.client = Some(client);
    }

    /// `OnMessage(request_string)`.
    fn on_message(&mut self, message: &[u8]) {
        let parsed = std::str::from_utf8(message)
            .ok()
            .and_then(|text| Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS));
        let Some(request) = parsed else {
            self.close_channel(K_HOST_INPUT_OUTPUT_ERROR);
            return;
        };
        if contains_bytes(message, b"stopHostTest") {
            self.close_channel(K_NATIVE_HOST_EXITED);
        } else if contains_bytes(message, b"bigMessageTest") {
            self.close_channel(K_HOST_INPUT_OUTPUT_ERROR);
        } else if contains_bytes(message, b"sendInvalidResponse") {
            self.send_invalid_response();
        } else if let Value::Dict(dict) = &request {
            self.process_echo(dict);
        } else {
            // C++ calls `GetDict()` here, which is a CHECK that fails for a
            // value that is not a dictionary. The Rust host closes the channel
            // with the input/output error instead of stopping the process.
            self.close_channel(K_HOST_INPUT_OUTPUT_ERROR);
        }
    }

    /// `task_runner()`: the runner that the host was created with.
    fn task_runner(&self) -> Rc<dyn SingleThreadTaskRunner> {
        Rc::clone(&self.task_runner)
    }
}
