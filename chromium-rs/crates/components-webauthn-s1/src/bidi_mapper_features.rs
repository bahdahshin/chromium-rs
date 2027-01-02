// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bidi_mapper/features.{h,cc}`: the feature that enables
//! the BiDi mapper host.

use chromium_base::feature::Feature;

/// `bidi_mapper::features::kChromeDriverExtensionApi`, disabled by default.
pub const CHROME_DRIVER_EXTENSION_API: Feature = Feature {
    name: "ChromeDriverExtensionApi",
    enabled_by_default: false,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_by_default() {
        let feature = &CHROME_DRIVER_EXTENSION_API;
        assert!(!feature.enabled_by_default);
        assert_eq!(CHROME_DRIVER_EXTENSION_API.name, "ChromeDriverExtensionApi");
    }
}
