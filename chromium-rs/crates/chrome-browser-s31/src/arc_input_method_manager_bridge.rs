// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/input_method_manager/arc_input_method_manager_bridge.h`.
//!
//! The header has no `.cc` in this slice. It is ported as the interface only.
//! The mojom types (`InputMethodManagerHost`, `InputMethodManagerInstance`,
//! `InputConnection`, `TextInputState`) are not in `chromium-mojom`. They are
//! associated types here, so that the caller supplies them.

/// `ArcInputMethodManagerBridge`: sends the mojo calls to ARC, and gets the
/// state changes and calls from ARC through a [`Delegate`].
pub trait ArcInputMethodManagerBridge {
    /// `mojom::InputConnection` pending remote, as passed to `SendFocus`.
    type InputConnection;
    /// `mojom::TextInputStatePtr`.
    type TextInputState;
    /// `mojom::InputMethodManagerInstance::EnableImeCallback`.
    type EnableImeCallback;
    /// `mojom::InputMethodManagerInstance::SwitchImeToCallback`.
    type SwitchImeToCallback;

    /// `SendEnableIme`.
    fn send_enable_ime(&mut self, ime_id: &str, enable: bool, callback: Self::EnableImeCallback);

    /// `SendSwitchImeTo`.
    fn send_switch_ime_to(&mut self, ime_id: &str, callback: Self::SwitchImeToCallback);

    /// `SendFocus`.
    fn send_focus(&mut self, connection: Self::InputConnection, state: Self::TextInputState);

    /// `SendUpdateTextInputState`.
    fn send_update_text_input_state(&mut self, state: Self::TextInputState);

    /// `SendShowVirtualKeyboard`.
    fn send_show_virtual_keyboard(&mut self);

    /// `SendHideVirtualKeyboard`.
    fn send_hide_virtual_keyboard(&mut self);
}

/// `ArcInputMethodManagerBridge::Delegate`: receives the mojo calls from ARC,
/// and the connection state changes. The host methods of the mojom interface
/// `InputMethodManagerHost` are not in `chromium-mojom`, so they are not part of
/// this trait.
pub trait ArcInputMethodManagerBridgeDelegate {
    /// `OnConnectionClosed`: the mojo connection state changed to closed.
    fn on_connection_closed(&mut self);
}
