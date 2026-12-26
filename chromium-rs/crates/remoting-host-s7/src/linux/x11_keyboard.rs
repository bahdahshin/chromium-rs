// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/x11_keyboard.h`. The header declares only an
//! interface. Its implementation is in an X11 file that is not in this slice,
//! so the calls are a trait for the caller to supply.

/// An interface for accessing the keyboard and changing the keyboard layout.
/// An implementation may delay a request until `flush` or `sync` is called.
pub trait X11Keyboard {
    /// Returns the key codes that are not mapped to a code point.
    fn get_unused_keycodes(&mut self) -> Vec<u32>;

    /// Simulates a key press with `keycode` and `modifiers`. The application
    /// that receives the key press decides whether or how it becomes a
    /// character.
    fn press_key(&mut self, keycode: u32, modifiers: u32);

    /// Finds a key code and modifiers that generate the character `code_point`.
    /// Returns `None` if no key code is found. The C++ leaves its out
    /// parameters unchanged in that case, so no values are returned.
    fn find_keycode(&mut self, code_point: u32) -> Option<(u32, u32)>;

    /// Changes the key mapping so that pressing `keycode` outputs the character
    /// of `code_point`. Returns true on success.
    fn change_key_mapping(&mut self, keycode: u32, code_point: u32) -> bool;

    /// Flushes all requests, without waiting for them to be processed.
    fn flush(&mut self);

    /// Flushes all requests and waits until they are processed.
    fn sync(&mut self);
}
