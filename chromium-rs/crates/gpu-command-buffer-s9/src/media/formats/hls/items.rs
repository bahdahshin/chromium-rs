// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/formats/hls/items.h` and `items.cc`.
//!
//! An item is a lexical item of an HLS manifest, which has been given a type
//! from its context but is not yet parsed or validated.

use media_formats_s2::parse_status::ParseStatus;
use media_formats_s2::source_string::SourceLineIterator;
use net_disk_cache_s3::media::formats::hls::tag_name::{parse_tag_name, TagName};
use sql_s2::hls_source_string::SourceString;

/// `TagItem`: a tag that is known or unknown, but not a comment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TagItem<'a> {
    name: Option<TagName>,
    content_or_name: Option<SourceString<'a>>,
    line_number: usize,
}

impl<'a> TagItem<'a> {
    /// `TagItem::CreateUnknown(name)`: a tag that is not known. Its name is
    /// kept in place of the content.
    pub fn create_unknown(name: SourceString<'a>) -> Self {
        let line_number = name.line();
        Self {
            name: None,
            content_or_name: Some(name),
            line_number,
        }
    }

    /// `TagItem::CreateEmpty(name, line_number)`: a known tag with no content.
    pub fn create_empty(name: TagName, line_number: usize) -> Self {
        Self {
            name: Some(name),
            content_or_name: None,
            line_number,
        }
    }

    /// `TagItem::Create(name, content)`: a known tag with content.
    pub fn create(name: TagName, content: SourceString<'a>) -> Self {
        let line_number = content.line();
        Self {
            name: Some(name),
            content_or_name: Some(content),
            line_number,
        }
    }

    /// `GetName()`: the name of a known tag, or `None` for an unknown tag.
    pub fn get_name(&self) -> Option<TagName> {
        self.name
    }

    /// `GetLineNumber()`.
    pub fn get_line_number(&self) -> usize {
        self.line_number
    }

    /// `GetContent()`: the content of a known tag. An unknown tag, or a tag
    /// with no content, gives `None`.
    pub fn get_content(&self) -> Option<SourceString<'a>> {
        if self.name.is_some() {
            self.content_or_name
        } else {
            None
        }
    }
}

/// `UriItem`: a URI. It only corresponds to a line-level URI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UriItem<'a> {
    pub content: SourceString<'a>,
}

/// `LineItem`: `std::variant<TagItem, UriItem>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineItem<'a> {
    Tag(TagItem<'a>),
    Uri(UriItem<'a>),
}

/// `GetTagItem(tag)`: determines whether a tag (without its leading '#') is
/// known or unknown.
fn get_tag_item(tag: SourceString<'_>) -> TagItem<'_> {
    // Tags that include content have the name separated by a colon.
    let bytes = tag.str();
    let colon_index = bytes.iter().position(|&b| b == b':');

    // Extract name and content. `npos` is `usize::MAX`, which the substring
    // operations clamp to the end of the string.
    let name_str = tag.substr(0, colon_index.unwrap_or(usize::MAX));
    let content = colon_index.map(|index| tag.substr(index.saturating_add(1), usize::MAX));

    // Tag names are ASCII. A name that is not UTF-8 cannot be one of them.
    let name = std::str::from_utf8(name_str.str())
        .ok()
        .and_then(parse_tag_name);
    match name {
        Some(name) => match content {
            Some(content) => TagItem::create(name, content),
            None => TagItem::create_empty(name, tag.line()),
        },
        None => TagItem::create_unknown(name_str),
    }
}

/// `GetNextLineItem(src)`: returns the next line-level item from the source
/// text. Empty lines and comments are skipped.
pub fn get_next_line_item<'a>(
    src: &mut SourceLineIterator<'a>,
) -> Result<LineItem<'a>, ParseStatus> {
    loop {
        let mut line = src.next_line()?;

        // Empty lines are permitted, but ignored.
        if line.str().is_empty() {
            continue;
        }

        // Tags and comments start with '#'.
        if line.str().first() == Some(&b'#') {
            line.consume(1);

            // All tags begin with "EXT", otherwise it's a comment.
            if line.str().starts_with(b"EXT") {
                return Ok(LineItem::Tag(get_tag_item(line)));
            }
            continue;
        }

        // If not empty, tag, or comment, it must be a URI. This line may
        // contain leading, trailing, or interior whitespace, but that is the
        // URI parser's responsibility.
        return Ok(LineItem::Uri(UriItem { content: line }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use media_formats_s2::parse_status::ParseStatusCode;
    use net_disk_cache_s3::media::formats::hls::tag_name::{CommonTagName, MediaPlaylistTagName};

    /// One expected result of `GetNextLineItem`, as in the C++ test.
    enum Expect {
        /// `ExpectTag` and `ExpectEmptyTag`: a known tag, with its content as
        /// (line, column, text) when it has content.
        Tag(TagName, usize, Option<(usize, usize, &'static str)>),
        /// `ExpectUnknownTag`: an unknown tag with its name, which starts at
        /// column 2 (after the '#').
        Unknown(usize, &'static str),
        /// `ExpectUri`.
        Uri(usize, usize, &'static str),
        /// `base::unexpected(code)`.
        Err(ParseStatusCode),
    }

    fn parts(s: SourceString<'_>) -> (usize, usize, &[u8]) {
        (s.line(), s.column(), s.str())
    }

    fn expect_tag(name: TagName, line: usize, col: usize, content: &'static str) -> Expect {
        Expect::Tag(name, line, Some((line, col, content)))
    }

    fn check(source: &str, expectations: &[Expect]) {
        let mut line_iter = SourceLineIterator::new(source.as_bytes());
        for expectation in expectations {
            let result = get_next_line_item(&mut line_iter);
            match expectation {
                Expect::Tag(name, line, content) => {
                    let Ok(LineItem::Tag(tag)) = result else {
                        panic!("expected a tag, got {result:?}");
                    };
                    assert_eq!(tag.get_name(), Some(*name));
                    assert_eq!(tag.get_line_number(), *line);
                    match (content, tag.get_content()) {
                        (None, None) => {}
                        (Some((line, col, text)), Some(actual)) => {
                            assert_eq!(parts(actual), (*line, *col, text.as_bytes()));
                        }
                        (expected, actual) => {
                            panic!("content: expected {expected:?}, got {actual:?}")
                        }
                    }
                }
                Expect::Unknown(line, name) => {
                    let Ok(LineItem::Tag(tag)) = result else {
                        panic!("expected an unknown tag, got {result:?}");
                    };
                    assert_eq!(tag.get_name(), None);
                    assert_eq!(tag.get_line_number(), *line);
                    assert_eq!(tag.get_content(), None);
                    // The name is kept in place of the content.
                    let kept = tag.content_or_name.map(parts);
                    assert_eq!(kept, Some((*line, 2, name.as_bytes())));
                }
                Expect::Uri(line, col, text) => {
                    let Ok(LineItem::Uri(uri)) = result else {
                        panic!("expected a URI, got {result:?}");
                    };
                    assert_eq!(parts(uri.content), (*line, *col, text.as_bytes()));
                }
                Expect::Err(code) => {
                    let Err(error) = result else {
                        panic!("expected an error, got {result:?}");
                    };
                    assert_eq!(error.code(), Some(*code));
                }
            }
        }
    }

    #[test]
    fn get_next_line_item1() {
        let manifest = "#EXTM3U\n\
            \n\
            #ExTm3U\n\
            # EXTM3U\n\
            #EXTasdf\n\
            ##Comment\n\
            EXTM3U\n\
            \r\n\
            # Comment\n\
            http://www.example.com\n\
            ../media.m3u8\n\
            foobar.jpg\n\
            \x20video about food.mov\r\n\
            uri_with_{$variable}.mov\r\n\
            #EXT-X-VERSION:7\n\
            #EXT-X-VERSION:\n\
            #EXT-X-VERSION\n\
            #EXT-X-VERSION-FOO\n\
            #EXTINF:1234,\t\n";

        let expectations = [
            Expect::Tag(CommonTagName::M3u.to_tag_name(), 1, None),
            Expect::Unknown(5, "EXTasdf"),
            // Lines without leading # should be considered URIs.
            Expect::Uri(7, 1, "EXTM3U"),
            Expect::Uri(10, 1, "http://www.example.com"),
            Expect::Uri(11, 1, "../media.m3u8"),
            Expect::Uri(12, 1, "foobar.jpg"),
            // Whitespace is not allowed here, but that's not this function's
            // responsibility.
            Expect::Uri(13, 1, " video about food.mov"),
            // Variable substitution is not this function's responsibility.
            Expect::Uri(14, 1, "uri_with_{$variable}.mov"),
            expect_tag(CommonTagName::XVersion.to_tag_name(), 15, 16, "7"),
            expect_tag(CommonTagName::XVersion.to_tag_name(), 16, 16, ""),
            Expect::Tag(CommonTagName::XVersion.to_tag_name(), 17, None),
            Expect::Unknown(18, "EXT-X-VERSION-FOO"),
            expect_tag(MediaPlaylistTagName::Inf.to_tag_name(), 19, 9, "1234,\t"),
            Expect::Err(ParseStatusCode::ReachedEOF),
            Expect::Err(ParseStatusCode::ReachedEOF),
        ];
        check(manifest, &expectations);
    }

    #[test]
    fn get_next_line_item_accept_missing_eol() {
        let manifest = "#EXTM3U";
        let expectations = [
            Expect::Tag(CommonTagName::M3u.to_tag_name(), 1, None),
            Expect::Err(ParseStatusCode::ReachedEOF),
        ];
        check(manifest, &expectations);
    }

    #[test]
    fn get_next_line_item2() {
        let manifest = "#EXTM3U\nhttps://ww\rw.example.com\n#EXT-X-VERSION:3\n";
        let expectations = [
            Expect::Tag(CommonTagName::M3u.to_tag_name(), 1, None),
            Expect::Err(ParseStatusCode::InvalidEOL),
            Expect::Err(ParseStatusCode::InvalidEOL),
        ];
        check(manifest, &expectations);
    }

    #[test]
    fn get_next_line_item4() {
        let manifest = "#EXTM3U\r";
        let expectations = [
            Expect::Err(ParseStatusCode::InvalidEOL),
            Expect::Err(ParseStatusCode::InvalidEOL),
        ];
        check(manifest, &expectations);
    }

    #[test]
    fn get_next_line_item5() {
        let manifest = "\n";
        let expectations = [
            Expect::Err(ParseStatusCode::ReachedEOF),
            Expect::Err(ParseStatusCode::ReachedEOF),
        ];
        check(manifest, &expectations);
    }
}
