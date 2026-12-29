// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/metafile_agent.h` and `printing/metafile_agent.cc`.
//!
//! The C++ keeps one process-wide user agent string. Here the string is kept
//! per thread, as the rules of this port require, so `get_agent` returns a copy
//! instead of a reference.

use std::cell::RefCell;

thread_local! {
    /// `GetAgentImpl()`: the user agent string of this thread.
    static AGENT: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Runs `f` with the user agent string of this thread.
fn get_agent_impl<R>(f: impl FnOnce(&mut String) -> R) -> R {
    AGENT.with(|agent| f(&mut agent.borrow_mut()))
}

/// `SetAgent`: sets the user agent string.
pub fn set_agent(user_agent: &str) {
    get_agent_impl(|agent| {
        agent.clear();
        agent.push_str(user_agent);
    });
}

/// `GetAgent`: returns a copy of the user agent string.
pub fn get_agent() -> String {
    get_agent_impl(|agent| agent.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_and_get() {
        assert_eq!(get_agent(), "");
        set_agent("Agent/1.0");
        assert_eq!(get_agent(), "Agent/1.0");
        set_agent("Other");
        assert_eq!(get_agent(), "Other");
    }
}
