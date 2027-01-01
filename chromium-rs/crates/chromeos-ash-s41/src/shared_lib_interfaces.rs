// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/ime/public/cpp/shared_lib/interfaces.h`.
//!
//! These are the interfaces between the IME service and the IME shared library.
//! The C++ classes are abstract interfaces with pure virtual methods, which are
//! traits here. The `extern "C"` entry points of the library are not declared
//! in Rust: they are the typed function pointers of
//! `ime_shared_library_wrapper`.
//!
//! The `Unused` methods are vtable slots that the C++ keeps for ABI
//! compatibility. They are obsolete, so the Rust defaults panic if they are
//! called, as `NOTREACHED` would.

/// `ash::ime::SimpleDownloadStatusCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimpleDownloadStatusCode {
    /// `SIMPLE_DOWNLOAD_STATUS_OK`: the download succeeded.
    Ok = 0,
    /// `SIMPLE_DOWNLOAD_STATUS_INVALID_ARGUMENT`: the URL or the path is invalid.
    InvalidArgument = -1,
    /// `SIMPLE_DOWNLOAD_STATUS_ABORTED`: Chrome disconnected from the IME service.
    Aborted = -2,
}

/// `SimpleDownloadCallbackV2`: the status, the URL and the file path.
pub type SimpleDownloadCallbackV2 = fn(SimpleDownloadStatusCode, &[u8], &[u8]);

/// `ImeSequencedTask`: a function of a sequenced task.
pub type ImeSequencedTask = fn(i32);

/// `ChromeLoggerFunc`: a logger function of Chrome, with the severity and the
/// message.
pub type ChromeLoggerFunc = fn(i32, &[u8]);

/// `C_SerializedProto`: a buffer of serialized protobuf data. The buffer is owned
/// by whoever made it, as the C struct says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CSerializedProto<'a> {
    /// `buffer`.
    pub buffer: &'a [u8],
}

/// `ImeCrosPlatform`: the platform-specific data and operations that the IME
/// shared library uses. It is owned by the IME service container.
pub trait ImeCrosPlatform {
    /// `Unused1`: obsolete, and must not be used. Kept for ABI vtable
    /// compatibility. Panics if called.
    fn unused1(&self) {
        panic!("ImeCrosPlatform::Unused1 is obsolete and must not be called");
    }

    /// `Unused2`: obsolete, and must not be used. Panics if called.
    fn unused2(&self) {
        panic!("ImeCrosPlatform::Unused2 is obsolete and must not be called");
    }

    /// `Unused3`: obsolete, and must not be used. Panics if called.
    fn unused3(&self) {
        panic!("ImeCrosPlatform::Unused3 is obsolete and must not be called");
    }

    /// `Unused4`: obsolete, and must not be used. Returns a null pointer in the
    /// C++ headers' ABI; here it panics if called.
    fn unused4(&self) -> usize {
        panic!("ImeCrosPlatform::Unused4 is obsolete and must not be called");
    }

    /// `GetImeBundleDir`: the read-only local IME bundle directory. Empty if
    /// unavailable.
    fn get_ime_bundle_dir(&self) -> &[u8];

    /// `GetImeUserHomeDir`: the IME directory in the home directory of the
    /// active user. Empty if unavailable.
    fn get_ime_user_home_dir(&self) -> &[u8];

    /// `RunInMainSequence`: runs `task` with `task_id` in the sequence that
    /// created the remote.
    fn run_in_main_sequence(&self, task: ImeSequencedTask, task_id: i32);

    /// `IsFeatureEnabled`: whether a CrOS experimental feature is enabled.
    fn is_feature_enabled(&self, feature_name: &[u8]) -> bool;

    /// `SimpleDownloadToFileV2`: starts a download. Each call is for a single
    /// request.
    fn simple_download_to_file_v2(
        &self,
        url: &[u8],
        file_path: &[u8],
        callback: SimpleDownloadCallbackV2,
    ) -> i32;

    /// `GetFieldTrialParamValueByFeature`: the string value of a feature's param,
    /// or empty.
    fn get_field_trial_param_value_by_feature(
        &self,
        feature_name: &[u8],
        param_name: &[u8],
    ) -> Vec<u8>;

    /// `GetMojoSystemThunks2`: the address of the `MojoSystemThunks2` struct,
    /// which is defined by the Mojo C API outside this tree. The shared library
    /// uses it for its own Mojo environment. It is an address, not a reference,
    /// because the struct has a stable C layout.
    fn get_mojo_system_thunks2(&self) -> usize;
}

/// `ImeClientDelegate`: sends messages to the connected IME client from an IME
/// engine.
pub trait ImeClientDelegate {
    /// `Unused1`: obsolete, and must not be used. Panics if called.
    fn unused1(&self) {
        panic!("ImeClientDelegate::Unused1 is obsolete and must not be called");
    }

    /// `Process`: processes response data from the IME shared library. The data
    /// is invalidated by the engine soon after this call.
    fn process(&self, data: &[u8]);

    /// `Destroy`: destroys the instance, as the bound engine is destroyed.
    fn destroy(&self);
}
