// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The receiver of cursor shapes and positions. Ports
//! `remoting/protocol/cursor_shape_stub.h`.

use chromium_proto::remoting::proto::control::{CursorShapeInfo, HostCursorPosition};

pub trait CursorShapeStub {
    fn set_cursor_shape(&mut self, cursor_shape: &CursorShapeInfo);
    fn set_host_cursor_position(&mut self, position: &HostCursorPosition);
}
