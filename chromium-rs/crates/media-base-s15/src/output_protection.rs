// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/cdm/output_protection.h`: the interface for querying and
//! enabling the protection of the output links of a device.

/// `OutputProtection::LinkTypes`: the connected output link types returned by
/// `query_status`. The values match `cdm::OutputLinkTypes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum LinkTypes {
    None = 0,
    Unknown = 1,
    Internal = 2,
    Vga = 4,
    Hdmi = 8,
    Dvi = 16,
    DisplayPort = 32,
    Network = 64,
}

/// `OutputProtection::ProtectionType`: the protection methods for
/// `enable_protection` and `query_status`. The values match
/// `cdm::OutputProtectionMethods`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum ProtectionType {
    None = 0,
    Hdcp = 1,
}

/// `OutputProtection`: queries and sets the protection of the output links.
pub trait OutputProtection {
    /// Queries the link and protection status. Clients query it periodically,
    /// to detect changes. `callback` is called with:
    /// - `success`: whether the query succeeded. If it is false, `link_mask`
    ///   and `protection_mask` are to be ignored.
    /// - `link_mask`: the connected output links, as a bit mask of
    ///   [`LinkTypes`] values.
    /// - `protection_mask`: the enabled protections, as a bit mask of
    ///   [`ProtectionType`] values.
    fn query_status(&mut self, callback: Box<dyn FnOnce(bool, u32, u32)>);

    /// Sets the desired protection methods. `desired_protection_mask` is a bit
    /// mask of [`ProtectionType`] values. `callback` is called when the request
    /// has been made. Clients call `query_status` to check that the protection
    /// was applied. Protections are disabled when no instance wants them.
    /// `callback` is called with `success`: true when the request was made,
    /// which may be before the protection is applied. When it is false, there
    /// is no need to call `query_status`.
    fn enable_protection(&mut self, desired_protection_mask: u32, callback: Box<dyn FnOnce(bool)>);
}
