// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/enclave/attestation_report.h`: the AMD SEV-SNP structures of an
//! attestation report.
//!
//! The C++ structures are `__attribute__((packed))` and have the layout that
//! the AMD CPU writes. The Rust structures are `#[repr(C, packed)]` in the same
//! way, so their size and field offsets match. Because the structures are
//! packed, their fields are not referenced: read them by value, copy them out.

/// `device::enclave::TcbVersion`: the version of all the components of the
/// trusted computing base.
#[derive(Clone, Copy)]
#[repr(C, packed)]
pub struct TcbVersion {
    /// `boot_loader`: the SVN of the PSP bootloader.
    pub boot_loader: u8,
    /// `tee`: the SVN of the PSP operating system.
    pub tee: u8,
    /// `reserved`.
    pub reserved: u32,
    /// `snp`: the SVN of the SNP firmware.
    pub snp: u8,
    /// `microcode`: the lowest patch level of all the CPU cores.
    pub microcode: u8,
}

/// `device::enclave::GuestPolicy`: the policy required for a guest to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct GuestPolicy {
    /// `abi_minor`: the minimum ABI minor version.
    pub abi_minor: u8,
    /// `abi_major`: the minimum ABI major version.
    pub abi_major: u8,
    /// `flags`: the allowed settings for the guest.
    pub flags: u16,
    /// `reserved`.
    pub reserved: u32,
}

/// `device::enclave::REPORT_DATA_SIZE`: the number of bytes of custom data in
/// an attestation report.
pub const REPORT_DATA_SIZE: usize = 64;

/// `device::enclave::AttestationReportData`.
#[derive(Clone, Copy)]
#[repr(C, packed)]
pub struct AttestationReportData {
    /// `version`: the version of the report format. This is version 2.
    pub version: u32,
    /// `guest_svn`.
    pub guest_svn: u32,
    /// `policy`: the policy required by the guest VM.
    pub policy: GuestPolicy,
    /// `family_id`.
    pub family_id: [u8; 16],
    /// `image_id`.
    pub image_id: [u8; 16],
    /// `vmpl`.
    pub vmpl: u32,
    /// `signature_algo`.
    pub signature_algo: u32,
    /// `current_tcb`.
    pub current_tcb: TcbVersion,
    /// `platform_info`.
    pub platform_info: u64,
    /// `author_key_en`: the least significant bit says whether the digest of
    /// the author key is included.
    pub author_key_en: u32,
    /// `reserved1`.
    pub reserved1: u32,
    /// `report_data`: the custom data of the attestation request.
    pub report_data: [u8; REPORT_DATA_SIZE],
    /// `measurement`: the measurement of the VM memory at launch.
    pub measurement: [u8; 48],
    /// `host_data`.
    pub host_data: [u8; 32],
    /// `id_key_digest`: the SHA-384 digest of the ID public key.
    pub id_key_digest: [u8; 48],
    /// `author_key_digest`: the SHA-384 digest of the author public key, or all
    /// zeroes.
    pub author_key_digest: [u8; 48],
    /// `report_id`.
    pub report_id: [u8; 32],
    /// `report_id_ma`: the report ID of the migration agent.
    pub report_id_ma: [u8; 32],
    /// `reported_tcb`: the TCB version used for the VCEK.
    pub reported_tcb: TcbVersion,
    /// `reserved2`.
    pub reserved2: [u8; 24],
    /// `chip_id`: all zeroes if the ID is masked.
    pub chip_id: [u8; 64],
    /// `committed_tcb`.
    pub committed_tcb: TcbVersion,
    /// `current_build`.
    pub current_build: u8,
    /// `current_minor`.
    pub current_minor: u8,
    /// `current_major`.
    pub current_major: u8,
    /// `reserved3`.
    pub reserved3: u8,
    /// `committed_build`.
    pub committed_build: u8,
    /// `committed_minor`.
    pub committed_minor: u8,
    /// `committed_major`.
    pub committed_major: u8,
    /// `reserved4`.
    pub reserved4: u8,
    /// `launch_tcb`.
    pub launch_tcb: TcbVersion,
    /// `reserved5`.
    pub reserved5: [u8; 168],
}

/// `device::enclave::EcdsaSignature`: an ECDSA signature.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct EcdsaSignature {
    /// `r`: zero-extended and little-endian.
    pub r: [u8; 72],
    /// `s`: zero-extended and little-endian.
    pub s: [u8; 72],
    /// `reserved`.
    pub reserved: [u8; 368],
}

/// `device::enclave::AttestationReport`.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct AttestationReport {
    /// `data`: the data in the report.
    pub data: AttestationReportData,
    /// `signature`: the signature over the data.
    pub signature: EcdsaSignature,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn sizes_match_the_amd_layout() {
        // The sizes are the sums of the field sizes in the C++ header, which
        // has no padding because every structure is packed.
        assert_eq!(size_of::<TcbVersion>(), 8);
        assert_eq!(size_of::<GuestPolicy>(), 8);
        assert_eq!(size_of::<AttestationReportData>(), 672);
        assert_eq!(size_of::<EcdsaSignature>(), 512);
        assert_eq!(size_of::<AttestationReport>(), 1184);
    }

    #[test]
    fn report_data_offsets_match_the_amd_layout() {
        assert_eq!(offset_of!(AttestationReportData, report_data), 80);
        assert_eq!(offset_of!(AttestationReportData, launch_tcb), 496);
        assert_eq!(offset_of!(AttestationReportData, reserved5), 504);
    }
}
