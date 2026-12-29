// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/terminal_session.h`: the interface of a terminal
//! session, and the static functions of the class, which are implemented for
//! each operating system in other files.
//!
//! The C++ header includes `terminal_session_manager.h`, which has no port in
//! any crate yet. Only the three callback types that `TerminalSession::Create`
//! takes are declared here, from that header. They are the types of the
//! `TerminalSessionManager` members, and they will move to the port of that
//! header.

use std::rc::Rc;

use remoting_host_s6::terminal_error::TerminalError;

/// `TerminalSession::StartCallback`: `base::OnceCallback` of a
/// `base::expected<void, TerminalError>`.
pub type StartCallback = Box<dyn FnOnce(Result<(), TerminalError>)>;

/// `TerminalSessionManager::OutputCallback`: called with the terminal ID and
/// the output data. The output of a terminal is bytes.
pub type OutputCallback = Rc<dyn Fn(i32, &[u8])>;

/// `TerminalSessionManager::ExitCallback`: called with the terminal ID.
pub type ExitCallback = Rc<dyn Fn(i32)>;

/// `TerminalSessionManager::ProcessInfoCallback`: called with the terminal ID,
/// whether the terminal is active, and the process name.
pub type ProcessInfoCallback = Rc<dyn Fn(i32, bool, &[u8])>;

/// `TerminalSession`: a terminal that runs a process, which other code controls
/// through these methods.
pub trait TerminalSession {
    /// Starts the terminal session. `callback` is run once the session has
    /// started, or with an error describing why it could not be started. It may
    /// be run synchronously. If the session fails to start, the exit callback is
    /// not run. On success, `callback` is run before any output is delivered. If
    /// the session is destroyed, detached or terminated before it has started,
    /// `callback` is not run.
    fn start(&mut self, callback: StartCallback);

    /// Writes terminal input.
    fn write(&mut self, data: &[u8]);

    /// Resizes the window (rows and columns).
    fn resize(&mut self, width: u32, height: u32);

    /// Terminates the matching subprocess and destroys the descriptors.
    fn terminate(&mut self);

    /// Detaches from the terminal session without destroying the underlying
    /// persistent session.
    fn detach(&mut self);
}

/// The static functions of `TerminalSession`. Each system implements them in
/// its own file, so they are the methods of this trait, and a caller passes the
/// implementation. The C++ `Create()` returns `nullptr` on an unsupported
/// platform, which is `None` here.
pub trait TerminalSessionPlatform {
    /// `TerminalSession::IsSupported()`: whether terminal sessions are
    /// supported on the current platform.
    fn is_supported(&self) -> bool;

    /// `TerminalSession::Create()`: constructs an OS-specific session. Returns
    /// `None` on an unsupported platform.
    fn create(
        &self,
        output_cb: OutputCallback,
        exit_cb: ExitCallback,
        process_info_cb: ProcessInfoCallback,
        id: i32,
    ) -> Option<Box<dyn TerminalSession>>;

    /// `TerminalSession::GetPersistentTerminalIds()`: the IDs of all persistent
    /// terminal sessions. The C++ must be called on a thread that allows
    /// blocking.
    fn get_persistent_terminal_ids(&self) -> Vec<i32>;
}
