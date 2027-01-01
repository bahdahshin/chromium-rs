// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The calls that the emulated smart card classes make to
//! `SmartCardEmulationManager`, as a trait.
//!
//! The class itself is in `content/browser/smart_card/emulation/` and has no
//! Rust port yet, so the emulated classes take it as this trait. Each method
//! takes the callback that the C++ passes.

use chromium_base::time::TimeDelta;

use crate::smart_card_mojom::{
    Callback, SmartCardConnectResult, SmartCardCreateContextResult, SmartCardDataResult,
    SmartCardListReadersResult, SmartCardResult, SmartCardStatusChangeResult,
    SmartCardStatusResult, SmartCardTransactionResult, SmartCardTypes,
};

/// `SmartCardEmulationManager`: the methods that the emulated contexts and
/// connections call.
pub trait SmartCardEmulationManager<T: SmartCardTypes> {
    /// `OnCreateContext`.
    fn on_create_context(&self, callback: Callback<SmartCardCreateContextResult<T>>);
    /// `OnReleaseContext`.
    fn on_release_context(&self, id: u32, callback: Callback<SmartCardResult>);
    /// `OnListReaders`.
    fn on_list_readers(&self, id: u32, callback: Callback<SmartCardListReadersResult>);
    /// `OnConnect`.
    fn on_connect(
        &self,
        id: u32,
        reader: String,
        share_mode: T::ShareMode,
        preferred_protocols: T::Protocols,
        callback: Callback<SmartCardConnectResult<T>>,
    );
    /// `OnGetStatusChange`.
    fn on_get_status_change(
        &self,
        id: u32,
        timeout: TimeDelta,
        reader_states: Vec<T::ReaderStateIn>,
        callback: Callback<SmartCardStatusChangeResult<T>>,
    );
    /// `OnCancel`.
    fn on_cancel(&self, id: u32, callback: Callback<SmartCardResult>);
    /// `OnDisconnect`.
    fn on_disconnect(
        &self,
        handle: u32,
        disposition: T::Disposition,
        callback: Callback<SmartCardResult>,
    );
    /// `OnTransmit`.
    fn on_transmit(
        &self,
        handle: u32,
        protocol: T::Protocol,
        data: Vec<u8>,
        callback: Callback<SmartCardDataResult>,
    );
    /// `OnControl`.
    fn on_control(
        &self,
        handle: u32,
        control_code: u32,
        data: Vec<u8>,
        callback: Callback<SmartCardDataResult>,
    );
    /// `OnGetAttrib`.
    fn on_get_attrib(&self, handle: u32, id: u32, callback: Callback<SmartCardDataResult>);
    /// `OnSetAttrib`.
    fn on_set_attrib(
        &self,
        handle: u32,
        id: u32,
        data: Vec<u8>,
        callback: Callback<SmartCardResult>,
    );
    /// `OnStatus`.
    fn on_status(&self, handle: u32, callback: Callback<SmartCardStatusResult<T>>);
    /// `OnBeginTransaction`.
    fn on_begin_transaction(&self, handle: u32, callback: Callback<SmartCardTransactionResult<T>>);
}
