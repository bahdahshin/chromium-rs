// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_feature_status_getter.{h,cc}`.
//!
//! As in [`crate::cryptauth_device_syncer`], the implementation finishes the
//! attempt through a shared handle. `cryptauthv2::RequestContext` is not in any
//! crate, so it is an associated type of [`CryptAuthFeatureStatusGetterImpl`].

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromeos_ash_s36::cryptauth_device_sync_result::ResultCode;
use chromeos_ash_s4::software_feature::SoftwareFeature;
use chromeos_ash_s4::software_feature_state::SoftwareFeatureState;
use chromium_base::time::Time;

/// `CryptAuthFeatureStatusGetter::SoftwareFeatureStateMap`.
pub type SoftwareFeatureStateMap = BTreeMap<SoftwareFeature, SoftwareFeatureState>;

/// `CryptAuthFeatureStatusGetter::DeviceSoftwareFeatureInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceSoftwareFeatureInfo {
    /// A map from `SoftwareFeature` to `SoftwareFeatureState`.
    pub feature_state_map: SoftwareFeatureStateMap,
    /// The last time any feature state was modified in CryptAuth.
    pub last_modified_time: Time,
}

impl DeviceSoftwareFeatureInfo {
    /// `DeviceSoftwareFeatureInfo(feature_state_map, last_modified_time)`.
    pub fn new(feature_state_map: SoftwareFeatureStateMap, last_modified_time: Time) -> Self {
        Self {
            feature_state_map,
            last_modified_time,
        }
    }
}

/// `CryptAuthFeatureStatusGetter::IdToDeviceSoftwareFeatureInfoMap`. Like a
/// `base::flat_map`, it is sorted by the device ID.
pub type IdToDeviceSoftwareFeatureInfoMap = BTreeMap<String, DeviceSoftwareFeatureInfo>;

/// `GetFeatureStatusesAttemptFinishedCallback`.
pub type GetFeatureStatusesAttemptFinishedCallback =
    Box<dyn FnOnce(&IdToDeviceSoftwareFeatureInfoMap, ResultCode)>;

/// The state of one feature status request, as the base class holds it.
pub struct CryptAuthFeatureStatusGetterState {
    callback: Option<GetFeatureStatusesAttemptFinishedCallback>,
    was_get_feature_statuses_called: bool,
}

/// The shared handle of the state. A subclass keeps it to finish the attempt.
pub type CryptAuthFeatureStatusGetterHandle = Rc<RefCell<CryptAuthFeatureStatusGetterState>>;

/// The pure virtual part of `CryptAuthFeatureStatusGetter`.
pub trait CryptAuthFeatureStatusGetterImpl {
    /// `cryptauthv2::RequestContext`.
    type RequestContext;

    /// Retrieves the feature statuses for `device_ids` with CryptAuth's
    /// BatchGetFeatureStatuses API, and finishes the attempt through `getter`.
    fn on_attempt_started(
        &mut self,
        getter: CryptAuthFeatureStatusGetterHandle,
        request_context: &Self::RequestContext,
        device_ids: &BTreeSet<String>,
    );
}

/// `CryptAuthFeatureStatusGetter::CryptAuthFeatureStatusGetter()`.
pub fn new_getter_state() -> CryptAuthFeatureStatusGetterHandle {
    Rc::new(RefCell::new(CryptAuthFeatureStatusGetterState {
        callback: None,
        was_get_feature_statuses_called: false,
    }))
}

/// `GetFeatureStatuses()`. It can be called only once per state.
///
/// # Panics
///
/// Debug builds panic when it is called twice, as the C++ `DCHECK` does.
pub fn get_feature_statuses<I: CryptAuthFeatureStatusGetterImpl>(
    getter: &CryptAuthFeatureStatusGetterHandle,
    imp: &mut I,
    request_context: &I::RequestContext,
    device_ids: &BTreeSet<String>,
    callback: GetFeatureStatusesAttemptFinishedCallback,
) {
    {
        let mut state = getter.borrow_mut();
        // Enforce that GetFeatureStatuses() can only be called once.
        debug_assert!(!state.was_get_feature_statuses_called);
        state.was_get_feature_statuses_called = true;
        state.callback = Some(callback);
    }
    // The borrow ends before the implementation runs, since it may call back.
    imp.on_attempt_started(Rc::clone(getter), request_context, device_ids);
}

/// `OnAttemptFinished()`: runs the callback with the results. No borrow is held
/// while it runs.
pub fn on_attempt_finished(
    getter: &CryptAuthFeatureStatusGetterHandle,
    id_to_device_software_feature_info_map: &IdToDeviceSoftwareFeatureInfoMap,
    device_sync_result_code: ResultCode,
) {
    let callback = getter.borrow_mut().callback.take();
    debug_assert!(callback.is_some());
    if let Some(callback) = callback {
        callback(
            id_to_device_software_feature_info_map,
            device_sync_result_code,
        );
    }
}
