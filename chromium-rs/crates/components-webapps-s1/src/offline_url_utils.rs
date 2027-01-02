// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reading_list/core/offline_url_utils.{h,cc}`.
//!
//! The paths are `std::path::PathBuf`s. The MD5 digests come from an
//! `ObsoletePrimitives` that the caller supplies, as in the C++ where
//! `crypto::obsolete::Md5` calls the library.

use std::path::{Path, PathBuf};

use crypto_obsolete_s1::md5::Md5;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use url_s2::gurl::GURL;

/// `reading_list::OfflineFileType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfflineFileType {
    /// `OFFLINE_TYPE_HTML`.
    Html = 0,
    /// `OFFLINE_TYPE_PDF`.
    Pdf = 1,
}

/// `kOfflineDirectory`.
const OFFLINE_DIRECTORY: &str = "Offline";
/// `kMainPageFileName`.
const MAIN_PAGE_FILE_NAME: &str = "page.html";
/// `kPDFFileName`.
const PDF_FILE_NAME: &str = "file.pdf";

/// `base::HexEncodeLower`.
fn hex_encode_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `reading_list::Md5AsHexForOfflineUrlUtils`: the lowercase hex MD5 of `url`.
pub fn md5_as_hex_for_offline_url_utils(md5: &dyn ObsoletePrimitives, url: &[u8]) -> String {
    hex_encode_lower(&Md5::hash(md5, url))
}

/// `reading_list::OfflineRootDirectoryPath`: `profile_path/Offline`.
pub fn offline_root_directory_path(profile_path: &Path) -> PathBuf {
    profile_path.join(OFFLINE_DIRECTORY)
}

/// `reading_list::OfflineURLAbsolutePathFromRelativePath`.
pub fn offline_url_absolute_path_from_relative_path(
    profile_path: &Path,
    relative_path: &Path,
) -> PathBuf {
    offline_root_directory_path(profile_path).join(relative_path)
}

/// `reading_list::OfflineURLDirectoryID`: the lowercase hex MD5 of the spec of
/// `url`. It names the directory of the offline copy.
pub fn offline_url_directory_id(md5: &dyn ObsoletePrimitives, url: &GURL) -> String {
    md5_as_hex_for_offline_url_utils(md5, url.spec())
}

/// `reading_list::OfflineURLDirectoryAbsolutePath`.
pub fn offline_url_directory_absolute_path(
    md5: &dyn ObsoletePrimitives,
    profile_path: &Path,
    url: &GURL,
) -> PathBuf {
    offline_url_absolute_path_from_relative_path(
        profile_path,
        Path::new(&offline_url_directory_id(md5, url)),
    )
}

/// `reading_list::OfflinePagePath`: the directory of `url` and the file name
/// of `file_type` in it, relative to the offline root.
pub fn offline_page_path(
    md5: &dyn ObsoletePrimitives,
    url: &GURL,
    file_type: OfflineFileType,
) -> PathBuf {
    let directory = PathBuf::from(offline_url_directory_id(md5, url));
    match file_type {
        OfflineFileType::Html => directory.join(MAIN_PAGE_FILE_NAME),
        OfflineFileType::Pdf => directory.join(PDF_FILE_NAME),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::primitives::HashState;
    use url_parse_s1::gurl;

    /// The MD5 of `http://www.google.com/test`, as the C++ test gives it.
    const GOOGLE_TEST_MD5: &str = "0090071ef710946a1263c276284bb3b8";
    const GOOGLE_TEST_URL: &str = "http://www.google.com/test";

    /// The MD5 digest of `input`, as RFC 1321 defines it. The test primitives
    /// call it, so the expected values of the C++ tests are checked against a
    /// real digest.
    fn md5_reference(input: &[u8]) -> [u8; 16] {
        const SHIFTS: [u32; 64] = [
            7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, //
            5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, //
            4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, //
            6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
        ];
        let constants: Vec<u32> = (0..64)
            .map(|i| ((i as f64 + 1.0).sin().abs() * 4_294_967_296.0) as u32)
            .collect();
        let mut state: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
        let mut message = input.to_vec();
        let bit_length = (input.len() as u64).wrapping_mul(8);
        message.push(0x80);
        while message.len() % 64 != 56 {
            message.push(0);
        }
        message.extend_from_slice(&bit_length.to_le_bytes());
        for block in message.chunks_exact(64) {
            let words: Vec<u32> = block
                .chunks_exact(4)
                .map(|word| u32::from_le_bytes([word[0], word[1], word[2], word[3]]))
                .collect();
            let [mut a, mut b, mut c, mut d] = state;
            for i in 0..64 {
                let (mix, index) = match i / 16 {
                    0 => ((b & c) | (!b & d), i),
                    1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                    2 => (b ^ c ^ d, (3 * i + 5) % 16),
                    _ => (c ^ (b | !d), (7 * i) % 16),
                };
                let sum = mix
                    .wrapping_add(a)
                    .wrapping_add(constants[i])
                    .wrapping_add(words[index]);
                a = d;
                d = c;
                c = b;
                b = b.wrapping_add(sum.rotate_left(SHIFTS[i]));
            }
            state[0] = state[0].wrapping_add(a);
            state[1] = state[1].wrapping_add(b);
            state[2] = state[2].wrapping_add(c);
            state[3] = state[3].wrapping_add(d);
        }
        let mut digest = [0u8; 16];
        for (chunk, word) in digest.chunks_exact_mut(4).zip(state) {
            chunk.copy_from_slice(&word.to_le_bytes());
        }
        digest
    }

    /// An MD5 in progress. The test primitives return one from `md5_start`.
    #[derive(Clone)]
    struct Md5Accumulator(Vec<u8>);

    impl HashState for Md5Accumulator {
        fn update(&mut self, data: &[u8]) {
            self.0.extend_from_slice(data);
        }

        fn finish(&mut self) -> Vec<u8> {
            md5_reference(&self.0).to_vec()
        }

        fn digest_size(&self) -> usize {
            16
        }

        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(self.clone())
        }
    }

    /// The primitives of these tests. Only MD5 is used.
    struct TestPrimitives;

    impl ObsoletePrimitives for TestPrimitives {
        fn sha1_start(&self) -> Box<dyn HashState> {
            panic!("SHA-1 is not used by these tests")
        }

        fn md5_start(&self) -> Box<dyn HashState> {
            Box::new(Md5Accumulator(Vec::new()))
        }

        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn crypto_s1::primitives::HmacState> {
            panic!("HMAC-SHA1 is not used by these tests")
        }
    }

    #[test]
    fn offline_root_directory_path_test() {
        let profile_path = Path::new("profile_path");
        assert_eq!(
            offline_root_directory_path(profile_path),
            Path::new("profile_path").join("Offline")
        );
        assert_eq!(
            offline_root_directory_path(profile_path).to_str(),
            Some("profile_path/Offline")
        );
    }

    #[test]
    fn offline_url_directory_id_test() {
        let url = gurl(GOOGLE_TEST_URL);
        let directory_id = offline_url_directory_id(&TestPrimitives, &url);
        assert_eq!(GOOGLE_TEST_MD5, directory_id);
    }

    #[test]
    fn offline_url_directory_absolute_path_test() {
        let profile_path = Path::new("profile_path");
        let url = gurl(GOOGLE_TEST_URL);
        let offline_directory =
            offline_url_directory_absolute_path(&TestPrimitives, profile_path, &url);
        assert_eq!(
            offline_directory.to_str(),
            Some("profile_path/Offline/0090071ef710946a1263c276284bb3b8")
        );
    }

    #[test]
    fn absolute_path_for_relative_path_test() {
        let profile_path = Path::new("profile_path");
        let relative_path = Path::new("relative").join("path");
        let absolute_path =
            offline_url_absolute_path_from_relative_path(profile_path, &relative_path);
        assert_eq!(
            absolute_path.to_str(),
            Some("profile_path/Offline/relative/path")
        );
    }

    #[test]
    fn offline_page_path_test() {
        let url = gurl(GOOGLE_TEST_URL);
        let offline_page = offline_page_path(&TestPrimitives, &url, OfflineFileType::Html);
        assert_eq!(
            offline_page.to_str(),
            Some("0090071ef710946a1263c276284bb3b8/page.html")
        );
        let offline_page = offline_page_path(&TestPrimitives, &url, OfflineFileType::Pdf);
        assert_eq!(
            offline_page.to_str(),
            Some("0090071ef710946a1263c276284bb3b8/file.pdf")
        );
    }

    #[test]
    fn md5_hex_is_lowercase() {
        assert_eq!(hex_encode_lower(&[0xAB, 0x0F]), "ab0f");
    }
}
