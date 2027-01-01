// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/drive/drive_api_util.{h,cc}`.
//!
//! Strings from Drive are bytes, since a C++ `std::string` may hold any bytes.
//! The MD5 hash is `crypto::obsolete::Md5`, which needs the primitives of the
//! caller, so the functions that hash take an [`ObsoletePrimitives`] argument.
//! The RE2 pattern of `CanonicalizeResourceId` is matched by hand.

use std::io::{ErrorKind, Read};
use std::path::Path;

use chromium_base::strings::hex_encode;
use crypto_obsolete_s1::md5::Md5;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

// Google Apps MIME types.
pub const GOOGLE_DOCUMENT_MIME_TYPE: &str = "application/vnd.google-apps.document";
pub const GOOGLE_DRAWING_MIME_TYPE: &str = "application/vnd.google-apps.drawing";
pub const GOOGLE_PRESENTATION_MIME_TYPE: &str = "application/vnd.google-apps.presentation";
pub const GOOGLE_SPREADSHEET_MIME_TYPE: &str = "application/vnd.google-apps.spreadsheet";
pub const GOOGLE_TABLE_MIME_TYPE: &str = "application/vnd.google-apps.table";
pub const GOOGLE_FORM_MIME_TYPE: &str = "application/vnd.google-apps.form";
pub const GOOGLE_MAP_MIME_TYPE: &str = "application/vnd.google-apps.map";
pub const GOOGLE_SITE_MIME_TYPE: &str = "application/vnd.google-apps.site";
pub const DRIVE_FOLDER_MIME_TYPE: &str = "application/vnd.google-apps.folder";
pub const ENCRYPTED_MIME_TYPE: &str = "application/vnd.google-gsuite.encrypted";
pub const EMAIL_LAYOUTS_MIME_TYPE: &str = "application/vnd.google-apps.mail-layout";
pub const DRIVE_PROJECT_MIME_TYPE: &str = "application/vnd.google-apps.project";

/// The MIME type and the file extension of each known hosted document type.
const HOSTED_DOCUMENT_KINDS: [(&str, &str); 10] = [
    (GOOGLE_DOCUMENT_MIME_TYPE, ".gdoc"),
    (GOOGLE_SPREADSHEET_MIME_TYPE, ".gsheet"),
    (GOOGLE_PRESENTATION_MIME_TYPE, ".gslides"),
    (GOOGLE_DRAWING_MIME_TYPE, ".gdraw"),
    (GOOGLE_TABLE_MIME_TYPE, ".gtable"),
    (GOOGLE_FORM_MIME_TYPE, ".gform"),
    (GOOGLE_MAP_MIME_TYPE, ".gmaps"),
    (GOOGLE_SITE_MIME_TYPE, ".gsite"),
    (EMAIL_LAYOUTS_MIME_TYPE, ".gmaillayout"),
    (DRIVE_PROJECT_MIME_TYPE, ".gprj"),
];

/// The extension of a hosted document of a type that is not known.
const UNKNOWN_HOSTED_DOCUMENT_EXTENSION: &str = ".glink";

/// The size of the buffer that `get_md5_digest` reads with: 512 kB.
const MD5_DIGEST_BUFFER_SIZE: usize = 512 * 1024;

/// `base::kWhitespaceUTF16`: the Unicode whitespace of `base/strings`.
const WHITESPACE_UTF16: [u16; 25] = [
    0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x20, // ASCII whitespace.
    0x85, 0xA0, 0x1680, 0x2000, 0x2001, 0x2002, 0x2003, 0x2004, 0x2005, 0x2006, 0x2007, 0x2008,
    0x2009, 0x200A, 0x2028, 0x2029, 0x202F, 0x205F, 0x3000,
];

fn is_whitespace_utf16(unit: u16) -> bool {
    WHITESPACE_UTF16.contains(&unit)
}

/// `'"'` in UTF-16.
const QUOTE_UTF16: u16 = b'"' as u16;
/// `'-'` in UTF-16.
const MINUS_UTF16: u16 = b'-' as u16;

/// `MakeMd5HasherForDriveApi()`.
pub fn make_md5_hasher_for_drive_api(primitives: &dyn ObsoletePrimitives) -> Md5 {
    Md5::new(primitives)
}

/// `EscapeQueryStringValue(str)`: puts a backslash before each `'` and `\`.
pub fn escape_query_string_value(text: &[u8]) -> Vec<u8> {
    let mut result = Vec::with_capacity(text.len());
    for &byte in text {
        if byte == b'\\' || byte == b'\'' {
            result.push(b'\\');
        }
        result.push(byte);
    }
    result
}

/// The index of the first unit from `from` on that is not whitespace.
fn find_first_not_of_whitespace(query: &[u16], from: usize) -> Option<usize> {
    query
        .iter()
        .enumerate()
        .skip(from)
        .find(|(_, &unit)| !is_whitespace_utf16(unit))
        .map(|(index, _)| index)
}

/// The index of the first unit from `from` on that is whitespace or `"`.
fn find_first_delimiter(query: &[u16], from: usize) -> Option<usize> {
    query
        .iter()
        .enumerate()
        .skip(from)
        .find(|(_, &unit)| is_whitespace_utf16(unit) || unit == QUOTE_UTF16)
        .map(|(index, _)| index)
}

/// The index of the first `"` from `from` on.
fn find_quote(query: &[u16], from: usize) -> Option<usize> {
    query
        .iter()
        .enumerate()
        .skip(from)
        .find(|(_, &unit)| unit == QUOTE_UTF16)
        .map(|(index, _)| index)
}

/// `TranslateQuery(original_query)`: builds a search query for Drive API v2 from
/// the text that the user typed. Supports a regular word, words that are all
/// needed, a word with a leading `-` that is excluded, and a quoted phrase. Empty
/// tokens are ignored.
pub fn translate_query(original_query: &[u8]) -> String {
    // The text is converted to UTF-16 first, so that non-ASCII white space is
    // handled. Bytes that are not UTF-8 become U+FFFD, as in `base::UTF8ToUTF16`.
    let query: Vec<u16> = String::from_utf8_lossy(original_query)
        .encode_utf16()
        .collect();

    let mut result = String::new();
    let mut index = find_first_not_of_whitespace(&query, 0);
    while let Some(mut position) = index {
        let is_exclusion = query.get(position) == Some(&MINUS_UTF16);
        if is_exclusion {
            position += 1;
        }
        if position == query.len() {
            // The token is a lone '-', which is ignored.
            index = find_first_not_of_whitespace(&query, position);
            continue;
        }

        let (token, next_index) = if query.get(position) == Some(&QUOTE_UTF16) {
            // A quoted query. If the closing quote is missing, the rest of the text
            // is one token, as a fallback.
            let begin_token = position + 1;
            let end_token = find_quote(&query, begin_token).unwrap_or(query.len());
            let token = query.get(begin_token..end_token).unwrap_or_default();
            (token, end_token + 1)
        } else {
            let end_token = find_first_delimiter(&query, position).unwrap_or(query.len());
            let token = query.get(position..end_token).unwrap_or_default();
            (token, end_token)
        };
        index = find_first_not_of_whitespace(&query, next_index);

        if token.is_empty() {
            // An empty token is ignored.
            continue;
        }
        if !result.is_empty() {
            // Two or more tokens are joined with "and".
            result.push_str(" and ");
        }
        // "fullText" covers the title, the description and the content.
        let token_text = String::from_utf16_lossy(token);
        let escaped = escape_query_string_value(token_text.as_bytes());
        result.push_str(if is_exclusion { "not " } else { "" });
        result.push_str("fullText contains '");
        // The escaped bytes are UTF-8, since only ASCII bytes were added.
        result.push_str(&String::from_utf8_lossy(&escaped));
        result.push('\'');
    }
    result
}

/// `CanonicalizeResourceId(resource_id)`: an ID in the old WAPI format starts with
/// a prefix such as `document:` or `document%3A`. The prefix is removed, and the
/// rest is returned. Any other ID is returned unchanged.
pub fn canonicalize_resource_id(resource_id: &[u8]) -> Vec<u8> {
    // Pattern: ^[a-z-]+(?::|%3A)([\w-]+)$
    let unchanged = || resource_id.to_vec();
    let Some(separator) = resource_id
        .iter()
        .position(|&byte| byte == b':' || byte == b'%')
    else {
        return unchanged();
    };
    let (prefix, rest) = resource_id.split_at(separator);
    if prefix.is_empty()
        || !prefix
            .iter()
            .all(|&byte| byte.is_ascii_lowercase() || byte == b'-')
    {
        return unchanged();
    }
    let tail = match rest.strip_prefix(b":") {
        Some(tail) => tail,
        None => match rest.strip_prefix(b"%3A") {
            Some(tail) => tail,
            None => return unchanged(),
        },
    };
    if tail.is_empty()
        || !tail
            .iter()
            .all(|&byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        return unchanged();
    }
    tail.to_vec()
}

/// `GetMd5Digest(file_path)`: the lower case hex MD5 digest of the content of the
/// file. Returns an empty string if the file cannot be opened or read.
pub fn get_md5_digest(file_path: &Path, primitives: &dyn ObsoletePrimitives) -> String {
    let Ok(mut file) = std::fs::File::open(file_path) else {
        return String::new();
    };
    let mut md5 = make_md5_hasher_for_drive_api(primitives);
    let mut buffer = vec![0u8; MD5_DIGEST_BUFFER_SIZE];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => md5.update(buffer.get(..read).unwrap_or_default()),
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return String::new(),
        }
    }
    hex_encode(&md5.finish()).to_ascii_lowercase()
}

/// `IsKnownHostedDocumentMimeType(mime_type)`.
pub fn is_known_hosted_document_mime_type(mime_type: &[u8]) -> bool {
    HOSTED_DOCUMENT_KINDS
        .iter()
        .any(|(kind_mime_type, _)| kind_mime_type.as_bytes() == mime_type)
}

/// `FilePath::Extension()` of a base name: the extension with its dot, or nothing.
/// It follows `base::FilePath`: a name that starts with a dot is an extension, and
/// a common double extension such as `.tar.gz` is one extension.
fn extension_of_base_name(base: &[u8]) -> &[u8] {
    // "." and ".." have no extension.
    if base == b"." || base == b".." {
        return &[];
    }
    let Some(last_dot) = base.iter().rposition(|&byte| byte == b'.') else {
        return &[];
    };
    if last_dot == 0 {
        return base;
    }
    let penultimate_dot = base
        .get(..last_dot)
        .and_then(|head| head.iter().rposition(|&byte| byte == b'.'));
    let Some(penultimate_dot) = penultimate_dot else {
        return base.get(last_dot..).unwrap_or_default();
    };
    // The rest of the name after the penultimate dot, as in the C++.
    let after_penultimate = base.get(penultimate_dot + 1..).unwrap_or_default();
    if after_penultimate.eq_ignore_ascii_case(b"user.js") {
        return base.get(penultimate_dot..).unwrap_or_default();
    }
    let after_last_dot = base.get(last_dot + 1..).unwrap_or_default();
    let gap = last_dot - penultimate_dot;
    if is_common_double_extension_suffix(after_last_dot) && gap > 1 && gap <= 5 {
        return base.get(penultimate_dot..).unwrap_or_default();
    }
    base.get(last_dot..).unwrap_or_default()
}

/// The second part of a common double extension, such as `gz` in `.tar.gz`.
fn is_common_double_extension_suffix(extension: &[u8]) -> bool {
    const SUFFIXES: [&[u8]; 9] = [
        b"bz", b"bz2", b"gz", b"lz", b"lzma", b"lzo", b"xz", b"z", b"zst",
    ];
    SUFFIXES
        .iter()
        .any(|suffix| extension.eq_ignore_ascii_case(suffix))
}

/// `HasHostedDocumentExtension(path)`: whether the file name of `path` has the
/// extension of a known hosted document type, or the extension of an unknown one.
pub fn has_hosted_document_extension(path: &Path) -> bool {
    let Some(base_name) = path.file_name() else {
        return false;
    };
    let base = base_name.as_encoded_bytes();
    let extension = extension_of_base_name(base);
    HOSTED_DOCUMENT_KINDS
        .iter()
        .any(|(_, kind_extension)| kind_extension.as_bytes() == extension)
        || extension == UNKNOWN_HOSTED_DOCUMENT_EXTENSION.as_bytes()
}

/// `IsEncryptedMimeType(mime_type)`: whether the MIME type starts with the type of
/// an encrypted (Google Drive CSE) file.
pub fn is_encrypted_mime_type(mime_type: &[u8]) -> bool {
    mime_type.starts_with(ENCRYPTED_MIME_TYPE.as_bytes())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crypto_s1::primitives::HashState;

    use super::*;

    /// A reference MD5 (RFC 1321) for the tests. The tests check it against the
    /// digest that the C++ test expects, so it is not trusted on its own.
    #[derive(Clone, Default)]
    struct ReferenceMd5 {
        data: Vec<u8>,
    }

    fn md5_reference(message: &[u8]) -> Vec<u8> {
        const SHIFTS: [u32; 64] = [
            7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, //
            5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, //
            4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, //
            6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
        ];
        let constants: Vec<u32> = (0..64)
            .map(|i| ((f64::from(i) + 1.0).sin().abs() * 4_294_967_296.0) as u32)
            .collect();
        let mut state: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
        let mut padded = message.to_vec();
        let bit_length = (message.len() as u64).wrapping_mul(8);
        padded.push(0x80);
        while padded.len() % 64 != 56 {
            padded.push(0);
        }
        padded.extend_from_slice(&bit_length.to_le_bytes());
        for chunk in padded.chunks_exact(64) {
            let words: Vec<u32> = chunk
                .chunks_exact(4)
                .map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
                .collect();
            let [mut a, mut b, mut c, mut d] = state;
            for i in 0..64 {
                let (f, g) = match i / 16 {
                    0 => ((b & c) | (!b & d), i),
                    1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                    2 => (b ^ c ^ d, (3 * i + 5) % 16),
                    _ => (c ^ (b | !d), (7 * i) % 16),
                };
                let f = f
                    .wrapping_add(a)
                    .wrapping_add(constants[i])
                    .wrapping_add(words[g]);
                a = d;
                d = c;
                c = b;
                b = b.wrapping_add(f.rotate_left(SHIFTS[i]));
            }
            state[0] = state[0].wrapping_add(a);
            state[1] = state[1].wrapping_add(b);
            state[2] = state[2].wrapping_add(c);
            state[3] = state[3].wrapping_add(d);
        }
        state.iter().flat_map(|word| word.to_le_bytes()).collect()
    }

    fn hex_lower(bytes: &[u8]) -> String {
        hex_encode(bytes).to_ascii_lowercase()
    }

    impl HashState for ReferenceMd5 {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }
        fn finish(&mut self) -> Vec<u8> {
            md5_reference(&self.data)
        }
        fn digest_size(&self) -> usize {
            16
        }
        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(self.clone())
        }
    }

    struct Md5Primitives;

    impl ObsoletePrimitives for Md5Primitives {
        fn sha1_start(&self) -> Box<dyn HashState> {
            panic!("SHA-1 is not used by these tests")
        }
        fn md5_start(&self) -> Box<dyn HashState> {
            Box::new(ReferenceMd5::default())
        }
        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn crypto_s1::primitives::HmacState> {
            panic!("HMAC is not used by these tests")
        }
    }

    /// A file in the temporary folder, removed when the test ends.
    struct TempFile(PathBuf);

    impl TempFile {
        fn new(name: &str, content: &[u8]) -> Self {
            let path = std::env::temp_dir().join(format!(
                "components_mirroring_s1_drive_{}_{}",
                std::process::id(),
                name
            ));
            std::fs::write(&path, content).expect("write the test file");
            Self(path)
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn escape_query_string_value_cases() {
        assert_eq!(b"abcde".as_slice(), escape_query_string_value(b"abcde"));
        assert_eq!(b"\\'".as_slice(), escape_query_string_value(b"'"));
        assert_eq!(
            b"\\'abcde\\'".as_slice(),
            escape_query_string_value(b"'abcde'")
        );
        assert_eq!(b"\\\\".as_slice(), escape_query_string_value(b"\\"));
        assert_eq!(b"\\\\\\'".as_slice(), escape_query_string_value(b"\\'"));
    }

    #[test]
    fn translate_query_cases() {
        assert_eq!("", translate_query(b""));
        assert_eq!("fullText contains 'dog'", translate_query(b"dog"));
        assert_eq!(
            "fullText contains 'dog' and fullText contains 'cat'",
            translate_query(b"dog cat")
        );
        assert_eq!("not fullText contains 'cat'", translate_query(b"-cat"));
        assert_eq!(
            "fullText contains 'dog cat'",
            translate_query(b"\"dog cat\"")
        );
        // Full-width white space (U+3000) separates the words too.
        assert_eq!(
            "fullText contains 'dog' and fullText contains 'cat'",
            translate_query("dog\u{3000}cat".as_bytes())
        );
        // A quoted text that is not closed is one token, as a fallback.
        assert_eq!("fullText contains 'dog cat'", translate_query(b"\"dog cat"));
        // A leading '-' on a quoted text excludes it.
        assert_eq!(
            "not fullText contains 'dog cat'",
            translate_query(b"-\"dog cat\"")
        );
        // Empty tokens are ignored.
        assert_eq!("", translate_query(b"-"));
        assert_eq!("", translate_query(b"\"\""));
        assert_eq!("", translate_query(b"-\"\""));
        assert_eq!("", translate_query(b"\"\"\"\""));
        assert_eq!("", translate_query(b"\"\" \"\""));
        assert_eq!("fullText contains 'dog'", translate_query(b"\"\" dog \"\""));
    }

    #[test]
    fn translate_query_escapes_quotes_in_words() {
        assert_eq!("fullText contains 'it\\'s'", translate_query(b"it's"));
    }

    #[test]
    fn translate_query_replaces_invalid_utf8_like_utf8_to_utf16() {
        assert_eq!("fullText contains 'a\u{FFFD}b'", translate_query(b"a\xffb"));
    }

    #[test]
    fn canonicalize_resource_id_cases() {
        let resource_id = b"1YsCnrMxxgp7LDdtlFDt-WdtEIth89vA9inrILtvK-Ug";
        // A new style ID is unchanged.
        assert_eq!(
            resource_id.as_slice(),
            canonicalize_resource_id(resource_id)
        );
        // The prefixes of old style IDs are dropped.
        for prefix in [
            "document:",
            "spreadsheet:",
            "presentation:",
            "drawing:",
            "table:",
            "externalapp:",
        ] {
            let mut input = prefix.as_bytes().to_vec();
            input.extend_from_slice(resource_id);
            assert_eq!(resource_id.as_slice(), canonicalize_resource_id(&input));
        }
        // The encoded colon is dropped too.
        assert_eq!(
            b"abc".as_slice(),
            canonicalize_resource_id(b"document%3Aabc")
        );
        // Not matching the pattern: unchanged.
        assert_eq!(b"Doc:abc".as_slice(), canonicalize_resource_id(b"Doc:abc"));
        assert_eq!(b"doc:a b".as_slice(), canonicalize_resource_id(b"doc:a b"));
        assert_eq!(b"doc:".as_slice(), canonicalize_resource_id(b"doc:"));
    }

    #[test]
    fn reference_md5_matches_the_known_digests() {
        assert_eq!(
            "d41d8cd98f00b204e9800998ecf8427e",
            hex_lower(&md5_reference(b""))
        );
        assert_eq!(
            "900150983cd24fb0d6963f7d28e17f72",
            hex_lower(&md5_reference(b"abc"))
        );
    }

    #[test]
    fn get_md5_digest_reads_the_whole_file() {
        let file = TempFile::new("whole", b"abcdefghijklmnopqrstuvwxyz0123456789");
        assert_eq!(
            "6d2286301265512f019781cc0ce7a39f",
            get_md5_digest(&file.0, &Md5Primitives)
        );
    }

    #[test]
    fn get_md5_digest_reads_files_larger_than_the_buffer() {
        // More than the 512 kB buffer, so the file is read in several parts.
        let content: Vec<u8> = (0..(MD5_DIGEST_BUFFER_SIZE * 2 + 17))
            .map(|i| (i % 251) as u8)
            .collect();
        let file = TempFile::new("large", &content);
        assert_eq!(
            hex_lower(&md5_reference(&content)),
            get_md5_digest(&file.0, &Md5Primitives)
        );
    }

    #[test]
    fn get_md5_digest_of_an_empty_file() {
        let file = TempFile::new("empty", b"");
        assert_eq!(
            "d41d8cd98f00b204e9800998ecf8427e",
            get_md5_digest(&file.0, &Md5Primitives)
        );
    }

    #[test]
    fn get_md5_digest_of_a_missing_file_is_empty() {
        let path = std::env::temp_dir().join("components_mirroring_s1_no_such_file_drive");
        assert_eq!(String::new(), get_md5_digest(&path, &Md5Primitives));
    }

    #[test]
    fn has_hosted_document_extension_cases() {
        for name in [
            "xx.gdoc",
            "xx.gsheet",
            "xx.gslides",
            "xx.gdraw",
            "xx.gtable",
            "xx.gform",
            "xx.gmaps",
            "xx.gsite",
            "xx.glink",
        ] {
            assert!(has_hosted_document_extension(Path::new(name)), "{name}");
        }
        for name in ["xx.gdocs", "xx.docx", "xx.jpg", "xx.gmap"] {
            assert!(!has_hosted_document_extension(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn has_hosted_document_extension_follows_file_path_rules() {
        // A name that starts with a dot is its extension, as in FilePath.
        assert!(has_hosted_document_extension(Path::new(".gdoc")));
        // A double extension is one extension, so it is not a hosted type.
        assert!(!has_hosted_document_extension(Path::new(
            "xx.gz.gdoc.tar.gz"
        )));
        assert!(has_hosted_document_extension(Path::new("dir.d/xx.gdoc")));
    }

    #[test]
    fn known_hosted_document_mime_types() {
        assert!(is_known_hosted_document_mime_type(
            GOOGLE_DOCUMENT_MIME_TYPE.as_bytes()
        ));
        assert!(is_known_hosted_document_mime_type(
            DRIVE_PROJECT_MIME_TYPE.as_bytes()
        ));
        assert!(!is_known_hosted_document_mime_type(
            DRIVE_FOLDER_MIME_TYPE.as_bytes()
        ));
        assert!(!is_known_hosted_document_mime_type(b"text/plain"));
    }

    #[test]
    fn encrypted_mime_types() {
        assert!(is_encrypted_mime_type(ENCRYPTED_MIME_TYPE.as_bytes()));
        assert!(is_encrypted_mime_type(
            b"application/vnd.google-gsuite.encrypted; x"
        ));
        assert!(!is_encrypted_mime_type(b"application/pdf"));
    }
}
