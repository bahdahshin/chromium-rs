// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/cdm_factory_daemon/chromeos_cdm_context.h`.
//!
//! The header has only the interface: `ChromeOsCdmContext`, the ChromeOS CDM
//! Factory Daemon extensions to `media::CdmContext`. The C++ file has no `.cc`.
//!
//! `media-base-s10` has a marker trait of the same name, which its
//! `CdmContext::get_chrome_os_cdm_context` returns. This trait is the full
//! interface. The `mojo::PlatformHandle` of the secure buffer is passed as an
//! `OwnedFd`, which is the only part of it that the caller uses. It is `None`
//! when the handle is invalid, as the C++ callback then gets an invalid handle.

use std::os::fd::OwnedFd;

use media_base_s10::cdm_context::CdmContextRef;
use media_base_s10::decryptor::DecryptorStatus;
use media_base_s5::decrypt_config::DecryptConfig;
use ui_gfx_s1::geometry::size::Size;

/// `ChromeOsCdmContext::GetHwKeyDataCB`.
pub type GetHwKeyDataCb = Box<dyn FnOnce(DecryptorStatus, Vec<u8>)>;
/// `ChromeOsCdmContext::GetHwConfigDataCB`.
pub type GetHwConfigDataCb = Box<dyn FnOnce(bool, Vec<u8>)>;
/// `ChromeOsCdmContext::GetScreenResolutionsCB`.
pub type GetScreenResolutionsCb = Box<dyn FnOnce(Vec<Size>)>;
/// `ChromeOsCdmContext::AllocateSecureBufferCB`.
pub type AllocateSecureBufferCb = Box<dyn FnOnce(Option<OwnedFd>)>;
/// `ChromeOsCdmContext::ParseEncryptedSliceHeaderCB`.
pub type ParseEncryptedSliceHeaderCb = Box<dyn FnOnce(bool, Vec<u8>)>;

/// `chromeos::ChromeOsCdmContext`: the CDM Factory Daemon specific extensions
/// to `CdmContext`.
pub trait ChromeOsCdmContext {
    /// Gets the HW specific key information for the key in `decrypt_config`,
    /// and returns it through `callback`. `decrypt_config` may be absent, as
    /// the C++ pointer may be null.
    fn get_hw_key_data(
        &self,
        decrypt_config: Option<&DecryptConfig>,
        hw_identifier: &[u8],
        callback: GetHwKeyDataCb,
    );

    /// Gets the hardware specific configuration data from the daemon, which is
    /// used to set up decrypt and decode in the GPU.
    fn get_hw_config_data(&self, callback: GetHwConfigDataCb);

    /// Gets the screen resolutions from the browser process, so that the decode
    /// target size can be optimized.
    fn get_screen_resolutions(&self, callback: GetScreenResolutionsCb);

    /// Gets a `CdmContextRef` linked with the associated CDM, which keeps it
    /// alive.
    fn get_cdm_context_ref(&self) -> Box<dyn CdmContextRef>;

    /// True when the CDM comes from ARC.
    fn using_arc_cdm(&self) -> bool;

    /// True when the CDM is a remote CDM in another process or operating
    /// system. Then some processing, such as transcryption, is already done on
    /// the data.
    fn is_remote_cdm(&self) -> bool;

    /// Allocates a secure buffer, the target of decryption on ARM Trust Zone
    /// implementations.
    fn allocate_secure_buffer(&self, size: u32, callback: AllocateSecureBufferCb);

    /// Parses the H264 slice header in the secure buffer that `secure_handle`
    /// refers to, at `offset` bytes into the data. The SPS and PPS data that
    /// it needs is in `stream_data`. The callback gets the slice header.
    fn parse_encrypted_slice_header(
        &self,
        secure_handle: u64,
        offset: u32,
        stream_data: &[u8],
        callback: ParseEncryptedSliceHeaderCb,
    );
}
