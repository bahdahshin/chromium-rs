// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/screen_saver_inhibitor.{h,cc}`.
//!
//! Log lines go to standard error, since the crate has no `HOST_LOG` macro.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use remoting_base_s1::loggable::Loggable;
use remoting_host_s15::linux::dbus_interfaces::org_freedesktop_screen_saver::{Inhibit, UnInhibit};
use remoting_host_s4::linux::gvariant_ref::ObjectPathCStr;
use remoting_host_s9::linux::gdbus_connection_ref::{CallOptions, GDBusConnectionRef};

const SCREEN_SAVER_BUS_NAME: &str = "org.freedesktop.ScreenSaver";
const SCREEN_SAVER_OBJECT_PATH: &str = "/org/freedesktop/ScreenSaver";

/// Timeout of the `UnInhibit` call, in milliseconds.
const UNINHIBIT_TIMEOUT_MSEC: i32 = 10000;

/// State that the reply to `Inhibit` writes to. The callback holds a `Weak`
/// pointer, so a reply that arrives after the inhibitor is dropped does nothing.
struct State {
    cookie: Cell<Option<u32>>,
}

/// Inhibits the screen saver for as long as the object lives.
pub struct ScreenSaverInhibitor {
    connection: GDBusConnectionRef,
    state: Rc<State>,
}

fn object_path() -> Option<ObjectPathCStr<'static>> {
    ObjectPathCStr::try_from(SCREEN_SAVER_OBJECT_PATH).ok()
}

impl ScreenSaverInhibitor {
    /// Sends `Inhibit` with the application name "Chrome Remote Desktop".
    pub fn new(connection: GDBusConnectionRef, reason_for_inhibit: &str) -> Self {
        let state = Rc::new(State {
            cookie: Cell::new(None),
        });
        let weak: Weak<State> = Rc::downgrade(&state);
        if let Some(path) = object_path() {
            connection.call_method::<Inhibit, (String, String), (u32,)>(
                Some(SCREEN_SAVER_BUS_NAME),
                path,
                &(
                    "Chrome Remote Desktop".to_string(),
                    reason_for_inhibit.to_string(),
                ),
                Box::new(move |result| {
                    if let Some(state) = weak.upgrade() {
                        Self::on_inhibited(&state, result);
                    }
                }),
                CallOptions::default(),
            );
        } else {
            eprintln!("Failed to inhibit screen saver: invalid object path");
        }
        Self { connection, state }
    }

    fn on_inhibited(state: &State, result: Result<(u32,), Loggable>) {
        match result {
            Ok((cookie,)) => {
                state.cookie.set(Some(cookie));
                eprintln!("Screen saver inhibited. Cookie: {cookie}");
            }
            Err(error) => {
                eprintln!("Failed to inhibit screen saver: {}", error.to_log_string());
            }
        }
    }
}

impl Drop for ScreenSaverInhibitor {
    /// Sends `UnInhibit` with the cookie, if the inhibit call has replied.
    fn drop(&mut self) {
        let Some(cookie) = self.state.cookie.get() else {
            return;
        };
        let Some(path) = object_path() else {
            return;
        };
        // The reply callback keeps the connection alive, as the C++ binds
        // `connection_` to it, so the call goes through after the destruction.
        let connection = self.connection.clone();
        self.connection.call_method::<UnInhibit, (u32,), ()>(
            Some(SCREEN_SAVER_BUS_NAME),
            path,
            &(cookie,),
            Box::new(move |result: Result<(), Loggable>| {
                let _connection = connection;
                if let Err(error) = result {
                    eprintln!(
                        "Failed to uninhibit screen saver: {}",
                        error.to_log_string()
                    );
                }
            }),
            CallOptions {
                timeout_msec: UNINHIBIT_TIMEOUT_MSEC,
                ..CallOptions::default()
            },
        );
    }
}
