// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/pairing_registry_delegate.{h,cc}`.
//!
//! `CreatePairingRegistryDelegate()` is missing. On Linux it is defined in
//! `pairing_registry_delegate_linux.cc`, which no crate has. Its result is the
//! `delegate` argument of [`create_pairing_registry`].

use std::rc::Rc;

use remoting_protocol_s1::pairing_registry::{Delegate, PairingRegistry, SingleThreadTaskRunner};

/// `CreatePairingRegistry`: a new pairing registry that uses `delegate`, or
/// `None` if there is no delegate, which means the platform does not support
/// pairing.
///
/// `task_runner` runs the delegate's methods asynchronously. The C++ takes the
/// caller's task runner from the current default, which has no equivalent here,
/// so it is `caller_task_runner`. The C++ registry also takes its clock and
/// random source from the platform, so they are arguments here.
pub fn create_pairing_registry(
    task_runner: Rc<dyn SingleThreadTaskRunner>,
    caller_task_runner: Rc<dyn SingleThreadTaskRunner>,
    clock: Rc<dyn chromium_base::time::Clock>,
    random: Rc<dyn third_party_api::crypto::SecureRandom>,
    delegate: Option<Box<dyn Delegate>>,
) -> Option<PairingRegistry> {
    delegate.map(|delegate| {
        PairingRegistry::new(caller_task_runner, task_runner, clock, random, delegate)
    })
}
