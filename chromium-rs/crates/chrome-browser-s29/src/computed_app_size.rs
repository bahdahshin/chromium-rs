// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/commands/computed_app_size.{h,cc}`.

use url_s3::origin::Origin;

/// `ComputedAppSizeWithOrigin`: the size of an app and its data, and the
/// origin that the data belongs to, if any.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComputedAppSizeWithOrigin {
    app_size_in_bytes: u64,
    data_size_in_bytes: u64,
    origin: Option<Origin>,
}

impl ComputedAppSizeWithOrigin {
    /// `ComputedAppSizeWithOrigin(app_size, data_size, origin)`.
    ///
    /// # Panics
    ///
    /// Panics if `origin` is set and is the empty origin (`CHECK`).
    pub fn new(app_size_in_bytes: u64, data_size_in_bytes: u64, origin: Option<Origin>) -> Self {
        assert!(
            origin
                .as_ref()
                .is_none_or(|origin| *origin != Origin::default()),
            "the origin must not be empty"
        );
        Self {
            app_size_in_bytes,
            data_size_in_bytes,
            origin,
        }
    }

    /// `app_size_in_bytes()`.
    pub fn app_size_in_bytes(&self) -> u64 {
        self.app_size_in_bytes
    }

    /// `data_size_in_bytes()`.
    pub fn data_size_in_bytes(&self) -> u64 {
        self.data_size_in_bytes
    }

    /// `origin()`.
    pub fn origin(&self) -> Option<&Origin> {
        self.origin.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_empty() {
        let size = ComputedAppSizeWithOrigin::default();
        assert_eq!(size.app_size_in_bytes(), 0);
        assert_eq!(size.data_size_in_bytes(), 0);
        assert_eq!(size.origin(), None);
    }

    #[test]
    fn sizes_and_no_origin() {
        let size = ComputedAppSizeWithOrigin::new(10, 20, None);
        assert_eq!(size.app_size_in_bytes(), 10);
        assert_eq!(size.data_size_in_bytes(), 20);
        assert_eq!(size.origin(), None);
        assert_eq!(size.clone(), size);
    }

    #[test]
    fn origin_is_kept() {
        let origin =
            Origin::create_from_normalized_tuple(b"https".to_vec(), b"example.com".to_vec(), 443);
        let size = ComputedAppSizeWithOrigin::new(1, 2, Some(origin.clone()));
        assert_eq!(size.origin(), Some(&origin));
    }
}
