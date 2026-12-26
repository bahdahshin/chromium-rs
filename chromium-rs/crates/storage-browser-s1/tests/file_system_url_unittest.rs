// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Port of storage/browser/file_system/file_system_url_unittest.cc. The C++
// `FPL` is the byte string of a path, and `DRIVE` is `/a/` on POSIX.

use std::cmp::Ordering;

use components_services_s1::storage::buckets::bucket_id::BucketId;
use components_services_s1::storage::buckets::bucket_locator::BucketLocator;
use sql_s1::file_system_mount_option::FileSystemMountOption;
use storage_browser_s1::file_path::{FilePath, SafeBaseName};
use storage_browser_s1::file_system_types::FileSystemType;
use storage_browser_s1::file_system_url::{Comparator, FileSystemURL, LocalRootScope};
use storage_browser_s1::file_system_util::{get_file_system_root_uri, VirtualPath};
use storage_browser_s1::storage_key::{
    create_from_string_for_testing, debug_string, default_storage_key,
};
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

const DRIVE: &str = "/a/";
const BUCKET_ID: u64 = 1;

fn fp(text: &str) -> FilePath {
    FilePath::from_utf8_unsafe(text)
}

fn spec_str(url: &GURL) -> String {
    String::from_utf8_lossy(url.spec()).into_owned()
}

fn create_file_system_url(url_string: &str) -> FileSystemURL {
    let url = FileSystemURL::create_for_test(&gurl(url_string));
    assert!(url.type_() != FileSystemType::External && url.type_() != FileSystemType::Isolated);
    url
}

fn origin_spec(url: &FileSystemURL) -> String {
    spec_str(&url.origin().get_url(&Url::default()))
}

fn create_non_default_bucket() -> BucketLocator {
    BucketLocator::new(
        BucketId::from_unsafe_value(BUCKET_ID),
        create_from_string_for_testing("http://www.example.com/"),
        false,
    )
}

fn root_uri(origin: &str, file_system_type: FileSystemType) -> String {
    spec_str(&get_file_system_root_uri(&gurl(origin), file_system_type))
}

fn sister() -> SafeBaseName {
    SafeBaseName::create(&fp("sister")).expect("sister is a safe base name")
}

#[test]
fn parse_persistent() {
    let url = create_file_system_url("filesystem:http://chromium.org/persistent/directory/file");
    assert!(url.is_valid());
    assert_eq!("http://chromium.org/", origin_spec(&url));
    assert_eq!(FileSystemType::Persistent, url.type_());
    assert_eq!(
        b"file".as_slice(),
        VirtualPath::base_name(url.path()).value()
    );
    assert_eq!(b"directory".as_slice(), url.path().dir_name().value());
}

#[test]
fn parse_temporary() {
    let url = create_file_system_url("filesystem:http://chromium.org/temporary/directory/file");
    assert!(url.is_valid());
    assert_eq!("http://chromium.org/", origin_spec(&url));
    assert_eq!(FileSystemType::Temporary, url.type_());
    assert_eq!(
        b"file".as_slice(),
        VirtualPath::base_name(url.path()).value()
    );
    assert_eq!(b"directory".as_slice(), url.path().dir_name().value());
}

#[test]
fn create_sibling() {
    // sibling_name is the common CreateSibling argument used further below.
    let sibling_name = sister();

    // Test the happy case.
    {
        let original =
            create_file_system_url("filesystem:http://chromium.org/temporary/parent/brother");
        let sibling = original.create_sibling(&sibling_name);
        assert!(original.is_valid());
        assert!(sibling.is_valid());
        assert_eq!(
            "filesystem:http://chromium.org/temporary/parent/sister",
            spec_str(&sibling.to_gurl())
        );
        assert_eq!("http://chromium.org/", origin_spec(&sibling));
        assert_eq!(FileSystemType::Temporary, sibling.type_());
        assert!(!original.virtual_path().is_empty());
        assert!(!original.path().is_empty());
        assert!(!sibling.virtual_path().is_empty());
        assert_eq!(
            b"parent".as_slice(),
            VirtualPath::dir_name(sibling.virtual_path()).value()
        );
        assert_eq!(
            b"sister".as_slice(),
            VirtualPath::base_name(sibling.virtual_path()).value()
        );
        assert!(!sibling.path().is_empty());
        assert_eq!(b"parent".as_slice(), sibling.path().dir_name().value());
        assert_eq!(b"sister".as_slice(), sibling.path().base_name().value());
    }

    // Test starting from an empty virtual path (whether by a "" or "/." suffix).
    // CreateSibling is also happy here.
    let string_forms = [
        "filesystem:http://chromium.org/temporary",
        "filesystem:http://chromium.org/temporary/.",
    ];
    for string_form in string_forms {
        let original = create_file_system_url(string_form);
        let sibling = original.create_sibling(&sibling_name);
        assert!(original.is_valid(), "string_form={string_form}");
        assert!(sibling.is_valid(), "string_form={string_form}");
        assert_eq!(
            "filesystem:http://chromium.org/temporary/sister",
            spec_str(&sibling.to_gurl())
        );
        assert_eq!("http://chromium.org/", origin_spec(&sibling));
        assert_eq!(FileSystemType::Temporary, sibling.type_());
        assert!(original.virtual_path().is_empty());
        assert!(original.path().is_empty());
        assert!(!sibling.virtual_path().is_empty());
        assert_eq!(
            b".".as_slice(),
            VirtualPath::dir_name(sibling.virtual_path()).value()
        );
        assert_eq!(
            b"sister".as_slice(),
            VirtualPath::base_name(sibling.virtual_path()).value()
        );
        assert!(sibling.path().is_empty());
    }

    // Test starting from an invalid URL.
    {
        let original = FileSystemURL::default();
        let sibling = original.create_sibling(&sibling_name);
        assert!(!sibling.is_valid());
    }

    let path_pairs: [[&str; 2]; 14] = [
        // Empty cracked path.
        ["", ""],
        // Absolute cracked paths.
        ["/apple", "/sister"],
        ["/banana", ""],
        ["/green/apple", "/green/sister"],
        ["/green/banana", ""],
        ["/its/a/trapple", ""],
        // Relative cracked paths.
        [".", ""],
        ["./apple", "sister"],
        ["./banana", ""],
        ["apple", "sister"],
        ["banana", ""],
        ["green/apple", "green/sister"],
        ["green/banana", ""],
        ["its/a/trapple", ""],
    ];
    for path_pair in path_pairs {
        // Interesting CreateForTest arguments, derived from the path_pair.
        let virtual_path = fp("red/apple");
        let cracked_path = fp(path_pair[0]).normalize_path_separators();

        // Non-interesting CreateForTest arguments, independent of path_pair.
        let storage_key = create_from_string_for_testing("http://foo");
        let mount_type = FileSystemType::External;
        let mount_filesystem_id: &[u8] = b"";
        let cracked_type = FileSystemType::Test;
        let filesystem_id: &[u8] = b"";
        let mount_option = FileSystemMountOption::default();

        let original = FileSystemURL::create_for_test_cracked(
            storage_key,
            mount_type,
            &virtual_path,
            mount_filesystem_id,
            cracked_type,
            &cracked_path,
            filesystem_id,
            mount_option,
        );
        let sibling = original.create_sibling(&sibling_name);

        // Expected values.
        let expected_sibling_path = fp(path_pair[1]).normalize_path_separators();
        let expected_sibling_is_valid =
            cracked_path.is_empty() || !expected_sibling_path.is_empty();
        assert_eq!(
            expected_sibling_is_valid,
            sibling.is_valid(),
            "cracked_path={cracked_path:?}"
        );
        assert_eq!(
            &expected_sibling_path,
            sibling.path(),
            "cracked_path={cracked_path:?}"
        );
    }
}

#[test]
fn create_sibling_preserves_buckets() {
    let bucket = create_non_default_bucket();

    let mut a_bucket =
        create_file_system_url("filesystem:http://chromium.org/temporary/i/has/a.bucket");
    a_bucket.set_bucket(bucket.clone());
    let with = a_bucket.create_sibling(&SafeBaseName::create(&fp("with")).expect("safe"));

    let no_bucket =
        create_file_system_url("filesystem:http://chromium.org/temporary/i/has/no.bucket");
    let without = no_bucket.create_sibling(&SafeBaseName::create(&fp("without")).expect("safe"));

    assert_eq!(with.bucket(), Some(&bucket));
    assert_eq!(without.bucket(), None);
}

#[test]
fn ensure_file_path_is_relative() {
    let url = create_file_system_url("filesystem:http://chromium.org/temporary/////directory/file");
    assert!(url.is_valid());
    assert_eq!("http://chromium.org/", origin_spec(&url));
    assert_eq!(FileSystemType::Temporary, url.type_());
    assert_eq!(
        b"file".as_slice(),
        VirtualPath::base_name(url.path()).value()
    );
    assert_eq!(b"directory".as_slice(), url.path().dir_name().value());
    assert!(!url.path().is_absolute());
}

#[test]
fn reject_bad_schemes() {
    assert!(!create_file_system_url("http://chromium.org/").is_valid());
    assert!(!create_file_system_url("https://chromium.org/").is_valid());
    assert!(!create_file_system_url("file:///foo/bar").is_valid());
    assert!(!create_file_system_url("foobar:///foo/bar").is_valid());
}

#[test]
fn unescape_path() {
    let url =
        create_file_system_url("filesystem:http://chromium.org/persistent/%7Echromium/space%20bar");
    assert!(url.is_valid());
    assert_eq!(
        b"space bar".as_slice(),
        VirtualPath::base_name(url.path()).value()
    );
    assert_eq!(b"~chromium".as_slice(), url.path().dir_name().value());
}

#[test]
fn reject_bad_type() {
    assert!(!create_file_system_url("filesystem:http://c.org/foobar/file").is_valid());
    assert!(!create_file_system_url("filesystem:http://c.org/temporaryfoo/file").is_valid());
}

#[test]
fn reject_malformed_url() {
    assert!(!create_file_system_url("filesystem:///foobar/file").is_valid());
    assert!(!create_file_system_url("filesystem:foobar/file").is_valid());
}

#[test]
fn compare_urls() {
    let urls = [
        gurl("filesystem:http://chromium.org/temporary/dir a/file a"),
        gurl("filesystem:http://chromium.org/temporary/dir a/file a"),
        gurl("filesystem:http://chromium.org/temporary/dir a/file b"),
        gurl("filesystem:http://chromium.org/temporary/dir a/file aa"),
        gurl("filesystem:http://chromium.org/temporary/dir b/file a"),
        gurl("filesystem:http://chromium.org/temporary/dir aa/file b"),
        gurl("filesystem:http://chromium.org/temporary/dir a/file a"),
        gurl("filesystem:https://chromium.org/temporary/dir a/file a"),
    ];
    let compare = Comparator;
    for (i, url_i) in urls.iter().enumerate() {
        for (j, url_j) in urls.iter().enumerate() {
            let expected = url_i < url_j;
            let actual = compare.compare(
                &FileSystemURL::create_for_test(url_i),
                &FileSystemURL::create_for_test(url_j),
            );
            assert_eq!(expected, actual, "{i} < {j}");
        }
    }

    let mut a = create_file_system_url("filesystem:http://chromium.org/temporary/dir a/file a");
    let mut b = create_file_system_url("filesystem:http://chromium.org/persistent/dir a/file a");
    assert_eq!(a.type_() < b.type_(), compare.compare(&a, &b));
    assert_eq!(b.type_() < a.type_(), compare.compare(&b, &a));

    // Testing comparison between FileSystemURLs that have a non-empty,
    // non-default bucket value set.
    let bucket = create_non_default_bucket();
    a.set_bucket(bucket.clone());
    b.set_bucket(bucket);

    // An identical bucket added to each URL does not alter type mismatch.
    assert_eq!(a.type_() < b.type_(), compare.compare(&a, &b));

    // c is a copy of a, just without a bucket value set.
    let c = create_file_system_url("filesystem:http://chromium.org/temporary/dir a/file a");

    // Ensure that buckets are taken into consideration for comparison.
    assert_eq!(a.bucket() < c.bucket(), compare.compare(&a, &c));
}

#[test]
fn is_parent() {
    let root1 = root_uri("http://example.com", FileSystemType::Temporary);
    let root2 = root_uri("http://example.com", FileSystemType::Persistent);
    let root3 = root_uri("http://chromium.org", FileSystemType::Temporary);
    let parent = "dir";
    let child = "dir/child";
    let grandchild = "dir/child/grandchild";
    let other = "other";

    // True cases.
    assert!(create_file_system_url(&root1)
        .is_parent(&create_file_system_url(&format!("{root1}{parent}"))));
    assert!(create_file_system_url(&root1)
        .is_parent(&create_file_system_url(&format!("{root1}{child}"))));
    assert!(create_file_system_url(&root1)
        .is_parent(&create_file_system_url(&format!("{root1}{grandchild}"))));
    assert!(create_file_system_url(&format!("{root1}{parent}"))
        .is_parent(&create_file_system_url(&format!("{root1}{child}"))));
    assert!(create_file_system_url(&format!("{root1}{parent}"))
        .is_parent(&create_file_system_url(&format!("{root1}{grandchild}"))));
    assert!(create_file_system_url(&format!("{root1}{child}"))
        .is_parent(&create_file_system_url(&format!("{root1}{grandchild}"))));
    assert!(create_file_system_url(&root2)
        .is_parent(&create_file_system_url(&format!("{root2}{parent}"))));
    assert!(create_file_system_url(&format!("{root2}{parent}"))
        .is_parent(&create_file_system_url(&format!("{root2}{child}"))));
    assert!(create_file_system_url(&format!("{root2}{parent}"))
        .is_parent(&create_file_system_url(&format!("{root2}{grandchild}"))));

    // False cases: the path is not a child.
    assert!(!create_file_system_url(&root1).is_parent(&create_file_system_url(&root1)));
    assert!(!create_file_system_url(&format!("{root1}{parent}"))
        .is_parent(&create_file_system_url(&format!("{root1}{other}"))));
    assert!(!create_file_system_url(&format!("{root1}{parent}"))
        .is_parent(&create_file_system_url(&format!("{root1}{parent}"))));
    assert!(!create_file_system_url(&format!("{root1}{child}"))
        .is_parent(&create_file_system_url(&format!("{root1}{parent}"))));

    // False case: different types.
    assert!(!create_file_system_url(&format!("{root1}{parent}"))
        .is_parent(&create_file_system_url(&format!("{root2}{child}"))));
    assert!(!create_file_system_url(&root1)
        .is_parent(&create_file_system_url(&format!("{root2}{parent}"))));

    // False case: different origins.
    assert!(!create_file_system_url(&format!("{root1}{parent}"))
        .is_parent(&create_file_system_url(&format!("{root3}{child}"))));
    assert!(!create_file_system_url(&root1)
        .is_parent(&create_file_system_url(&format!("{root3}{parent}"))));
}

#[test]
fn to_gurl() {
    assert!(FileSystemURL::default().to_gurl().is_empty());
    let test_urls = [
        "filesystem:http://chromium.org/persistent/directory/file0",
        "filesystem:http://chromium.org/temporary/directory/file1",
        "filesystem:http://chromium.org/isolated/directory/file2",
        "filesystem:http://chromium.org/external/directory/file2",
        "filesystem:http://chromium.org/test/directory/file3",
        "filesystem:http://chromium.org/test/plus%2B/space%20/colon%3A",
    ];
    for url in test_urls {
        let round_trip = FileSystemURL::create_for_test(&gurl(url)).to_gurl();
        assert_eq!(url, spec_str(&round_trip));
    }
}

#[test]
fn debug_string_test() {
    let path = fp("dir/file");
    let url1 = FileSystemURL::create_for_test_with_key(
        create_from_string_for_testing("http://example.com"),
        FileSystemType::Temporary,
        &path,
    );
    let key1 = String::from_utf8_lossy(&debug_string(url1.storage_key())).into_owned();
    assert_eq!(
        format!(
            "{{ uri: filesystem:http://example.com/temporary/{}, storage key: {} }}",
            String::from_utf8_lossy(path.normalize_path_separators().as_utf8_unsafe()),
            key1
        )
        .into_bytes(),
        url1.debug_string()
    );

    let url2 = FileSystemURL::create_for_test_with_key(
        create_from_string_for_testing("http://example.com"),
        FileSystemType::Local,
        &path,
    );
    assert_eq!(
        format!(
            "{{ path: {}, storage key: {} }}",
            String::from_utf8_lossy(path.normalize_path_separators().as_utf8_unsafe()),
            key1
        )
        .into_bytes(),
        url2.debug_string()
    );

    let mut url3 = FileSystemURL::create_for_test_with_key(
        create_from_string_for_testing("http://example.com"),
        FileSystemType::Temporary,
        &path,
    );
    url3.set_bucket(create_non_default_bucket());
    let key3 = String::from_utf8_lossy(&debug_string(url3.storage_key())).into_owned();
    assert_eq!(
        format!(
            "{{ uri: filesystem:http://example.com/temporary/{}, storage key: {}, bucket id: {} }}",
            String::from_utf8_lossy(path.normalize_path_separators().as_utf8_unsafe()),
            key3,
            BUCKET_ID
        )
        .into_bytes(),
        url3.debug_string()
    );
}

#[test]
fn is_in_same_file_system() {
    let mut url_foo_temp_a = FileSystemURL::create_for_test_with_key(
        create_from_string_for_testing("http://foo"),
        FileSystemType::Temporary,
        &fp("a"),
    );
    let mut url_foo_temp_b = FileSystemURL::create_for_test_with_key(
        create_from_string_for_testing("http://foo"),
        FileSystemType::Temporary,
        &fp("b"),
    );
    let url_foo_perm_a = FileSystemURL::create_for_test_with_key(
        create_from_string_for_testing("http://foo"),
        FileSystemType::Persistent,
        &fp("a"),
    );
    let url_bar_temp_a = FileSystemURL::create_for_test_with_key(
        create_from_string_for_testing("http://bar"),
        FileSystemType::Temporary,
        &fp("a"),
    );
    let url_bar_perm_a = FileSystemURL::create_for_test_with_key(
        create_from_string_for_testing("http://bar"),
        FileSystemType::Persistent,
        &fp("a"),
    );
    let url_opaque_a = FileSystemURL::create_for_test_with_key(
        default_storage_key(),
        FileSystemType::Local,
        &fp("a"),
    );
    let url_opaque_b = FileSystemURL::create_for_test_with_key(
        default_storage_key(),
        FileSystemType::Local,
        &fp("b"),
    );
    let url_invalid_a = FileSystemURL::default();
    let url_invalid_b = url_invalid_a.clone();

    assert!(url_foo_temp_a.is_in_same_file_system(&url_foo_temp_a));
    assert!(url_foo_temp_a.is_in_same_file_system(&url_foo_temp_b));
    assert!(!url_foo_temp_a.is_in_same_file_system(&url_foo_perm_a));
    assert!(!url_foo_temp_a.is_in_same_file_system(&url_bar_temp_a));
    assert!(!url_foo_temp_a.is_in_same_file_system(&url_bar_perm_a));
    assert!(!url_foo_temp_a.is_in_same_file_system(&url_opaque_a));
    assert!(!url_foo_temp_a.is_in_same_file_system(&url_opaque_b));
    assert!(!url_foo_temp_a.is_in_same_file_system(&url_invalid_a));
    assert!(!url_foo_temp_a.is_in_same_file_system(&url_invalid_b));

    // Test that non-empty, non-default bucket values are taken into account when
    // determining of two URLs are in the same FileSystem.
    let bucket = create_non_default_bucket();
    url_foo_temp_a.set_bucket(bucket.clone());
    url_foo_temp_b.set_bucket(bucket);
    assert!(url_foo_temp_a.is_in_same_file_system(&url_foo_temp_b));

    // url_foo_temp_c is identical to url_foo_temp_a but without a bucket value.
    let url_foo_temp_c = FileSystemURL::create_for_test_with_key(
        create_from_string_for_testing("http://foo"),
        FileSystemType::Temporary,
        &fp("a"),
    );
    assert!(!url_foo_temp_a.is_in_same_file_system(&url_foo_temp_c));

    // Test that opaque origins with differing nonces are considered to be in
    // the same file system.
    assert_ne!(url_opaque_a, url_opaque_b);
    assert!(url_opaque_a.is_in_same_file_system(&url_opaque_b));

    // Test that identical, invalid URLs are considered not to be in the same
    // file system.
    assert_eq!(url_invalid_a, url_invalid_b);
    assert!(!url_invalid_a.is_in_same_file_system(&url_invalid_b));
}

#[test]
fn valid_after_moves() {
    // Move constructor. Rust moves consume the source, so only the moved value is
    // checked.
    {
        let original = FileSystemURL::create_for_test_with_key(
            create_from_string_for_testing("http://foo"),
            FileSystemType::Temporary,
            &fp("a"),
        );
        assert!(original.is_valid());
        let new_url = original;
        assert!(new_url.is_valid());
    }
    // Move operator.
    {
        let original = FileSystemURL::create_for_test_with_key(
            create_from_string_for_testing("http://foo"),
            FileSystemType::Temporary,
            &fp("a"),
        );
        assert!(original.is_valid());
        let new_url = original;
        assert!(new_url.is_valid());
    }
}

#[test]
fn local_root_scope() {
    let storage_key = create_from_string_for_testing("http://foo");
    let dir_path = fp(&format!("{DRIVE}dir"));
    let file_path = dir_path.append(b"brother");
    let canonical_parent = fp(&format!("{DRIVE}canonical_parent"));

    let mut url = FileSystemURL::create_for_test_cracked(
        storage_key.clone(),
        FileSystemType::Local,
        &fp("mount/brother"),
        b"mount",
        FileSystemType::Local,
        &file_path,
        b"mount",
        FileSystemMountOption::default(),
    );
    let unscoped = url.clone();
    let file_scope = LocalRootScope::new(file_path.clone(), canonical_parent.clone());
    url.set_local_root_scope(Some(file_scope.clone()));
    assert_eq!(url.local_root_scope(), Some(&file_scope));
    assert_eq!(url, unscoped);
    assert_eq!(url.cmp(&unscoped), Ordering::Equal);
    assert!(url.is_in_same_file_system(&unscoped));

    let mut unscoped = unscoped;
    unscoped.set_local_root_scope(url.local_root_scope().cloned());
    assert_eq!(unscoped.local_root_scope(), Some(&file_scope));
    unscoped.set_local_root_scope(None);
    assert!(unscoped.local_root_scope().is_none());

    // CreateSibling re-roots single-file grants but keeps directory grants.
    let sister = sister();
    let sibling = url.create_sibling(&sister);
    let sibling_scope = sibling.local_root_scope().expect("the sibling has a scope");
    assert_eq!(
        sibling_scope.root_path(),
        &sibling
            .path()
            .normalize_path_separators()
            .strip_trailing_separators()
    );
    assert_eq!(
        sibling_scope.canonical_root_parent(),
        file_scope.canonical_root_parent()
    );
    assert!(file_scope.is_rooted_at(&file_path.as_ending_with_separator()));

    let dir_scope = LocalRootScope::new(dir_path.clone(), canonical_parent);
    url.set_local_root_scope(Some(dir_scope.clone()));
    assert_eq!(
        url.create_sibling(&sister).local_root_scope(),
        Some(&dir_scope)
    );
    assert_eq!(
        dir_scope.get_relative_path(&dir_path.append(b"sub").append(b"file.txt")),
        Some(fp("sub").append(b"file.txt"))
    );
    assert_eq!(
        dir_scope.get_relative_path(&dir_path),
        Some(FilePath::new())
    );
}
