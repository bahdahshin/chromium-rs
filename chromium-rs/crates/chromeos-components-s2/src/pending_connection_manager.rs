// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/mojo_bootstrap/pending_connection_manager.h`
//! and `.cc`.
//!
//! The C++ keeps one manager per service in process-wide statics. Here each
//! thread has its own pair of managers, so callbacks, which are not `Send`,
//! stay on the thread that registered them.

use std::cell::RefCell;
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use std::os::fd::OwnedFd;
use std::rc::Rc;

use chromium_base::token::UnguessableToken;

/// `base::ScopedFD`. `None` stands for an invalid (empty) descriptor.
pub type ScopedFd = Option<OwnedFd>;

/// `PendingConnectionManager::OpenIpcChannelCallback`.
pub type OpenIpcChannelCallback = Box<dyn FnOnce(ScopedFd)>;

thread_local! {
    static DRIVE_FS_MANAGER: Rc<PendingConnectionManager> =
        Rc::new(PendingConnectionManager::new());
    static SMB_FS_MANAGER: Rc<PendingConnectionManager> =
        Rc::new(PendingConnectionManager::new());
}

/// Maps a token string to the callback waiting for its file descriptor.
#[derive(Default)]
pub struct PendingConnectionManager {
    open_ipc_channel_callbacks: RefCell<BTreeMap<String, OpenIpcChannelCallback>>,
}

impl PendingConnectionManager {
    /// Returns the PendingConnectionManager for DriveFS, for this thread.
    pub fn get_for_drive_fs() -> Rc<PendingConnectionManager> {
        DRIVE_FS_MANAGER.with(Rc::clone)
    }

    /// Returns the PendingConnectionManager for SmbFs, for this thread.
    pub fn get_for_smb_fs() -> Rc<PendingConnectionManager> {
        SMB_FS_MANAGER.with(Rc::clone)
    }

    /// The C++ constructor is private; the singletons and tests use it.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Responds to a file descriptor request for `token` with `fd`. `token`
    /// is the `UnguessableToken::ToString()` representation of the token
    /// passed to [`Self::expect_open_ipc_channel`].
    ///
    /// Returns `false` if no callback is waiting for `token`; `fd` is then
    /// dropped.
    pub fn open_ipc_channel(&self, token: &str, fd: ScopedFd) -> bool {
        // Take the callback out and end the borrow before running it: the
        // callback may call back into this manager.
        let callback = self.open_ipc_channel_callbacks.borrow_mut().remove(token);
        match callback {
            Some(callback) => {
                callback(fd);
                true
            }
            None => false,
        }
    }

    /// Registers `handler` to run when a file descriptor is received for
    /// `token`. If a callback for `token` is already registered, the C++
    /// `emplace` keeps the old one, and `handler` is dropped.
    pub fn expect_open_ipc_channel(
        &self,
        token: UnguessableToken,
        handler: OpenIpcChannelCallback,
    ) {
        let rejected = {
            let mut callbacks = self.open_ipc_channel_callbacks.borrow_mut();
            match callbacks.entry(token.to_string()) {
                Entry::Vacant(entry) => {
                    entry.insert(handler);
                    None
                }
                Entry::Occupied(_) => Some(handler),
            }
        };
        // Dropping a callback can run code, so do it outside the borrow.
        drop(rejected);
    }

    /// Cancels the pending callback for `token`.
    pub fn cancel_expected_open_ipc_channel(&self, token: UnguessableToken) {
        let removed = self
            .open_ipc_channel_callbacks
            .borrow_mut()
            .remove(&token.to_string());
        debug_assert!(removed.is_some(), "no callback was expected for token");
        // Dropped after the borrow ends, as the callback may run code.
        drop(removed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn counting_callback(calls: &Rc<Cell<i32>>) -> OpenIpcChannelCallback {
        let calls = Rc::clone(calls);
        Box::new(move |_fd: ScopedFd| calls.set(calls.get() + 1))
    }

    #[test]
    fn basic() {
        let connection_manager = PendingConnectionManager::new();
        let token = UnguessableToken::create(&chromium_base::token::SystemRandom);
        let callback_calls = Rc::new(Cell::new(0));
        connection_manager.expect_open_ipc_channel(token, counting_callback(&callback_calls));
        assert!(connection_manager.open_ipc_channel(&token.to_string(), None));
        assert!(!connection_manager.open_ipc_channel(&token.to_string(), None));
        assert_eq!(1, callback_calls.get());
    }

    #[test]
    fn cancel() {
        let connection_manager = PendingConnectionManager::new();
        let token = UnguessableToken::create(&chromium_base::token::SystemRandom);
        let callback_calls = Rc::new(Cell::new(0));
        connection_manager.expect_open_ipc_channel(token, counting_callback(&callback_calls));
        connection_manager.cancel_expected_open_ipc_channel(token);
        assert!(!connection_manager.open_ipc_channel(&token.to_string(), None));
        assert_eq!(0, callback_calls.get());
    }

    #[test]
    fn unexpected_connection() {
        let connection_manager = PendingConnectionManager::new();
        assert!(!connection_manager.open_ipc_channel("invalid", None));
    }

    #[test]
    fn service_instances_are_isolated() {
        let drivefs = PendingConnectionManager::get_for_drive_fs();
        let smbfs = PendingConnectionManager::get_for_smb_fs();
        assert!(!Rc::ptr_eq(&drivefs, &smbfs));

        let token = UnguessableToken::create(&chromium_base::token::SystemRandom);
        let callback_calls = Rc::new(Cell::new(0));
        drivefs.expect_open_ipc_channel(token, counting_callback(&callback_calls));
        assert!(!smbfs.open_ipc_channel(&token.to_string(), None));
        assert_eq!(0, callback_calls.get());
        assert!(drivefs.open_ipc_channel(&token.to_string(), None));
        assert_eq!(1, callback_calls.get());
    }

    #[test]
    fn duplicate_expectation_keeps_the_first_callback() {
        let connection_manager = PendingConnectionManager::new();
        let token = UnguessableToken::create(&chromium_base::token::SystemRandom);
        let first = Rc::new(Cell::new(0));
        let second = Rc::new(Cell::new(0));
        connection_manager.expect_open_ipc_channel(token, counting_callback(&first));
        connection_manager.expect_open_ipc_channel(token, counting_callback(&second));
        assert!(connection_manager.open_ipc_channel(&token.to_string(), None));
        assert_eq!(1, first.get());
        assert_eq!(0, second.get());
    }
}
