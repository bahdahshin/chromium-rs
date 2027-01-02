// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/notifications/notification_mojom_traits.h`
//! and `third_party/blink/common/notifications/notification_mojom_traits.cc`:
//! how a `blink::PlatformNotificationData` and a `blink::NotificationResources`
//! are sent as `blink::mojom::NotificationData` and
//! `blink::mojom::NotificationResources`.
//!
//! The `StructTraits` of C++ are functions here. The getters of the header are
//! the `pub fn`s that take the value and return the field, in the same order.
//! The data view is the generated struct of `chromium-mojom`, which the `Read`
//! takes by value. The `Read` functions return the result of the C++ `Read`.
//!
//! The URL fields of the mojom struct are read with `GURL::from_bytes`, with
//! the [`UrlFunctions`] that the caller gives. The URL mojom traits are not in
//! another crate.

use ash_webui_s3::bitmap_skbitmap_mojom_traits::bitmap_n32_from_mojom;
use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::skia::public::mojom::bitmap::BitmapN32;
use chromium_mojom::third_party::blink::public::mojom::notifications::notification::{
    NotificationAction, NotificationData, NotificationData_kMaximumActions,
    NotificationData_kMaximumDeveloperDataSize, NotificationDirection,
    NotificationResources as NotificationResourcesMojom, NotificationScenario,
};
use third_party_api::skia::Bitmap;
use third_party_blink_s8::platform_notification_data::PlatformNotificationData;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

use crate::notification_resources::NotificationResources;

/// The longest vibration pattern that a notification may have.
const MAXIMUM_VIBRATION_PATTERN_LENGTH: usize = 99;

/// The longest duration of one vibration, in milliseconds (10 seconds).
const MAXIMUM_VIBRATION_DURATION_MS: i32 = 10000;

/// `ValidateVibrationPattern`: at most 99 entries, each from 0 to 10000 ms.
fn validate_vibration_pattern(vibration_pattern: &[i32]) -> bool {
    if vibration_pattern.len() > MAXIMUM_VIBRATION_PATTERN_LENGTH {
        return false;
    }
    vibration_pattern
        .iter()
        .all(|&duration| (0..=MAXIMUM_VIBRATION_DURATION_MS).contains(&duration))
}

/// `ValidateActions`: at most `kMaximumActions` actions.
fn validate_actions(actions: &[NotificationAction]) -> bool {
    actions.len() as u64 <= NotificationData_kMaximumActions
}

/// `ValidateData`: at most `kMaximumDeveloperDataSize` bytes.
fn validate_data(data: &[u8]) -> bool {
    data.len() as u64 <= NotificationData_kMaximumDeveloperDataSize
}

/// `base::Time::FromMillisecondsSinceUnixEpoch(double)`: a NaN gives the null
/// time, and any other value gives the Unix epoch plus the milliseconds. The
/// microseconds are truncated, as `TimeDelta::FromDouble` does.
fn time_from_unix_millis(milliseconds_since_unix_epoch: f64) -> Time {
    if milliseconds_since_unix_epoch.is_nan() {
        return Time::default();
    }
    Time::UNIX_EPOCH + TimeDelta::from_micros((milliseconds_since_unix_epoch * 1000.0) as i64)
}

/// `Time::InMillisecondsFSinceUnixEpoch()`.
fn time_in_unix_millis(time: Time) -> f64 {
    (time - Time::UNIX_EPOCH).in_micros() as f64 / 1000.0
}

// Getters of `StructTraits<NotificationDataDataView, PlatformNotificationData>`.

/// `title`.
pub fn title(data: &PlatformNotificationData) -> &str {
    &data.title
}

/// `direction`.
pub fn direction(data: &PlatformNotificationData) -> NotificationDirection {
    data.direction
}

/// `lang`.
pub fn lang(data: &PlatformNotificationData) -> &str {
    &data.lang
}

/// `body`.
pub fn body(data: &PlatformNotificationData) -> &str {
    &data.body
}

/// `tag`.
pub fn tag(data: &PlatformNotificationData) -> &str {
    &data.tag
}

/// `image`.
pub fn image(data: &PlatformNotificationData) -> &GURL {
    &data.image
}

/// `icon`.
pub fn icon(data: &PlatformNotificationData) -> &GURL {
    &data.icon
}

/// `badge`.
pub fn badge(data: &PlatformNotificationData) -> &GURL {
    &data.badge
}

/// `vibration_pattern`.
pub fn vibration_pattern(data: &PlatformNotificationData) -> &[i32] {
    &data.vibration_pattern
}

/// `timestamp`: the milliseconds since the Unix epoch.
pub fn timestamp(data: &PlatformNotificationData) -> f64 {
    time_in_unix_millis(data.timestamp)
}

/// `renotify`.
pub fn renotify(data: &PlatformNotificationData) -> bool {
    data.renotify
}

/// `silent`.
pub fn silent(data: &PlatformNotificationData) -> bool {
    data.silent
}

/// `require_interaction`.
pub fn require_interaction(data: &PlatformNotificationData) -> bool {
    data.require_interaction
}

/// `data`: the developer data as bytes.
pub fn data(data: &PlatformNotificationData) -> &[u8] {
    &data.data
}

/// `actions`.
pub fn actions(data: &PlatformNotificationData) -> &[NotificationAction] {
    &data.actions
}

/// `show_trigger_timestamp`.
pub fn show_trigger_timestamp(data: &PlatformNotificationData) -> Option<Time> {
    data.show_trigger_timestamp
}

/// `scenario`.
pub fn scenario(data: &PlatformNotificationData) -> NotificationScenario {
    data.scenario
}

/// `StructTraits<NotificationDataDataView, PlatformNotificationData>::Read`.
///
/// The fields are written into `out` one by one, then the three validations
/// decide the result. As in C++, `out` keeps the fields when the result is
/// false. A null `lang`, `vibration_pattern` or `data` is empty, and the
/// `data` is read as the bytes of the mojom value.
pub fn read_notification_data<D: UrlFunctions>(
    deps: &D,
    notification_data: NotificationData,
    out: &mut PlatformNotificationData,
) -> bool {
    out.title = notification_data.title;
    out.direction = notification_data.direction;
    out.lang = notification_data.lang.unwrap_or_default();
    out.body = notification_data.body;
    out.tag = notification_data.tag;
    out.image = GURL::from_bytes(deps, notification_data.image.url.as_bytes());
    out.icon = GURL::from_bytes(deps, notification_data.icon.url.as_bytes());
    out.badge = GURL::from_bytes(deps, notification_data.badge.url.as_bytes());
    out.vibration_pattern = notification_data.vibration_pattern.unwrap_or_default();
    out.actions = notification_data.actions.unwrap_or_default();
    out.data = notification_data.data.unwrap_or_default();
    out.show_trigger_timestamp = notification_data.show_trigger_timestamp;
    out.scenario = notification_data.scenario;

    out.timestamp = time_from_unix_millis(notification_data.timestamp);
    out.renotify = notification_data.renotify;
    out.silent = notification_data.silent;
    out.require_interaction = notification_data.require_interaction;

    validate_vibration_pattern(&out.vibration_pattern)
        && validate_actions(&out.actions)
        && validate_data(&out.data)
}

// Getters of `StructTraits<NotificationResourcesDataView, NotificationResources>`.

/// `image`.
pub fn resources_image(resources: &NotificationResources) -> &Bitmap {
    &resources.image
}

/// `icon`: the `notification_icon`.
pub fn resources_icon(resources: &NotificationResources) -> &Bitmap {
    &resources.notification_icon
}

/// `badge`.
pub fn resources_badge(resources: &NotificationResources) -> &Bitmap {
    &resources.badge
}

/// `action_icons`.
pub fn resources_action_icons(resources: &NotificationResources) -> &[Bitmap] {
    &resources.action_icons
}

/// Reads one nullable bitmap. A null bitmap is the empty bitmap. Returns false
/// where the C++ `ReadX` returns false, which is when the bitmap is not valid.
fn read_bitmap(data: Option<BitmapN32>, out: &mut Bitmap) -> bool {
    match data {
        None => {
            *out = Bitmap::default();
            true
        }
        Some(bitmap) => match bitmap_n32_from_mojom(&bitmap) {
            Some(read) => {
                *out = read;
                true
            }
            None => false,
        },
    }
}

/// `StructTraits<NotificationResourcesDataView, NotificationResources>::Read`.
///
/// The four reads run in the order of the C++ `&&`, and stop at the first one
/// that fails.
pub fn read_notification_resources(
    input: NotificationResourcesMojom,
    out: &mut NotificationResources,
) -> bool {
    if !read_bitmap(input.image, &mut out.image) {
        return false;
    }
    if !read_bitmap(input.icon, &mut out.notification_icon) {
        return false;
    }
    if !read_bitmap(input.badge, &mut out.badge) {
        return false;
    }
    // A null list of action icons is an empty list.
    let action_icons = input.action_icons.unwrap_or_default();
    out.action_icons.clear();
    for icon in action_icons {
        let mut bitmap = Bitmap::default();
        if !read_bitmap(icon, &mut bitmap) {
            return false;
        }
        out.action_icons.push(bitmap);
    }
    true
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use ash_webui_s3::bitmap_skbitmap_mojom_traits::bitmap_n32_to_mojom;
    use chromium_mojom::third_party::blink::public::mojom::notifications::notification::NotificationActionType;
    use third_party_api::skia::ImageInfo;
    use url_parse_s1::Url as UrlDeps;

    /// `gfx::test::CreateBitmap(width, height, color)`: an N32 bitmap filled
    /// with one colour, given in the byte order of N32 (BGRA).
    fn create_bitmap(width: i32, height: i32, bgra: [u8; 4]) -> Bitmap {
        let mut bitmap = Bitmap::new(ImageInfo::n32_premul(width, height)).unwrap();
        for pixel in bitmap.pixels_mut().chunks_exact_mut(4) {
            pixel.copy_from_slice(&bgra);
        }
        bitmap
    }

    /// `ImagesShareDimensionsAndColor`: the size, and the colour of (0, 0).
    fn images_share_dimensions_and_color(lhs: &Bitmap, rhs: &Bitmap) -> bool {
        lhs.width() == rhs.width()
            && lhs.height() == rhs.height()
            && lhs.pixel(0, 0) == rhs.pixel(0, 0)
    }

    fn deps() -> UrlDeps<'static> {
        UrlDeps::default()
    }

    fn url_to_mojom(url: &GURL) -> chromium_mojom::url::mojom::url::Url {
        chromium_mojom::url::mojom::url::Url {
            url: String::from_utf8_lossy(url.spec()).into_owned(),
        }
    }

    /// Writes the fields of `data` as the mojom struct, which is the form that
    /// `mojo::test::SerializeAndDeserialize` gives to the `Read`.
    fn serialize(data: &PlatformNotificationData) -> NotificationData {
        NotificationData {
            title: title(data).to_string(),
            direction: direction(data),
            lang: Some(lang(data).to_string()),
            body: body(data).to_string(),
            tag: tag(data).to_string(),
            image: url_to_mojom(image(data)),
            icon: url_to_mojom(icon(data)),
            badge: url_to_mojom(badge(data)),
            vibration_pattern: Some(vibration_pattern(data).to_vec()),
            timestamp: timestamp(data),
            renotify: renotify(data),
            silent: silent(data),
            require_interaction: require_interaction(data),
            data: Some(self::data(data).to_vec()),
            actions: Some(actions(data).to_vec()),
            show_trigger_timestamp: show_trigger_timestamp(data),
            scenario: scenario(data),
        }
    }

    fn serialize_resources(resources: &NotificationResources) -> NotificationResourcesMojom {
        let to_mojom = |bitmap: &Bitmap| -> Option<BitmapN32> { Some(bitmap_n32_to_mojom(bitmap)) };
        NotificationResourcesMojom {
            image: to_mojom(resources_image(resources)),
            icon: to_mojom(resources_icon(resources)),
            badge: to_mojom(resources_badge(resources)),
            action_icons: Some(
                resources_action_icons(resources)
                    .iter()
                    .map(to_mojom)
                    .collect(),
            ),
        }
    }

    #[test]
    fn notification_data_roundtrip() {
        let mut notification_data = PlatformNotificationData::default();
        notification_data.title = "Title of my notification".to_string();
        notification_data.direction = NotificationDirection::AUTO;
        notification_data.lang = "test-lang".to_string();
        notification_data.body = "Notification body.".to_string();
        notification_data.tag = "notification-tag".to_string();
        notification_data.image = GURL::from_bytes(&deps(), b"https://example.com/image.png");
        notification_data.icon = GURL::from_bytes(&deps(), b"https://example.com/icon.png");
        notification_data.badge = GURL::from_bytes(&deps(), b"https://example.com/badge.png");

        notification_data.vibration_pattern = vec![500, 100, 30];

        notification_data.timestamp = time_from_unix_millis(1513966159000.);
        notification_data.renotify = true;
        notification_data.silent = true;
        notification_data.require_interaction = true;
        // The C++ test uses `base::Time::Now()`, which is not fixed; a fixed
        // time is used here, and the round trip is the same.
        notification_data.show_trigger_timestamp = Some(Time::from_time_t(1_700_000_000));
        notification_data.scenario = NotificationScenario::INCOMING_CALL;

        notification_data.data = b"mock binary notification data".to_vec();

        notification_data.actions = vec![
            NotificationAction {
                r#type: NotificationActionType::BUTTON,
                action: "buttonAction".to_string(),
                title: "Button Title!".to_string(),
                icon: chromium_mojom::url::mojom::url::Url {
                    url: "https://example.com/aButton.png".to_string(),
                },
                placeholder: None,
            },
            NotificationAction {
                r#type: NotificationActionType::TEXT,
                action: "textAction".to_string(),
                title: "Reply Button Title".to_string(),
                icon: chromium_mojom::url::mojom::url::Url {
                    url: "https://example.com/reply.png".to_string(),
                },
                placeholder: Some("Placeholder Text".to_string()),
            },
        ];

        let mut roundtrip_notification_data = PlatformNotificationData::default();
        assert!(read_notification_data(
            &deps(),
            serialize(&notification_data),
            &mut roundtrip_notification_data
        ));

        assert_eq!(roundtrip_notification_data.title, notification_data.title);
        assert_eq!(
            roundtrip_notification_data.direction,
            notification_data.direction
        );
        assert_eq!(roundtrip_notification_data.lang, notification_data.lang);
        assert_eq!(roundtrip_notification_data.body, notification_data.body);
        assert_eq!(roundtrip_notification_data.tag, notification_data.tag);
        assert_eq!(roundtrip_notification_data.image, notification_data.image);
        assert_eq!(roundtrip_notification_data.icon, notification_data.icon);
        assert_eq!(roundtrip_notification_data.badge, notification_data.badge);
        assert_eq!(
            roundtrip_notification_data.vibration_pattern,
            notification_data.vibration_pattern
        );
        assert_eq!(
            roundtrip_notification_data.timestamp,
            notification_data.timestamp
        );
        assert_eq!(
            roundtrip_notification_data.renotify,
            notification_data.renotify
        );
        assert_eq!(roundtrip_notification_data.silent, notification_data.silent);
        assert_eq!(
            roundtrip_notification_data.require_interaction,
            notification_data.require_interaction
        );
        assert_eq!(roundtrip_notification_data.data, notification_data.data);
        assert_eq!(
            roundtrip_notification_data.actions.len(),
            notification_data.actions.len()
        );
        for (i, (original, roundtrip)) in notification_data
            .actions
            .iter()
            .zip(roundtrip_notification_data.actions.iter())
            .enumerate()
        {
            assert_eq!(original.r#type, roundtrip.r#type, "Action index: {i}");
            assert_eq!(original.action, roundtrip.action, "Action index: {i}");
            assert_eq!(original.title, roundtrip.title, "Action index: {i}");
            assert_eq!(original.icon, roundtrip.icon, "Action index: {i}");
            assert_eq!(
                original.placeholder, roundtrip.placeholder,
                "Action index: {i}"
            );
        }
        assert_eq!(
            roundtrip_notification_data.show_trigger_timestamp,
            notification_data.show_trigger_timestamp
        );
        assert_eq!(
            roundtrip_notification_data.scenario,
            notification_data.scenario
        );
    }

    #[test]
    fn nan_timestamp_is_the_null_time() {
        assert!(time_from_unix_millis(f64::NAN).is_null());
        assert!(!time_from_unix_millis(0.0).is_null());
        assert_eq!(time_from_unix_millis(0.0), Time::UNIX_EPOCH);
    }

    #[test]
    fn valid_vibration_pattern() {
        const ENTRIES: usize = 99; // valid
        const DURATION_MS: i32 = 999; // valid

        let mut notification_data = PlatformNotificationData::default();
        notification_data.title = "Notification with 99 x 999ms entries (valid)".to_string();
        notification_data.vibration_pattern = vec![DURATION_MS; ENTRIES];

        let mut platform_notification_data = PlatformNotificationData::default();
        assert!(read_notification_data(
            &deps(),
            serialize(&notification_data),
            &mut platform_notification_data
        ));
    }

    #[test]
    fn too_many_vibrations() {
        const ENTRIES: usize = 100; // invalid
        const DURATION_MS: i32 = 1; // valid

        let mut notification_data = PlatformNotificationData::default();
        notification_data.title = "Notification with 100 x 1ms entries (invalid)".to_string();
        notification_data.vibration_pattern = vec![DURATION_MS; ENTRIES];

        let mut platform_notification_data = PlatformNotificationData::default();
        assert!(!read_notification_data(
            &deps(),
            serialize(&notification_data),
            &mut platform_notification_data
        ));
    }

    #[test]
    fn too_long_vibration_duration() {
        const ENTRIES: usize = 1; // valid
        const DURATION_MS: i32 = 10001; // invalid (>10 seconds)

        let mut notification_data = PlatformNotificationData::default();
        notification_data.title = "Notification with 1 x 10001ms entries (invalid)".to_string();
        notification_data.vibration_pattern = vec![DURATION_MS; ENTRIES];

        let mut platform_notification_data = PlatformNotificationData::default();
        assert!(!read_notification_data(
            &deps(),
            serialize(&notification_data),
            &mut platform_notification_data
        ));
    }

    #[test]
    fn too_many_actions() {
        const ACTIONS: usize = 3; // invalid (max is 2)

        let mut notification_data = PlatformNotificationData::default();
        notification_data.title = "Notification with 3 actions provided (invalid)".to_string();
        notification_data.actions = (0..ACTIONS)
            .map(|_| NotificationAction {
                title: "action title".to_string(),
                ..Default::default()
            })
            .collect();

        let mut platform_notification_data = PlatformNotificationData::default();
        assert!(!read_notification_data(
            &deps(),
            serialize(&notification_data),
            &mut platform_notification_data
        ));
    }

    #[test]
    fn data_exceeds_maximum_size() {
        const DATA_SIZE: usize = 1024 * 1024 + 1; // 1 more than max data size.

        let mut notification_data = PlatformNotificationData::default();
        notification_data.title = "Notification with too much data".to_string();
        notification_data.data = vec![0; DATA_SIZE];

        let mut platform_notification_data = PlatformNotificationData::default();
        assert!(!read_notification_data(
            &deps(),
            serialize(&notification_data),
            &mut platform_notification_data
        ));
    }

    #[test]
    fn notification_resources_roundtrip() {
        // SK_ColorMAGENTA, SK_ColorGREEN, SK_ColorBLUE, SK_ColorLTGRAY and
        // SK_ColorDKGRAY, in the byte order of N32 (BGRA).
        const MAGENTA: [u8; 4] = [0xFF, 0x00, 0xFF, 0xFF];
        const GREEN: [u8; 4] = [0x00, 0xFF, 0x00, 0xFF];
        const BLUE: [u8; 4] = [0xFF, 0x00, 0x00, 0xFF];
        const LTGRAY: [u8; 4] = [0xDD, 0xDD, 0xDD, 0xFF];
        const DKGRAY: [u8; 4] = [0x44, 0x44, 0x44, 0xFF];

        let mut resources = NotificationResources::default();
        resources.image = create_bitmap(200, 100, MAGENTA);
        resources.notification_icon = create_bitmap(100, 50, GREEN);
        resources.badge = create_bitmap(20, 10, BLUE);

        resources.action_icons = vec![create_bitmap(10, 10, LTGRAY), create_bitmap(11, 11, DKGRAY)];

        let mut roundtrip_resources = NotificationResources::default();
        assert!(read_notification_resources(
            serialize_resources(&resources),
            &mut roundtrip_resources
        ));

        assert!(!roundtrip_resources.image.is_null());
        assert!(images_share_dimensions_and_color(
            &resources.image,
            &roundtrip_resources.image
        ));

        assert!(!roundtrip_resources.notification_icon.is_null());
        assert!(images_share_dimensions_and_color(
            &resources.notification_icon,
            &roundtrip_resources.notification_icon
        ));

        assert!(!roundtrip_resources.badge.is_null());
        assert!(images_share_dimensions_and_color(
            &resources.badge,
            &roundtrip_resources.badge
        ));

        assert_eq!(
            resources.action_icons.len(),
            roundtrip_resources.action_icons.len()
        );
        for (i, (original, roundtrip)) in resources
            .action_icons
            .iter()
            .zip(roundtrip_resources.action_icons.iter())
            .enumerate()
        {
            assert!(!roundtrip.is_null(), "Action icon index: {i}");
            assert!(
                images_share_dimensions_and_color(original, roundtrip),
                "Action icon index: {i}"
            );
        }
    }
}
