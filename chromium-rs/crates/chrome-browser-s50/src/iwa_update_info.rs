// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/model/iwa_update_info.cc`.

use components_payments_s1::update_channel::UpdateChannel;
use url_s2::gurl::GURL;

/// C++ `web_app::IwaUpdateInfo`. Copy, move and destruction are the Rust
/// defaults.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IwaUpdateInfo {
    pub update_manifest_url: GURL,
    pub update_channel: Option<UpdateChannel>,
}

impl IwaUpdateInfo {
    /// C++ `IwaUpdateInfo::IwaUpdateInfo(GURL, std::optional<UpdateChannel>)`.
    pub fn new(update_manifest_url: GURL, update_channel: Option<UpdateChannel>) -> Self {
        Self {
            update_manifest_url,
            update_channel,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    #[test]
    fn new_keeps_url_and_channel() {
        let url = gurl("https://a.com/update.json");
        let channel = UpdateChannel::create(b"beta");
        let info = IwaUpdateInfo::new(url.clone(), channel.clone());
        assert_eq!(info.update_manifest_url, url);
        assert_eq!(info.update_channel, channel);
    }

    #[test]
    fn equality_compares_both_fields() {
        let url = gurl("https://a.com/update.json");
        let a = IwaUpdateInfo::new(url.clone(), None);
        let b = IwaUpdateInfo::new(url.clone(), UpdateChannel::create(b"beta"));
        assert_eq!(a.clone(), a);
        assert_ne!(a, b);
    }
}
