// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `third_party/blink/renderer/platform/bindings/origin_trial_features.h` and `.cc`.
//!
//! The C++ keeps one function pointer in a global. It is a `Mutex` here, which
//! holds the pointer or nothing, as the C++ global holds a null pointer until
//! it is set.
//!
//! `ScriptState` (the V8 state of a context) and `OriginTrialFeature` (the
//! generated `mojom::blink::OriginTrialFeature`) are in no crate. This file
//! passes them through unchanged: [`ScriptState`] is a stand-in that carries no
//! data, and [`OriginTrialFeature`] holds the enum's value.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Stand-in for `blink::ScriptState`. The installed function receives it and
/// this port does not read it.
#[derive(Debug, Default)]
pub struct ScriptState;

/// Stand-in for `mojom::blink::OriginTrialFeature`: the value of the enum,
/// which is passed through to the installed function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OriginTrialFeature(pub i32);

/// `blink::InstallPropertiesPerFeatureFuncType`.
pub type InstallPropertiesPerFeatureFuncType = fn(&mut ScriptState, OriginTrialFeature);

/// `g_install_properties_per_feature_func`: one per process, null until set.
static INSTALL_PROPERTIES_PER_FEATURE_FUNC: Mutex<Option<InstallPropertiesPerFeatureFuncType>> =
    Mutex::new(None);

/// Locks the global. A poisoned lock still holds the last pointer, which is
/// all that the global keeps, so the poison is ignored.
fn lock_func() -> MutexGuard<'static, Option<InstallPropertiesPerFeatureFuncType>> {
    INSTALL_PROPERTIES_PER_FEATURE_FUNC
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// `InstallPropertiesPerFeature`: calls the installed function.
///
/// # Panics
///
/// Panics if no function has been set.
pub fn install_properties_per_feature(script_state: &mut ScriptState, feature: OriginTrialFeature) {
    let func = *lock_func();
    match func {
        Some(func) => func(script_state, feature),
        None => panic!("InstallPropertiesPerFeature called before a function was set"),
    }
}

/// `SetInstallPropertiesPerFeatureFunc`: installs `func` and returns the
/// function it replaces, or `None` if there was none.
pub fn set_install_properties_per_feature_func(
    func: InstallPropertiesPerFeatureFuncType,
) -> Option<InstallPropertiesPerFeatureFuncType> {
    // The C++ `DCHECK(func)` is vacuous: a Rust function pointer is never null.
    lock_func().replace(func)
}
