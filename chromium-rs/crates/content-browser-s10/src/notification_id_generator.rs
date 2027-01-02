// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/notifications/notification_id_generator.{h,cc}`.
//!
//! Notification ids are byte strings, as the C++ `std::string` ids are.

use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

const NOTIFICATION_TAG_SEPARATOR: u8 = b'#';
const PERSISTENT_NOTIFICATION_PREFIX: u8 = b'p';
const NON_PERSISTENT_NOTIFICATION_PREFIX: u8 = b'n';
const NOTIFICATION_SHOWN_BY_BROWSER_FLAG: u8 = b'b';

/// Generates deterministic notification ids for Web Notifications.
///
/// The id is the same for the same origin and non-empty tag. For persistent
/// notifications the id includes the persistent notification id when the tag is
/// empty, so it is unique for the lifetime of the notification database.
///
/// Several functions of `NotificationPlatformBridge` in Chromium's Android code
/// depend on the format generated here.
#[derive(Clone, Copy, Debug, Default)]
pub struct NotificationIdGenerator;

impl NotificationIdGenerator {
    /// Returns whether `notification_id` belongs to a persistent notification.
    pub fn is_persistent_notification(notification_id: &[u8]) -> bool {
        notification_id.first() == Some(&PERSISTENT_NOTIFICATION_PREFIX)
    }

    /// Returns whether `notification_id` belongs to a non-persistent notification.
    pub fn is_non_persistent_notification(notification_id: &[u8]) -> bool {
        notification_id.first() == Some(&NON_PERSISTENT_NOTIFICATION_PREFIX)
    }

    /// Generates an id for a persistent notification from the origin, the tag,
    /// whether the browser shows it, and the persistent notification id.
    ///
    /// The id has the format `p[b]#<origin>#[1|0][<tag>|<persistent id>]`.
    ///
    /// # Panics
    ///
    /// Panics if `origin` is not valid or is not the origin of its own URL, as
    /// the C++ `CHECK`s do.
    pub fn generate_for_persistent_notification<D: UrlFunctions>(
        &self,
        deps: &D,
        origin: &GURL,
        tag: &[u8],
        is_shown_by_browser: bool,
        persistent_notification_id: i64,
    ) -> Vec<u8> {
        assert!(
            origin.is_valid(),
            "origin of a persistent notification is invalid"
        );
        assert!(
            origin == &origin.deprecated_get_origin_as_url(deps),
            "origin of a persistent notification is not an origin URL"
        );

        let mut id = vec![PERSISTENT_NOTIFICATION_PREFIX];
        if is_shown_by_browser {
            id.push(NOTIFICATION_SHOWN_BY_BROWSER_FLAG);
        }
        id.push(NOTIFICATION_TAG_SEPARATOR);
        id.extend_from_slice(origin.spec());
        id.push(NOTIFICATION_TAG_SEPARATOR);
        if tag.is_empty() {
            id.push(b'0');
            id.extend_from_slice(persistent_notification_id.to_string().as_bytes());
        } else {
            id.push(b'1');
            id.extend_from_slice(tag);
        }
        id
    }

    /// Generates an id for a non-persistent notification from the origin and the
    /// token. The id has the format `n#<origin>#<token>`.
    ///
    /// The token decides which notifications from the same origin replace each
    /// other. Notifications with the same non-empty tag should share a token, and
    /// notifications without a tag should have unique tokens.
    ///
    /// # Panics
    ///
    /// Panics if `origin` is opaque or `token` is empty, as the C++ `CHECK`s do.
    pub fn generate_for_non_persistent_notification(
        &self,
        origin: &Origin,
        token: &[u8],
    ) -> Vec<u8> {
        assert!(
            !origin.opaque(),
            "origin of a non-persistent notification is opaque"
        );
        assert!(
            !token.is_empty(),
            "token of a non-persistent notification is empty"
        );

        // The C++ formats both parts with `%s` of `c_str()`, so each part ends at
        // its first NUL byte.
        let mut id = vec![
            NON_PERSISTENT_NOTIFICATION_PREFIX,
            NOTIFICATION_TAG_SEPARATOR,
        ];
        id.extend_from_slice(c_str_part(&origin.serialize()));
        id.push(NOTIFICATION_TAG_SEPARATOR);
        id.extend_from_slice(c_str_part(token));
        id
    }
}

/// Returns the bytes before the first NUL byte, as `std::string::c_str()` does
/// when it is printed with `%s`.
fn c_str_part(bytes: &[u8]) -> &[u8] {
    match bytes.iter().position(|&b| b == 0) {
        Some(end) => &bytes[..end],
        None => bytes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PERSISTENT_NOTIFICATION_ID: i64 = 430;
    const EXAMPLE_TAG: &[u8] = b"example";

    fn deps() -> url_parse_s1::Url<'static> {
        url_parse_s1::Url::default()
    }

    fn example_origin() -> (GURL, Origin) {
        let url = url_parse_s1::gurl("https://example.com/");
        let origin = Origin::create(&deps(), &url);
        (url, origin)
    }

    fn persistent(origin: &GURL, tag: &[u8], shown: bool, id: i64) -> Vec<u8> {
        NotificationIdGenerator.generate_for_persistent_notification(
            &deps(),
            origin,
            tag,
            shown,
            id,
        )
    }

    fn non_persistent(origin: &Origin, token: &[u8]) -> Vec<u8> {
        NotificationIdGenerator.generate_for_non_persistent_notification(origin, token)
    }

    #[test]
    fn generate_for_persistent_is_deterministic() {
        let (url, _) = example_origin();
        assert_eq!(
            persistent(&url, EXAMPLE_TAG, false, PERSISTENT_NOTIFICATION_ID),
            persistent(&url, EXAMPLE_TAG, false, PERSISTENT_NOTIFICATION_ID)
        );
        assert_eq!(
            persistent(&url, b"", false, PERSISTENT_NOTIFICATION_ID),
            persistent(&url, b"", false, PERSISTENT_NOTIFICATION_ID)
        );
    }

    #[test]
    fn generate_for_persistent_different_origins() {
        let (url, _) = example_origin();
        let other = url_parse_s1::gurl("https://example2.com/");
        assert_ne!(
            persistent(&url, EXAMPLE_TAG, false, PERSISTENT_NOTIFICATION_ID),
            persistent(&other, EXAMPLE_TAG, false, PERSISTENT_NOTIFICATION_ID)
        );
    }

    #[test]
    fn generate_for_persistent_different_tags() {
        let (url, _) = example_origin();
        assert_ne!(
            persistent(&url, EXAMPLE_TAG, false, PERSISTENT_NOTIFICATION_ID),
            persistent(&url, b"example2", false, PERSISTENT_NOTIFICATION_ID)
        );
    }

    #[test]
    fn generate_for_persistent_different_ids() {
        let (url, _) = example_origin();
        assert_ne!(
            persistent(&url, b"", false, PERSISTENT_NOTIFICATION_ID),
            persistent(&url, b"", false, PERSISTENT_NOTIFICATION_ID + 1)
        );
    }

    #[test]
    fn generate_for_persistent_numeric_tag_ambiguity() {
        let (url, _) = example_origin();
        assert_ne!(
            persistent(
                &url,
                PERSISTENT_NOTIFICATION_ID.to_string().as_bytes(),
                false,
                PERSISTENT_NOTIFICATION_ID
            ),
            persistent(&url, b"", false, PERSISTENT_NOTIFICATION_ID)
        );
    }

    #[test]
    fn generate_for_persistent_origin_port_ambiguity() {
        let origin_805 = url_parse_s1::gurl("https://example.com:805");
        let origin_8051 = url_parse_s1::gurl("https://example.com:8051");
        assert_ne!(
            persistent(&origin_805, b"17", false, PERSISTENT_NOTIFICATION_ID),
            persistent(&origin_8051, b"7", false, PERSISTENT_NOTIFICATION_ID)
        );
    }

    #[test]
    fn generate_for_non_persistent_is_deterministic() {
        let (_, origin) = example_origin();
        assert_eq!(
            non_persistent(&origin, b"example-token"),
            non_persistent(&origin, b"example-token")
        );
    }

    #[test]
    fn generate_for_non_persistent_different_origins() {
        let (_, origin) = example_origin();
        let other = Origin::create(&deps(), &url_parse_s1::gurl("https://example2.com/"));
        assert_ne!(
            non_persistent(&origin, b"example-token"),
            non_persistent(&other, b"example-token")
        );
    }

    #[test]
    fn generate_for_non_persistent_different_tokens() {
        let (_, origin) = example_origin();
        assert_ne!(
            non_persistent(&origin, b"example-token"),
            non_persistent(&origin, b"other-token")
        );
    }

    #[test]
    fn generate_for_non_persistent_origin_port_ambiguity() {
        let origin_805 = Origin::create(&deps(), &url_parse_s1::gurl("https://example.com:805"));
        let origin_8051 = Origin::create(&deps(), &url_parse_s1::gurl("https://example.com:8051"));
        assert_ne!(
            non_persistent(&origin_805, b"17"),
            non_persistent(&origin_8051, b"7")
        );
    }

    #[test]
    fn detect_id_format() {
        let (url, origin) = example_origin();
        let persistent_id = persistent(&url, b"", false, PERSISTENT_NOTIFICATION_ID);
        let non_persistent_id = non_persistent(&origin, b"token");

        assert!(NotificationIdGenerator::is_persistent_notification(
            &persistent_id
        ));
        assert!(!NotificationIdGenerator::is_non_persistent_notification(
            &persistent_id
        ));
        assert!(NotificationIdGenerator::is_non_persistent_notification(
            &non_persistent_id
        ));
        assert!(!NotificationIdGenerator::is_persistent_notification(
            &non_persistent_id
        ));
    }

    #[test]
    fn shown_by_browser() {
        let (url, _) = example_origin();
        let id = persistent(&url, b"", true, PERSISTENT_NOTIFICATION_ID);

        // Browser notifications are still detected as persistent.
        assert!(NotificationIdGenerator::is_persistent_notification(&id));
        assert!(!NotificationIdGenerator::is_non_persistent_notification(
            &id
        ));

        // Browser and non-browser ids differ.
        assert_ne!(
            persistent(&url, EXAMPLE_TAG, false, PERSISTENT_NOTIFICATION_ID),
            persistent(&url, EXAMPLE_TAG, true, PERSISTENT_NOTIFICATION_ID)
        );
    }

    #[test]
    fn persistent_id_format_with_tag() {
        let (url, _) = example_origin();
        assert_eq!(
            persistent(&url, EXAMPLE_TAG, false, PERSISTENT_NOTIFICATION_ID),
            b"p#https://example.com/#1example".to_vec()
        );
    }

    #[test]
    fn non_persistent_token_ends_at_nul_byte() {
        let (_, origin) = example_origin();
        assert_eq!(
            non_persistent(&origin, b"tok\0en"),
            b"n#https://example.com#tok".to_vec()
        );
    }

    #[test]
    fn non_persistent_id_format() {
        let (_, origin) = example_origin();
        assert_eq!(
            non_persistent(&origin, b"tok"),
            b"n#https://example.com#tok".to_vec()
        );
    }
}
