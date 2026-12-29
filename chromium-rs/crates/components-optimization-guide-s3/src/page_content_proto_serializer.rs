// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/page_content_proto_serializer.{h,cc}`.

use chromium_proto::components::optimization_guide::proto::features::common_quality_data::SecurityOrigin;
use url_s3::origin::Origin;

/// `SecurityOriginSerializer`: serializes a `url::Origin` into a `SecurityOrigin`
/// proto. Handles opaque origins.
pub struct SecurityOriginSerializer;

impl SecurityOriginSerializer {
    /// `Serialize`: sets `opaque` and `value` of `proto_origin`.
    ///
    /// For an opaque origin the value is the nonce, as text. Otherwise it is the
    /// serialized origin. If the serialization is not UTF-8, the value is not
    /// set, since a proto string must be UTF-8.
    pub fn serialize(origin: &Origin, proto_origin: &mut SecurityOrigin) {
        proto_origin.opaque = Some(origin.opaque());

        if origin.opaque() {
            // url-s3 does not expose the serialization accessor of the nonce.
            // `get_nonce_for_testing` returns the same token.
            if let Some(nonce) = origin.get_nonce_for_testing() {
                proto_origin.value = Some(nonce.to_string());
            }
        } else if let Ok(value) = String::from_utf8(origin.serialize()) {
            proto_origin.value = Some(value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_tuple_origin() {
        let origin =
            Origin::create_from_normalized_tuple(b"https".to_vec(), b"a.com".to_vec(), 443);
        let mut proto_origin = SecurityOrigin::default();
        SecurityOriginSerializer::serialize(&origin, &mut proto_origin);
        assert_eq!(proto_origin.opaque, Some(false));
        assert_eq!(proto_origin.value.as_deref(), Some("https://a.com"));
    }

    #[test]
    fn serializes_opaque_origin_with_nonce() {
        let origin = Origin::new();
        let mut proto_origin = SecurityOrigin::default();
        SecurityOriginSerializer::serialize(&origin, &mut proto_origin);
        assert_eq!(proto_origin.opaque, Some(true));
        assert!(proto_origin.value.is_some_and(|value| !value.is_empty()));
    }
}
