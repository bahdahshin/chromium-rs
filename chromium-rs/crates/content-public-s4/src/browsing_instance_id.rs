// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/browsing_instance_id.h`.

use crate::id_type::IdType32;

/// The tag that `BrowsingInstanceId` uses. It is never a value, as in C++,
/// where the template argument is an incomplete class.
pub struct BrowsingInstanceIdTag;

/// `content::BrowsingInstanceId`: a unique ID of a BrowsingInstance (a group
/// of related browsing contexts). It is public, though BrowsingInstance itself
/// is only used inside //content.
pub type BrowsingInstanceId = IdType32<BrowsingInstanceIdTag>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browsing_instance_id_is_null_by_default() {
        let id = BrowsingInstanceId::default();
        assert!(id.is_null());
        assert_eq!(
            BrowsingInstanceId::from_unsafe_value(4),
            BrowsingInstanceId::from_unsafe_value(4)
        );
    }
}
