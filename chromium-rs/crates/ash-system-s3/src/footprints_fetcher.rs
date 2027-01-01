// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/quick_pair/repository/fast_pair/footprints_fetcher.h`.
//!
//! The Footprints messages are `nearby::fastpair` protos, which are not in
//! `chromium-proto`. The caller supplies them as associated types.

/// Called with the devices of the user, or `None` if the request failed.
pub type UserReadDevicesCallback<R> = Box<dyn FnOnce(Option<R>)>;

/// Called with whether the device was added.
pub type AddDeviceCallback = Box<dyn FnOnce(bool)>;

/// Called with whether the device was deleted.
pub type DeleteDeviceCallback = Box<dyn FnOnce(bool)>;

/// Fetches and changes the devices that the user has in Footprints.
pub trait FootprintsFetcher {
    /// `nearby::fastpair::UserReadDevicesResponse`.
    type UserReadDevicesResponse;
    /// `nearby::fastpair::FastPairInfo`.
    type FastPairInfo;

    fn get_user_devices(
        &mut self,
        callback: UserReadDevicesCallback<Self::UserReadDevicesResponse>,
    );

    fn add_user_fast_pair_info(&mut self, info: Self::FastPairInfo, callback: AddDeviceCallback);

    fn delete_user_device(&mut self, hex_account_key: &str, callback: DeleteDeviceCallback);
}
