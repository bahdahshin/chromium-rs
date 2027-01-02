// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/register_support_host_request.h`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use crypto_s2::keypair::KeyLibrary;
use remoting_base_s1::errors::ErrorCode;
use remoting_base_s1::rsa_key_pair::RsaKeyPair;
use remoting_host_s12::signal_strategy::SignalStrategy;
use sandbox_linux_s1::chromeos_enterprise_params::ChromeOsEnterpriseParams;

/// `RegisterSupportHostRequest::RegisterCallback`. The first argument is the
/// new session ID received from the bot, the second is the time until that ID
/// expires, and the third is the error code (`ErrorCode::Ok` on success).
pub type RegisterCallback = Box<dyn FnOnce(&str, TimeDelta, ErrorCode)>;

/// `RegisterSupportHostRequest`: requests a support ID for the host.
///
/// The signal strategy is shared with the caller (`Rc<RefCell<S>>`), as the C++
/// raw pointer is shared.
pub trait RegisterSupportHostRequest<S: SignalStrategy, L: KeyLibrary> {
    /// `StartRequest`: starts the request. `callback` runs once, with the
    /// result.
    fn start_request(
        &mut self,
        signal_strategy: Rc<RefCell<S>>,
        key_pair: Rc<RsaKeyPair<L>>,
        authorized_helper: &str,
        params: Option<ChromeOsEnterpriseParams>,
        callback: RegisterCallback,
    );
}
