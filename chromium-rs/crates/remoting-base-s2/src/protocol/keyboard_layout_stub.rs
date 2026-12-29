// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The receiver of keyboard layouts. Ports `remoting/protocol/keyboard_layout_stub.h`.

use chromium_proto::remoting::proto::control::KeyboardLayout;

pub trait KeyboardLayoutStub {
    fn set_keyboard_layout(&mut self, keyboard_layout: &KeyboardLayout);
}
