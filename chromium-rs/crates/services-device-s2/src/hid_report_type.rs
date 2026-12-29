// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/public/cpp/hid/hid_report_type.h`.

/// `device::HidReportType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HidReportType {
    /// Input reports are sent from the device to the host, initiated by the
    /// device.
    Input,
    /// Output reports are sent from the host to the device, initiated by the
    /// host.
    Output,
    /// Feature reports are sent in either direction, initiated by the host.
    Feature,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_keep_the_declaration_order() {
        assert!(HidReportType::Input < HidReportType::Output);
        assert!(HidReportType::Output < HidReportType::Feature);
    }
}
