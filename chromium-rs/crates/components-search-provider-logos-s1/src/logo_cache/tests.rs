// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `components/search_provider_logos/logo_cache_unittest.cc`.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use chromium_base::time::Time;
use chromium_base::value::{JsonOptions, Value};
use url_parse_s1::gurl;

use super::LogoCache;
use crate::logo_common::{EncodedLogo, LogoMetadata, LogoType};

/// A temporary directory that is removed when dropped (`base::ScopedTempDir`).
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("logo_cache_test_{}_{}", std::process::id(), unique));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        TempDir(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `base::Time::FromString` for the UTC dates of the tests, such as
/// "98-05-05 05:05:06 GMT". Two-digit years are 1998 and 2017 here.
fn utc(year: i64, month: i64, day: i64, hour: i64, minute: i64, second: i64) -> Time {
    // Days since 1970-01-01 in the proleptic Gregorian calendar.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Time::from_time_t(days * 86_400 + hour * 3_600 + minute * 60 + second)
}

fn example_metadata() -> LogoMetadata {
    let mut metadata = LogoMetadata {
        source_url: gurl("http://google.com/mylogo"),
        fingerprint: b"LC4JVIZ5HVITQFKH0V70".to_vec(),
        expiration_time: utc(1998, 5, 5, 5, 5, 6),
        can_show_after_expiration: true,
        type_: LogoType::Animated,
        short_link: gurl("https://g.co/"),
        on_click_url: gurl("https://www.google.com/search?q=chicken"),
        animated_url: gurl("http://www.google.com/logos/doodle.png"),
        dark_animated_url: gurl("http://www.google.com/logos/dark_doodle.png"),
        alt_text: "A logo about chickens".to_string(),
        mime_type: "image/jpeg".to_string(),
        dark_mime_type: "image/jpeg".to_string(),
        dark_background_color: "#ABC123".to_string(),
        log_url: gurl("https://www.google.com/ddllog?a=b"),
        dark_log_url: gurl("https://www.google.com/ddllog?a=dark"),
        cta_log_url: gurl("https://www.google.com/ddllog?c=d"),
        dark_cta_log_url: gurl("https://www.google.com/ddllog?c=dark"),
        share_button_x: 200,
        share_button_y: 100,
        share_button_opacity: 0.5,
        share_button_icon: "test_img".to_string(),
        share_button_bg: "#ff22ff".to_string(),
        dark_share_button_x: 150,
        dark_share_button_y: 50,
        dark_share_button_opacity: 0.7,
        dark_share_button_icon: "dark_test_img".to_string(),
        dark_share_button_bg: "#22ff22".to_string(),
        width_px: 500,
        height_px: 200,
        dark_width_px: 600,
        dark_height_px: 230,
        ..LogoMetadata::default()
    };
    metadata.mural_metadata.mural_url = gurl("https://www.google.com/mural.png");
    metadata.dark_mural_metadata.mural_url = gurl("https://www.google.com/dark_mural.png");
    metadata.mural_metadata.is_animated_gif = true;
    metadata.dark_mural_metadata.is_animated_gif = true;
    metadata.mural_metadata.width_px = 800;
    metadata.mural_metadata.height_px = 400;
    metadata.mural_metadata.core_content_area.width_px = 500;
    metadata.mural_metadata.core_content_area.height_px = 200;
    metadata.mural_metadata.core_content_area.left_px = 150;
    metadata.mural_metadata.core_content_area.top_px = 100;
    metadata.dark_mural_metadata.width_px = 800;
    metadata.dark_mural_metadata.height_px = 400;
    metadata.dark_mural_metadata.core_content_area.width_px = 500;
    metadata.dark_mural_metadata.core_content_area.height_px = 200;
    metadata.dark_mural_metadata.core_content_area.left_px = 150;
    metadata.dark_mural_metadata.core_content_area.top_px = 100;
    metadata.super_g_url = gurl("https://www.google.com/logos/super_g.png");
    metadata.dark_super_g_url = gurl("https://www.google.com/logos/dark_super_g.png");
    metadata.small_url = gurl("https://www.google.com/logos/small.png");
    metadata.small_width_px = 120;
    metadata.small_height_px = 44;
    metadata.dark_small_url = gurl("https://www.google.com/logos/dark_small.png");
    metadata.dark_small_width_px = 240;
    metadata.dark_small_height_px = 88;
    metadata
}

fn example_metadata2() -> LogoMetadata {
    LogoMetadata {
        source_url: gurl("https://www.example.com/thebestlogo?size=large"),
        fingerprint: b"bh4PLHdnEaQAPxNGRyMao1rOmVFTXuOdVhdrMmPV".to_vec(),
        expiration_time: utc(2017, 4, 4, 7, 10, 58),
        can_show_after_expiration: false,
        type_: LogoType::Interactive,
        on_click_url: gurl("http://www.example.co.uk/welcome.php#top"),
        full_page_url: gurl("http://www.example.co.uk/welcome.php#fpdoodle"),
        alt_text: "This is a logo".to_string(),
        mime_type: "image/png".to_string(),
        ..LogoMetadata::default()
    }
}

/// `CreateExampleImage`: byte `i` is `i` truncated to one byte.
fn create_example_image(num_bytes: usize) -> Rc<Vec<u8>> {
    Rc::new((0..num_bytes).map(|i| i as u8).collect())
}

fn example_logo() -> EncodedLogo {
    EncodedLogo {
        encoded_image: Some(create_example_image(837)),
        dark_encoded_image: Some(create_example_image(738)),
        super_g_encoded_image: Some(create_example_image(123)),
        dark_super_g_encoded_image: Some(create_example_image(234)),
        metadata: example_metadata(),
    }
}

fn example_logo2() -> EncodedLogo {
    EncodedLogo {
        encoded_image: Some(create_example_image(345)),
        dark_encoded_image: Some(create_example_image(543)),
        metadata: example_metadata2(),
        ..EncodedLogo::default()
    }
}

fn example_logo_without_image() -> EncodedLogo {
    EncodedLogo {
        metadata: example_metadata2(),
        ..EncodedLogo::default()
    }
}

fn expect_metadata_equal(expected: &LogoMetadata, actual: &LogoMetadata) {
    assert_eq!(expected.source_url, actual.source_url);
    assert_eq!(expected.fingerprint, actual.fingerprint);
    assert_eq!(
        expected.can_show_after_expiration,
        actual.can_show_after_expiration
    );
    assert_eq!(expected.expiration_time, actual.expiration_time);
    assert_eq!(expected.type_, actual.type_);
    assert_eq!(expected.on_click_url, actual.on_click_url);
    assert_eq!(expected.full_page_url, actual.full_page_url);
    assert_eq!(expected.animated_url, actual.animated_url);
    assert_eq!(expected.alt_text, actual.alt_text);
    assert_eq!(expected.mime_type, actual.mime_type);
    assert_eq!(expected.log_url, actual.log_url);
    assert_eq!(expected.dark_log_url, actual.dark_log_url);
    assert_eq!(expected.cta_log_url, actual.cta_log_url);
    assert_eq!(expected.dark_cta_log_url, actual.dark_cta_log_url);
    assert_eq!(expected.short_link, actual.short_link);
    assert_eq!(expected.share_button_x, actual.share_button_x);
    assert_eq!(expected.share_button_y, actual.share_button_y);
    assert_eq!(expected.share_button_opacity, actual.share_button_opacity);
    assert_eq!(expected.share_button_icon, actual.share_button_icon);
    assert_eq!(expected.share_button_bg, actual.share_button_bg);
    assert_eq!(expected.dark_share_button_x, actual.dark_share_button_x);
    assert_eq!(expected.dark_share_button_y, actual.dark_share_button_y);
    assert_eq!(
        expected.dark_share_button_opacity,
        actual.dark_share_button_opacity
    );
    assert_eq!(
        expected.dark_share_button_icon,
        actual.dark_share_button_icon
    );
    assert_eq!(expected.dark_share_button_bg, actual.dark_share_button_bg);
    assert_eq!(expected.width_px, actual.width_px);
    assert_eq!(expected.height_px, actual.height_px);
    assert_eq!(expected.dark_width_px, actual.dark_width_px);
    assert_eq!(expected.dark_height_px, actual.dark_height_px);
    assert_eq!(expected.iframe_width_px, actual.iframe_width_px);
    assert_eq!(expected.iframe_height_px, actual.iframe_height_px);
    assert_eq!(expected.dark_background_color, actual.dark_background_color);
    assert_eq!(
        expected.mural_metadata.mural_url,
        actual.mural_metadata.mural_url
    );
    assert_eq!(
        expected.dark_mural_metadata.mural_url,
        actual.dark_mural_metadata.mural_url
    );
    assert_eq!(
        expected.mural_metadata.is_animated_gif,
        actual.mural_metadata.is_animated_gif
    );
    assert_eq!(
        expected.dark_mural_metadata.is_animated_gif,
        actual.dark_mural_metadata.is_animated_gif
    );
    assert_eq!(
        expected.mural_metadata.width_px,
        actual.mural_metadata.width_px
    );
    assert_eq!(
        expected.mural_metadata.height_px,
        actual.mural_metadata.height_px
    );
    assert_eq!(
        expected.dark_mural_metadata.width_px,
        actual.dark_mural_metadata.width_px
    );
    assert_eq!(
        expected.dark_mural_metadata.height_px,
        actual.dark_mural_metadata.height_px
    );
    assert_eq!(
        expected.mural_metadata.core_content_area.width_px,
        actual.mural_metadata.core_content_area.width_px
    );
    assert_eq!(
        expected.mural_metadata.core_content_area.height_px,
        actual.mural_metadata.core_content_area.height_px
    );
    assert_eq!(
        expected.mural_metadata.core_content_area.left_px,
        actual.mural_metadata.core_content_area.left_px
    );
    assert_eq!(
        expected.mural_metadata.core_content_area.top_px,
        actual.mural_metadata.core_content_area.top_px
    );
    assert_eq!(
        expected.dark_mural_metadata.core_content_area.width_px,
        actual.dark_mural_metadata.core_content_area.width_px
    );
    assert_eq!(
        expected.dark_mural_metadata.core_content_area.height_px,
        actual.dark_mural_metadata.core_content_area.height_px
    );
    assert_eq!(
        expected.dark_mural_metadata.core_content_area.left_px,
        actual.dark_mural_metadata.core_content_area.left_px
    );
    assert_eq!(
        expected.dark_mural_metadata.core_content_area.top_px,
        actual.dark_mural_metadata.core_content_area.top_px
    );
    assert_eq!(expected.super_g_url, actual.super_g_url);
    assert_eq!(expected.dark_super_g_url, actual.dark_super_g_url);
    assert_eq!(expected.small_url, actual.small_url);
    assert_eq!(expected.small_width_px, actual.small_width_px);
    assert_eq!(expected.small_height_px, actual.small_height_px);
    assert_eq!(expected.dark_small_url, actual.dark_small_url);
    assert_eq!(expected.dark_small_width_px, actual.dark_small_width_px);
    assert_eq!(expected.dark_small_height_px, actual.dark_small_height_px);
}

fn expect_logos_equal(expected: &EncodedLogo, actual: &EncodedLogo) {
    assert!(expected.encoded_image.is_some());
    assert!(actual.encoded_image.is_some());
    assert_eq!(expected.encoded_image, actual.encoded_image);
    assert!(expected.dark_encoded_image.is_some());
    assert!(actual.dark_encoded_image.is_some());
    assert_eq!(expected.dark_encoded_image, actual.dark_encoded_image);
    if expected.super_g_encoded_image.is_some() {
        assert!(actual.super_g_encoded_image.is_some());
        assert_eq!(expected.super_g_encoded_image, actual.super_g_encoded_image);
    } else {
        assert!(actual.super_g_encoded_image.is_none());
    }
    if expected.dark_super_g_encoded_image.is_some() {
        assert!(actual.dark_super_g_encoded_image.is_some());
        assert_eq!(
            expected.dark_super_g_encoded_image,
            actual.dark_super_g_encoded_image
        );
    } else {
        assert!(actual.dark_super_g_encoded_image.is_none());
    }
    expect_metadata_equal(&expected.metadata, &actual.metadata);
}

/// Removes 1 byte from the end of the file at `path`.
fn shorten_file(path: &Path) {
    let file = fs::OpenOptions::new()
        .write(true)
        .open(path)
        .expect("open file");
    let length = file.metadata().expect("file length").len();
    assert!(length > 0);
    file.set_len(length - 1).expect("shorten file");
}

struct LogoCacheTest {
    cache_parent_dir: TempDir,
    cache: LogoCache,
}

impl LogoCacheTest {
    fn new() -> Self {
        let cache_parent_dir = TempDir::new();
        let cache = LogoCache::new(&cache_parent_dir.path().join("cache"));
        LogoCacheTest {
            cache_parent_dir,
            cache,
        }
    }

    fn init_cache(&mut self) {
        self.cache = LogoCache::new(&self.cache_parent_dir.path().join("cache"));
    }

    fn expect_metadata(&mut self, expected: Option<&LogoMetadata>) {
        let retrieved = self.cache.cached_logo_metadata().cloned();
        match expected {
            Some(expected) => {
                let retrieved = retrieved.expect("metadata");
                expect_metadata_equal(expected, &retrieved);
            }
            None => assert!(retrieved.is_none()),
        }
    }

    fn expect_logo(&mut self, expected: Option<&EncodedLogo>) {
        let retrieved = self.cache.cached_logo();
        match expected {
            Some(expected) => {
                let retrieved = retrieved.expect("logo");
                expect_logos_equal(expected, &retrieved);
            }
            None => assert!(retrieved.is_none()),
        }
    }

    fn expect_logo_without_image(&mut self, expected: &EncodedLogo) {
        let retrieved = self.cache.cached_logo().expect("logo");
        assert!(retrieved.encoded_image.is_none());
        assert!(expected.encoded_image.is_none());
        expect_metadata_equal(&expected.metadata, &retrieved.metadata);
    }

    /// Deletes the existing LogoCache and creates a new one. This clears any
    /// logo or metadata cached in memory to simulate restarting Chrome.
    fn simulate_restart(&mut self) {
        self.init_cache();
    }

    fn cache_path(&self) -> PathBuf {
        self.cache_parent_dir.path().join("cache")
    }
}

// Tests -----------------------------------------------------------------------

#[test]
fn serialize_metadata() {
    let metadata = example_metadata();
    let metadata_str = LogoCache::logo_metadata_to_string(&metadata, [33, 44, 55, 66]);
    let mut out_num_bytes = [0; 4];
    let metadata2 =
        LogoCache::logo_metadata_from_string(metadata_str.as_bytes(), &mut out_num_bytes)
            .expect("metadata");
    assert_eq!([33, 44, 55, 66], out_num_bytes);
    expect_metadata_equal(&metadata, &metadata2);
}

#[test]
fn deserialize_corrupt_metadata() {
    let mut num_bytes = [33, 44, 55, 66];
    assert!(LogoCache::logo_metadata_from_string(b"", &mut num_bytes).is_none());

    let example_metadata = example_metadata2();
    let mut corrupt_str = LogoCache::logo_metadata_to_string(&example_metadata, [33, 44, 55, 66]);
    corrupt_str.push('@');
    assert!(LogoCache::logo_metadata_from_string(corrupt_str.as_bytes(), &mut num_bytes).is_none());

    for bytes in [
        [-1, 44, 55, 66],
        [33, -1, 55, 66],
        [33, 44, -1, 66],
        [33, 44, 55, -1],
    ] {
        let negative_bytes_str = LogoCache::logo_metadata_to_string(&example_metadata, bytes);
        assert!(LogoCache::logo_metadata_from_string(
            negative_bytes_str.as_bytes(),
            &mut num_bytes
        )
        .is_none());
    }

    // Legacy metadata written before Super G caching lacked super_g_num_bytes and
    // dark_super_g_num_bytes and should be invalidated cleanly on upgrade.
    let valid_str = LogoCache::logo_metadata_to_string(&example_metadata, [33, 44, 55, 66]);
    for missing_key in ["super_g_num_bytes", "dark_super_g_num_bytes"] {
        let mut value =
            Value::from_json_with(&valid_str, JsonOptions::default()).expect("valid json");
        let dict = value.as_dict_mut().expect("dict");
        assert!(dict.remove(missing_key).is_some());
        let legacy_str = value.to_json();
        assert!(
            LogoCache::logo_metadata_from_string(legacy_str.as_bytes(), &mut num_bytes).is_none()
        );
    }
}

#[test]
fn store_and_retrieve_metadata() {
    let mut t = LogoCacheTest::new();
    // Expect no metadata at first.
    t.expect_metadata(None);

    // Set initial metadata.
    let mut logo = example_logo();
    t.cache.set_cached_logo(Some(&logo));
    t.expect_metadata(Some(&logo.metadata));

    // Update metadata.
    logo.metadata.on_click_url = gurl("http://anotherwebsite.com");
    t.cache.update_cached_logo_metadata(&logo.metadata);
    t.expect_metadata(Some(&logo.metadata));

    // Read metadata and logo (including Super G images) back from disk.
    t.simulate_restart();
    t.expect_metadata(Some(&logo.metadata));
    t.expect_logo(Some(&logo));

    // Ensure metadata is cached in memory.
    let _ = fs::remove_file(t.cache.metadata_path());
    t.expect_metadata(Some(&logo.metadata));
}

#[test]
fn store_and_retrieve_logo() {
    let mut t = LogoCacheTest::new();
    // Expect no metadata at first.
    t.expect_logo(None);

    // Set initial logo (with Super G images) and verify round-trip across a
    // restart before overwriting.
    let mut logo = example_logo();
    t.cache.set_cached_logo(Some(&logo));
    t.expect_logo(Some(&logo));
    assert!(t.cache.super_g_logo_path_for_testing().exists());
    assert!(t.cache.dark_super_g_logo_path_for_testing().exists());

    t.simulate_restart();
    t.expect_logo(Some(&logo));

    // Directly overwriting with a logo that has no Super G images does not read
    // back the previous Super G files after a restart.
    logo = example_logo2();
    t.cache.set_cached_logo(Some(&logo));
    t.expect_logo(Some(&logo));

    // Read logo back from disk.
    t.simulate_restart();
    t.expect_logo(Some(&logo));

    // Update logo to null and verify all cached files are deleted.
    t.cache.set_cached_logo(None);
    t.expect_logo(None);
    assert!(!t.cache.super_g_logo_path_for_testing().exists());
    assert!(!t.cache.dark_super_g_logo_path_for_testing().exists());

    // Read logo back from disk.
    t.simulate_restart();
    t.expect_logo(None);
}

#[test]
fn store_and_retrieve_asymmetric_super_g_logo() {
    let mut t = LogoCacheTest::new();
    let mut logo = example_logo();
    logo.dark_super_g_encoded_image = None;
    t.cache.set_cached_logo(Some(&logo));
    t.expect_logo(Some(&logo));
    assert!(t.cache.super_g_logo_path_for_testing().exists());
    assert!(!t.cache.dark_super_g_logo_path_for_testing().exists());

    t.simulate_restart();
    t.expect_logo(Some(&logo));

    // Overwrite with dark-only Super G and verify only dark Super G is read back.
    logo = example_logo();
    logo.super_g_encoded_image = None;
    t.cache.set_cached_logo(Some(&logo));
    t.expect_logo(Some(&logo));
    assert!(t.cache.dark_super_g_logo_path_for_testing().exists());

    t.simulate_restart();
    t.expect_logo(Some(&logo));
}

#[test]
fn store_and_retrieve_logo_without_image() {
    let mut t = LogoCacheTest::new();
    // Expect no metadata at first.
    t.expect_logo(None);

    // Set initial logo.
    let mut logo = example_logo_without_image();
    t.cache.set_cached_logo(Some(&logo));
    t.expect_logo_without_image(&logo);

    // Update logo to null.
    t.cache.set_cached_logo(None);
    t.expect_logo(None);

    // Read logo back from disk.
    t.simulate_restart();
    t.expect_logo(None);

    // Update logo.
    logo = example_logo_without_image();
    t.cache.set_cached_logo(Some(&logo));
    t.expect_logo_without_image(&logo);

    // Read logo back from disk.
    t.simulate_restart();
    t.expect_logo_without_image(&logo);
}

#[test]
fn retrieve_corrupt_metadata() {
    let mut t = LogoCacheTest::new();
    // Set initial logo (with Super G images) so cleanup assertions exercise all
    // cached files.
    let logo = example_logo();
    t.cache.set_cached_logo(Some(&logo));
    t.expect_logo(Some(&logo));
    assert!(t.cache.super_g_logo_path_for_testing().exists());
    assert!(t.cache.dark_super_g_logo_path_for_testing().exists());

    // Corrupt metadata and expect null for both logo and metadata.
    t.simulate_restart();
    shorten_file(&t.cache.metadata_path());
    t.expect_metadata(None);
    t.expect_logo(None);

    // Ensure corrupt cache files are deleted.
    assert!(!t.cache.metadata_path().exists());
    assert!(!t.cache.logo_path().exists());
    assert!(!t.cache.super_g_logo_path_for_testing().exists());
    assert!(!t.cache.dark_super_g_logo_path_for_testing().exists());
}

#[test]
fn retrieve_corrupt_logo() {
    let mut t = LogoCacheTest::new();
    // Set initial logo.
    let logo = example_logo();
    t.cache.set_cached_logo(Some(&logo));
    t.expect_logo(Some(&logo));

    // Corrupt logo and expect nullptr.
    t.simulate_restart();
    shorten_file(&t.cache.logo_path());
    t.expect_logo(None);

    // Once the logo is noticed to be null, the metadata should also be cleared.
    t.expect_metadata(None);

    // Ensure corrupt cache files are deleted.
    assert!(!t.cache.metadata_path().exists());
    assert!(!t.cache.logo_path().exists());
    assert!(!t.cache.super_g_logo_path_for_testing().exists());
    assert!(!t.cache.dark_super_g_logo_path_for_testing().exists());
}

#[test]
fn retrieve_corrupt_super_g_logo() {
    let mut t = LogoCacheTest::new();
    let logo = example_logo();
    t.cache.set_cached_logo(Some(&logo));
    t.expect_logo(Some(&logo));

    t.simulate_restart();
    shorten_file(&t.cache.super_g_logo_path_for_testing());
    t.expect_logo(None);
    t.expect_metadata(None);
    assert!(!t.cache.metadata_path().exists());
    assert!(!t.cache.logo_path().exists());
    assert!(!t.cache.super_g_logo_path_for_testing().exists());
    assert!(!t.cache.dark_super_g_logo_path_for_testing().exists());

    t.cache.set_cached_logo(Some(&logo));
    t.simulate_restart();
    shorten_file(&t.cache.dark_super_g_logo_path_for_testing());
    t.expect_logo(None);
    t.expect_metadata(None);
    assert!(!t.cache.metadata_path().exists());
    assert!(!t.cache.logo_path().exists());
    assert!(!t.cache.super_g_logo_path_for_testing().exists());
    assert!(!t.cache.dark_super_g_logo_path_for_testing().exists());
}

#[test]
fn symlinked_cache_files_do_not_leak_or_overwrite_targets() {
    let mut t = LogoCacheTest::new();
    let external_dir = TempDir::new();

    let logo = example_logo();
    LogoCache::new(external_dir.path()).set_cached_logo(Some(&logo));

    let cache_dir = t.cache_path();
    let existing_target = external_dir.path().join("existing_target");
    fs::write(&existing_target, "original").expect("write target");

    for file_name in [
        "logo",
        "dark_logo",
        "super_g_logo",
        "dark_super_g_logo",
        "metadata",
    ] {
        t.init_cache();
        t.cache.set_cached_logo(Some(&logo));
        let cache_file = cache_dir.join(file_name);
        let external_file = external_dir.path().join(file_name);

        // Reading through a symlink clears cached state without touching target.
        fs::remove_file(&cache_file).expect("remove cache file");
        symlink(&external_file, &cache_file).expect("create symlink");
        t.simulate_restart();
        t.expect_logo(None);
        t.expect_metadata(None);
        assert!(external_file.exists());

        // Writing over a symlink replaces it without modifying target.
        fs::remove_file(&cache_file).expect("remove symlink");
        symlink(&existing_target, &cache_file).expect("create symlink");
        t.cache.set_cached_logo(Some(&logo));
        assert_eq!(
            fs::read(&existing_target).expect("read target"),
            b"original"
        );

        fs::remove_file(&cache_file).expect("remove cache file");
        symlink(&existing_target, &cache_file).expect("create symlink");
        t.cache.update_cached_logo_metadata(&logo.metadata);
        assert_eq!(
            fs::read(&existing_target).expect("read target"),
            b"original"
        );
    }
}

#[test]
fn rejects_symlinked_cache_directory() {
    let mut t = LogoCacheTest::new();
    let external_dir = TempDir::new();

    let logo = example_logo();
    LogoCache::new(external_dir.path()).set_cached_logo(Some(&logo));
    let external_logo = external_dir.path().join("logo");
    let original_logo = fs::read(&external_logo).expect("read logo");

    symlink(external_dir.path(), t.cache_path()).expect("create symlink");

    t.init_cache();
    t.expect_metadata(None);
    t.expect_logo(None);

    let logo2 = example_logo2();
    t.cache.set_cached_logo(Some(&logo2));
    t.cache.set_cached_logo(None);
    let current_logo = fs::read(&external_logo).expect("read logo");
    assert_eq!(original_logo, current_logo);
}
