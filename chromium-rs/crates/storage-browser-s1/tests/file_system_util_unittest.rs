// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Port of storage/common/file_system/file_system_util_unittest.cc. The C++
// tests are TEST_F of a fixture with no members, so each is a plain test here.
// The Windows branches of the tests are not run on Linux.

use chromium_mojom::mojo::public::mojom::base::file_error::FileError;
use net_base_s2::net_errors::file_error_to_net_error;
use storage_browser_s1::file_path::FilePath;
use storage_browser_s1::file_system_types::FileSystemType;
use storage_browser_s1::file_system_util::{
    crack_isolated_file_system_name, get_external_file_system_root_uri_string,
    get_file_system_root_uri, get_isolated_file_system_name,
    get_isolated_file_system_root_uri_string, net_error_to_file_error,
    parse_file_system_scheme_url, validate_isolated_file_system_id, VirtualPath,
};
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

fn fp(text: &str) -> FilePath {
    FilePath::from_utf8_unsafe(text)
}

#[test]
fn parse_file_system_scheme_url_test() {
    let uri = gurl("filesystem:http://chromium.org/temporary/foo/bar");
    let mut origin_url = GURL::default();
    let mut file_system_type = FileSystemType::Unknown;
    let mut virtual_path = FilePath::new();
    let ok = parse_file_system_scheme_url(
        &uri,
        Some(&mut origin_url),
        Some(&mut file_system_type),
        Some(&mut virtual_path),
    );
    assert!(ok);
    assert_eq!(gurl("http://chromium.org"), origin_url);
    assert_eq!(FileSystemType::Temporary, file_system_type);
    assert_eq!(fp("foo/bar"), virtual_path);
}

#[test]
fn get_temp_file_system_root_uri() {
    let origin_url = gurl("http://chromium.org");
    let file_system_type = FileSystemType::Temporary;
    let uri = gurl("filesystem:http://chromium.org/temporary/");
    assert_eq!(uri, get_file_system_root_uri(&origin_url, file_system_type));
}

#[test]
fn get_persistent_file_system_root_uri() {
    let origin_url = gurl("http://chromium.org");
    let file_system_type = FileSystemType::Persistent;
    let uri = gurl("filesystem:http://chromium.org/persistent/");
    assert_eq!(uri, get_file_system_root_uri(&origin_url, file_system_type));
}

#[test]
fn virtual_path_base_name() {
    // (path, base name)
    let test_cases: [(&[u8], &[u8]); 13] = [
        (b"foo/bar", b"bar"),
        (b"foo/b:bar", b"b:bar"),
        (b"", b""),
        (b"/", b"/"),
        (b"foo//////bar", b"bar"),
        (b"foo/bar/", b"bar"),
        (b"foo/bar/////", b"bar"),
        (b"/bar/////", b"bar"),
        (b"bar/////", b"bar"),
        (b"bar/", b"bar"),
        (b"/bar", b"bar"),
        (b"////bar", b"bar"),
        (b"bar", b"bar"),
    ];
    for (path, base_name) in test_cases {
        let input = FilePath::from_bytes(path.to_vec());
        assert_eq!(
            base_name,
            VirtualPath::base_name(&input).value(),
            "path={path:?}"
        );
    }
}

#[test]
fn virtual_path_dir_name() {
    // (path, directory name)
    let test_cases: [(&[u8], &[u8]); 14] = [
        (b"foo/bar", b"foo"),
        (b"foo/b:bar", b"foo"),
        (b"", b"."),
        (b"/", b"/"),
        (b"foo//////bar", b"foo"),
        (b"foo/bar/", b"foo"),
        (b"foo/bar/////", b"foo"),
        (b"/bar/////", b"/"),
        (b"bar/////", b"."),
        (b"bar/", b"."),
        (b"/bar", b"/"),
        (b"////bar", b"/"),
        (b"bar", b"."),
        (b"c:bar", b"."),
    ];
    for (path, dir_name) in test_cases {
        let input = FilePath::from_bytes(path.to_vec());
        assert_eq!(
            dir_name,
            VirtualPath::dir_name(&input).value(),
            "path={path:?}"
        );
    }
}

#[test]
fn get_normalized_file_path() {
    // (path, normalized path)
    let test_cases: [(&[u8], &[u8]); 4] = [
        (b"", b"/"),
        (b"/", b"/"),
        (b"foo/bar", b"/foo/bar"),
        (b"/foo/bar", b"/foo/bar"),
    ];
    for (path, normalized_path) in test_cases {
        let input = FilePath::from_bytes(path.to_vec());
        assert_eq!(
            normalized_path,
            VirtualPath::get_normalized_file_path(&input).as_slice(),
            "path={path:?}"
        );
    }
}

#[test]
fn is_absolute_path() {
    assert!(VirtualPath::is_absolute(b"/"));
    assert!(VirtualPath::is_absolute(b"/foo/bar"));
    assert!(!VirtualPath::is_absolute(b""));
    assert!(!VirtualPath::is_absolute(b"foo/bar"));
}

#[test]
fn is_root_path() {
    assert!(VirtualPath::is_root_path(&fp("")));
    assert!(VirtualPath::is_root_path(&FilePath::new()));
    assert!(VirtualPath::is_root_path(&fp("/")));
    assert!(VirtualPath::is_root_path(&fp("//")));
    assert!(!VirtualPath::is_root_path(&fp("c:/")));
}

#[test]
fn virtual_path_get_components() {
    // (path, count, components)
    type Case = (&'static [u8], usize, [&'static [u8]; 2]);
    let test_cases: [Case; 8] = [
        (b"foo/bar", 2, [b"foo", b"bar"]),
        (b"foo", 1, [b"foo", b""]),
        (b"foo////bar", 2, [b"foo", b"bar"]),
        (b"foo/c:bar", 2, [b"foo", b"c:bar"]),
        (b"c:foo/bar", 2, [b"c:foo", b"bar"]),
        (b"foo/bar", 2, [b"foo", b"bar"]),
        (b"/foo/bar", 2, [b"foo", b"bar"]),
        (b"c:/bar", 2, [b"c:", b"bar"]),
    ];
    for (path, count, components) in test_cases {
        let input = FilePath::from_bytes(path.to_vec());
        let actual = VirtualPath::get_components(&input);
        assert_eq!(count, actual.len(), "path={path:?}");
        for (j, component) in actual.iter().enumerate() {
            assert_eq!(components[j], component.as_slice(), "path={path:?}");
        }
    }
    for (path, count, components) in test_cases {
        let input = FilePath::from_bytes(path.to_vec());
        let actual = VirtualPath::get_components_utf8_unsafe(&input);
        assert_eq!(count, actual.len(), "path={path:?}");
        for (j, component) in actual.iter().enumerate() {
            assert_eq!(components[j], component.as_slice(), "path={path:?}");
        }
    }
}

#[test]
fn get_isolated_file_system_name_test() {
    let origin_url = gurl("http://foo");
    let fsname1 = get_isolated_file_system_name(&origin_url, b"bar");
    assert_eq!(b"http_foo_0:Isolated_bar".as_slice(), fsname1.as_slice());
}

#[test]
fn crack_isolated_file_system_name_test() {
    let mut fsid = Vec::new();
    assert!(crack_isolated_file_system_name(
        b"foo:Isolated_bar",
        &mut fsid
    ));
    assert_eq!(b"bar".as_slice(), fsid);
    assert!(crack_isolated_file_system_name(
        b"foo:isolated_bar",
        &mut fsid
    ));
    assert_eq!(b"bar".as_slice(), fsid);
    assert!(crack_isolated_file_system_name(
        b"foo:Isolated__bar",
        &mut fsid
    ));
    assert_eq!(b"_bar".as_slice(), fsid);
    assert!(crack_isolated_file_system_name(
        b"foo::Isolated_bar",
        &mut fsid
    ));
    assert_eq!(b"bar".as_slice(), fsid);
}

#[test]
fn reject_bad_isolated_file_system_name() {
    let mut fsid = Vec::new();
    assert!(!crack_isolated_file_system_name(b"foobar", &mut fsid));
    assert!(!crack_isolated_file_system_name(b"foo:_bar", &mut fsid));
    assert!(!crack_isolated_file_system_name(
        b"foo:Isolatedbar",
        &mut fsid
    ));
    assert!(!crack_isolated_file_system_name(
        b"fooIsolatedbar",
        &mut fsid
    ));
    assert!(!crack_isolated_file_system_name(
        b"foo:Persistent",
        &mut fsid
    ));
    assert!(!crack_isolated_file_system_name(
        b"foo:Temporary",
        &mut fsid
    ));
    assert!(!crack_isolated_file_system_name(b"foo:External", &mut fsid));
    assert!(!crack_isolated_file_system_name(
        b":Isolated_bar",
        &mut fsid
    ));
    assert!(!crack_isolated_file_system_name(
        b"foo:Isolated_",
        &mut fsid
    ));
}

#[test]
fn validate_isolated_file_system_id_test() {
    assert!(validate_isolated_file_system_id(
        b"ABCDEF0123456789ABCDEF0123456789"
    ));
    assert!(validate_isolated_file_system_id(
        b"ABCDEFABCDEFABCDEFABCDEFABCDEFAB"
    ));
    assert!(validate_isolated_file_system_id(
        b"01234567890123456789012345678901"
    ));

    // Should not contain lowercase characters.
    let lowercase_id = b"abcdef0123456789abcdef0123456789";
    assert_eq!(32, lowercase_id.len());
    assert!(!validate_isolated_file_system_id(lowercase_id));

    // Should not be shorter/longer than expected.
    assert!(!validate_isolated_file_system_id(b""));
    let shorter_id = b"ABCDEF0123456789ABCDEF";
    assert!(32 > shorter_id.len());
    assert!(!validate_isolated_file_system_id(shorter_id));
    let longer_id = b"ABCDEF0123456789ABCDEF0123456789ABCDEF";
    assert!(32 < longer_id.len());
    assert!(!validate_isolated_file_system_id(longer_id));

    // Should not contain not alphabetical nor numerical characters.
    let slash_id = b"ABCD/EFGH/IJKL/MNOP/QRST/UVWX/YZ";
    assert_eq!(32, slash_id.len());
    assert!(!validate_isolated_file_system_id(slash_id));
    let backslash_id = b"ABCD\\EFGH\\IJKL\\MNOP\\QRST\\UVWX\\YZ";
    assert_eq!(32, backslash_id.len());
    assert!(!validate_isolated_file_system_id(backslash_id));
    let space_id = b"ABCD EFGH IJKL MNOP QRST UVWX YZ";
    assert_eq!(32, space_id.len());
    assert!(!validate_isolated_file_system_id(space_id));
}

#[test]
fn get_isolated_file_system_root_uri_string_test() {
    let origin_url = gurl("http://foo");
    // Percents must be escaped, otherwise they will be unintentionally unescaped.
    let file_system_id = b"A%20B";
    let root_name = b"C%20D";
    let url_string =
        get_isolated_file_system_root_uri_string(&origin_url, file_system_id, root_name);
    assert_eq!(
        "filesystem:http://foo/isolated/A%2520B/C%2520D/",
        url_string
    );
}

#[test]
fn get_external_file_system_root_uri_string_test() {
    let origin_url = gurl("http://foo");
    // Percents must be escaped, otherwise they will be unintentionally unescaped.
    let mount_name = b"X%20Y";
    let url_string = get_external_file_system_root_uri_string(&origin_url, mount_name);
    assert_eq!("filesystem:http://foo/external/X%2520Y/", url_string);
}

/// `Convert`: a file error through a net error, and back.
fn convert(error: FileError) -> FileError {
    net_error_to_file_error(file_error_to_net_error(error))
}

// base::File::Error should be the same when converted to a net::Error and back
// again.
#[test]
fn file_error_to_net_error_and_back_again() {
    let converts_correctly = [
        FileError::OK,
        FileError::FAILED,
        FileError::EXISTS,
        FileError::NOT_FOUND,
        FileError::ACCESS_DENIED,
        FileError::TOO_MANY_OPENED,
        FileError::NO_MEMORY,
        FileError::NO_SPACE,
        FileError::INVALID_OPERATION,
        FileError::ABORT,
        FileError::INVALID_URL,
    ];
    for error in converts_correctly {
        assert_eq!(error, convert(error), "error={error:?}");
    }

    // These errors don't convert back to themselves. This test documents the
    // current situation, but these will ideally be fixed with b/325848400.
    assert_eq!(FileError::FAILED, convert(FileError::IN_USE));
    assert_eq!(FileError::FAILED, convert(FileError::NOT_A_DIRECTORY));
    assert_eq!(FileError::ACCESS_DENIED, convert(FileError::SECURITY));
    assert_eq!(FileError::FAILED, convert(FileError::NOT_A_FILE));
    assert_eq!(FileError::FAILED, convert(FileError::NOT_EMPTY));
    assert_eq!(FileError::FAILED, convert(FileError::IO));
}
