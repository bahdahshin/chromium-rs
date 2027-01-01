// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capabilities/video_decode_stats_db_unittest.cc`.

use media_base_s3::video_codecs::VideoCodecProfile;
use media_capture_s1::bucket_utility::{get_fps_bucket, get_size_bucket};
use ui_gfx_s1::geometry::size::Size;

use crate::video_decode_stats_db::VideoDescKey;

/// `kClearKeyKeySystem` of `media/cdm/clear_key_cdm_common.h`.
const CLEAR_KEY_KEY_SYSTEM: &str = "org.w3.clearkey";

fn make_key(
    codec_profile: VideoCodecProfile,
    size: Size,
    frame_rate: i32,
    key_system: &str,
    use_hw_secure_codecs: bool,
) -> VideoDescKey {
    VideoDescKey::make_bucketed_key(
        codec_profile,
        size,
        frame_rate,
        key_system.to_string(),
        use_hw_secure_codecs,
    )
}

#[test]
fn key_serialization() {
    // Serialized key with empty KeySystem string should not mention encryption
    // fields.
    let key_a = make_key(
        VideoCodecProfile::H264Baseline,
        Size::new(1280, 720),
        30,
        "",
        false,
    );
    assert_eq!("0|1280x720|30", key_a.serialize());

    // Same as above + KeySystem. Serialize should now show KeySystem name +
    // mention of hw_secure.
    let key_b = make_key(
        VideoCodecProfile::H264Baseline,
        Size::new(1280, 720),
        30,
        CLEAR_KEY_KEY_SYSTEM,
        false,
    );
    assert_eq!(
        "0|1280x720|30|org.w3.clearkey|not_hw_secure",
        key_b.serialize()
    );

    // Different KeySystem, different hw_secure status.
    let key_c = make_key(
        VideoCodecProfile::H264Baseline,
        Size::new(1280, 720),
        30,
        "com.widevine.alpha",
        true,
    );
    assert_eq!(
        "0|1280x720|30|com.widevine.alpha|is_hw_secure",
        key_c.serialize()
    );

    // Different everything for good measure.
    let key_d = make_key(
        VideoCodecProfile::Vp9Profile0,
        Size::new(640, 360),
        25,
        "com.example",
        false,
    );
    assert_eq!("12|640x360|25|com.example|not_hw_secure", key_d.serialize());
}

#[test]
fn operator_equals() {
    let key_a = make_key(
        VideoCodecProfile::H264Baseline,
        Size::new(1280, 720),
        30,
        "",
        false,
    );
    assert_eq!(key_a, key_a);
    let key_b = key_a.clone();
    assert_eq!(key_a, key_b);

    // Vary each of the fields in key_a and verify != key_a.
    assert_ne!(
        key_a,
        make_key(
            VideoCodecProfile::Vp9Profile0,
            Size::new(1280, 720),
            30,
            "",
            false
        )
    );
    assert_ne!(
        key_a,
        make_key(
            VideoCodecProfile::H264Baseline,
            Size::new(640, 360),
            30,
            "",
            false
        )
    );
    assert_ne!(
        key_a,
        make_key(
            VideoCodecProfile::H264Baseline,
            Size::new(1280, 720),
            25,
            "",
            false
        )
    );
    assert_ne!(
        key_a,
        make_key(
            VideoCodecProfile::H264Baseline,
            Size::new(1280, 720),
            30,
            "com.example",
            false
        )
    );
    // hw_secure_codecs cannot be true when key_system is "": the C++ DCHECK
    // rejects that key, so it is not made here.

    // Verify key's are equal when their bucketed values match.
    assert_eq!(key_a.frame_rate, get_fps_bucket(29.0));
    assert_eq!(key_a.size, get_size_bucket(Size::new(1279, 719)));
    assert_eq!(
        key_a,
        make_key(
            VideoCodecProfile::H264Baseline,
            Size::new(1279, 719),
            29,
            "",
            false
        )
    );
}

#[test]
fn key_bucketting() {
    // Create a key with unusual size and frame rate.
    let key_a = make_key(
        VideoCodecProfile::H264Baseline,
        Size::new(1279, 719),
        29,
        "",
        false,
    );

    // Verify the created key chooses nearby buckets instead of raw values.
    assert_eq!(30, key_a.frame_rate);
    assert_eq!(Size::new(1280, 720), key_a.size);
}
