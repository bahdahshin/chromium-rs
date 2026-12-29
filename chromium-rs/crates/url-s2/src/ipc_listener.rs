// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ipc/ipc_listener.cc`: the debugging name of an IPC listener. The listener
//! trait itself is in the `url-s1` crate.

use url_s1::ipc_listener::Listener;

/// `IPC::Listener::ToDebugString`: a name that says what kind of listener this
/// is. The C++ method is virtual, so a listener that wants another name
/// implements this trait with its own method.
pub trait ListenerDebugString: Listener {
    /// The debugging name. The default is `IPC::Listener`.
    fn to_debug_string(&self) -> String {
        String::from("IPC::Listener")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Plain;
    impl Listener for Plain {}
    impl ListenerDebugString for Plain {}

    struct Named;
    impl Listener for Named {}
    impl ListenerDebugString for Named {
        fn to_debug_string(&self) -> String {
            String::from("Named")
        }
    }

    #[test]
    fn default_name_is_the_listener_name() {
        assert_eq!(Plain.to_debug_string(), "IPC::Listener");
        assert_eq!(Named.to_debug_string(), "Named");
    }
}
