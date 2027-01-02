// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::clipboard_util::internal::ExtractURLFromURLFileContents`: reads the URL
//! of a Windows `.url` shortcut file. The contents are bytes, as the C++ file
//! contents are a `std::string`.

/// `kMaximumParsableFileSize`: larger files have no URL.
pub const MAXIMUM_PARSABLE_FILE_SIZE: usize = 16_384;

/// Returns the six characters that `base::TRIM_WHITESPACE` removes from a
/// `std::string`.
fn is_trim_byte(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0B | 0x0C)
}

/// Trims the whitespace of `base::TrimWhitespaceASCII` from both ends.
fn trim_whitespace(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|&byte| !is_trim_byte(byte))
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|&byte| !is_trim_byte(byte))
        .map_or(start, |last| last + 1);
    &bytes[start..end.max(start)]
}

/// `ExtractURLFromURLFileContents`. Returns the value of the `URL` key in the
/// `[InternetShortcut]` section, or an empty vector if there is none.
pub fn extract_url_from_url_file_contents(file_contents: &[u8]) -> Vec<u8> {
    if file_contents.len() > MAXIMUM_PARSABLE_FILE_SIZE {
        return Vec::new();
    }

    // The file is in .ini format. The URL is in the [InternetShortcut] section,
    // as the value of the "URL" key.
    const INTERNET_SHORTCUT: &[u8] = b"[InternetShortcut]";
    const URL_KEY: &[u8] = b"URL=";

    // Split the contents into lines, trim them, and drop the empty ones.
    let lines: Vec<&[u8]> = file_contents
        .split(|&byte| byte == b'\r' || byte == b'\n')
        .map(trim_whitespace)
        .filter(|line| !line.is_empty())
        .collect();

    // Look for the [InternetShortcut] section.
    let Some(section_start) = lines.iter().position(|&line| line == INTERNET_SHORTCUT) else {
        return Vec::new();
    };

    for line in &lines[section_start + 1..] {
        // A '[' starts a new section, so there is no URL in this section.
        if line.first() == Some(&b'[') {
            return Vec::new();
        }
        // URLs can contain '=', so look for the prefix rather than splitting.
        if let Some(value) = line.strip_prefix(URL_KEY) {
            return value.to_vec();
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extract(contents: &str) -> Vec<u8> {
        extract_url_from_url_file_contents(contents.as_bytes())
    }

    #[test]
    fn empty() {
        assert_eq!(extract(""), Vec::<u8>::new());
    }

    #[test]
    fn basic() {
        let file_contents = "\n[InternetShortcut]\nURL=http://www.google.com/\n  ";
        assert_eq!(extract(file_contents), b"http://www.google.com/".to_vec());
    }

    #[test]
    fn missing_internet_shortcut_section() {
        let file_contents = "\n[SomethingElse]\nURL=http://www.google.com/\n  ";
        assert_eq!(extract(file_contents), Vec::<u8>::new());
    }

    #[test]
    fn missing_url_key() {
        let file_contents = "\n[InternetShortcut]\nProp3=19,2\n  ";
        assert_eq!(extract(file_contents), Vec::<u8>::new());
    }

    #[test]
    fn real() {
        let file_contents = "\n[DEFAULT]\nBASEURL=http://www.google.com/\n\
            [{000214A0-0000-0000-C000-000000000046}]\nProp3=19,2\n\
            [InternetShortcut]\nIDList=\nURL=http://www.google.com/\n\
            IconFile=http://www.google.com/favicon.ico\nIconIndex=1\nHotKey=0\n  ";
        assert_eq!(extract(file_contents), b"http://www.google.com/".to_vec());
    }

    #[test]
    fn url_has_equals() {
        let file_contents = "\n[InternetShortcut]\nURL=https://www.google.com/search?q=search\n  ";
        assert_eq!(
            extract(file_contents),
            b"https://www.google.com/search?q=search".to_vec()
        );
    }

    #[test]
    fn malformed_two_internet_shortcut_sections_first_has_url() {
        // The first URL is found before the second section header.
        let file_contents =
            "\n[InternetShortcut]\nURL=http://www.google.com/\n[InternetShortcut]\n  ";
        assert_eq!(extract(file_contents), b"http://www.google.com/".to_vec());
    }

    #[test]
    fn malformed_two_internet_shortcut_sections_second_has_url() {
        // The second section header ends the first, empty section.
        let file_contents =
            "\n[InternetShortcut]\n[InternetShortcut]\nURL=http://www.google.com/\n  ";
        assert_eq!(extract(file_contents), Vec::<u8>::new());
    }

    #[test]
    fn malformed_two_urls() {
        let file_contents =
            "\n[InternetShortcut]\nURL=http://www.google.com/\nURL=http://www.youtube.com/\n  ";
        // The first URL line wins.
        assert_eq!(extract(file_contents), b"http://www.google.com/".to_vec());
    }

    #[test]
    fn file_larger_than_the_maximum_has_no_url() {
        let mut file_contents = String::from("[InternetShortcut]\nURL=http://a.com/\n");
        file_contents.push_str(&" ".repeat(MAXIMUM_PARSABLE_FILE_SIZE));
        assert_eq!(extract(&file_contents), Vec::<u8>::new());
    }

    #[test]
    fn value_bytes_that_are_not_utf8_are_kept() {
        let mut contents = b"[InternetShortcut]\r\nURL=http://a.com/\xff\xfe\r\n".to_vec();
        contents.push(b' ');
        assert_eq!(
            extract_url_from_url_file_contents(&contents),
            b"http://a.com/\xff\xfe".to_vec()
        );
    }
}
