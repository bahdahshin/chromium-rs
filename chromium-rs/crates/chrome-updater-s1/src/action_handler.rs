// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/action_handler.h`.
//!
//! `update_client::ActionHandler` has no crate yet. Off Windows, which is the
//! only platform ported here, `MakeActionHandler` returns null, so no value of
//! that type exists. The empty enum below stands for the type until a crate
//! has it. The Windows `MakeActionHandler` is not ported.

use std::rc::Rc;

/// Stands for `update_client::ActionHandler`. It has no values.
pub enum ActionHandler {}

/// `MakeActionHandler` on systems other than Windows: always null.
pub fn make_action_handler() -> Option<Rc<ActionHandler>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_action_handler_off_windows() {
        assert!(make_action_handler().is_none());
    }
}
