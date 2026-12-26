// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The receiver of input events. Ports `remoting/protocol/input_stub.h`.

use chromium_proto::remoting::proto::event::{KeyEvent, MouseEvent, TextEvent, TouchEvent};

pub trait InputStub {
    /// Implementations must never assume the presence of any field of `event`,
    /// nor assume that its contents are valid.
    fn inject_key_event(&mut self, event: &KeyEvent);
    fn inject_text_event(&mut self, event: &TextEvent);
    fn inject_mouse_event(&mut self, event: &MouseEvent);
    fn inject_touch_event(&mut self, event: &TouchEvent);
}
