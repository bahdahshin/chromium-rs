// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/web_contents_capability_type.h`.

/// `content::WebContentsCapabilityType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WebContentsCapabilityType {
    kUSB,
    kBluetoothConnected,
    kBluetoothScanning,
    kHID,
    kSerial,
    kGeolocation,
}
