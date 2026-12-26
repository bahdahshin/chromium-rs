// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Part of `net/filter/filter_source_stream.{h,cc}`: the parsing of
//! `Content-Encoding` values.
//!
//! Not ported here: the `FilterSourceStream` class itself, and
//! `CreateDecodingSourceStream`. The class writes decoded bytes into the buffer
//! that a caller passes to `Read`. In this port that buffer is shared, and
//! `net_base_s4::io_buffer::IOBuffer` can only fill a shared buffer once, not
//! write it in pieces. The brotli, gzip and zstd source streams are also not
//! ported.

use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s1::source_stream_type::SourceStreamType;

/// `FilterSourceStream::ParseEncodingType`: the stream type for one
/// `Content-Encoding` token. The comparison ignores ASCII case.
pub fn parse_encoding_type(encoding: &str) -> SourceStreamType {
    match encoding.to_ascii_lowercase().as_str() {
        "" => SourceStreamType::None,
        "br" => SourceStreamType::Brotli,
        "deflate" => SourceStreamType::Deflate,
        "gzip" | "x-gzip" => SourceStreamType::Gzip,
        "zstd" => SourceStreamType::Zstd,
        _ => SourceStreamType::Unknown,
    }
}

/// `FilterSourceStream::GetContentEncodingTypes`: the decoding types of the
/// `Content-Encoding` headers, in the order they appear. Returns an empty
/// vector if there is no such header, if one is empty, or if an encoding is
/// unknown or identity. The raw body is then passed through.
pub fn get_content_encoding_types(headers: &HttpResponseHeaders) -> Vec<SourceStreamType> {
    let mut types = Vec::new();
    let mut iter: usize = 0;
    while let Some(type_bytes) = headers.enumerate_header(Some(&mut iter), b"Content-Encoding") {
        let type_text = String::from_utf8_lossy(type_bytes);
        let source_type = parse_encoding_type(&type_text);
        match source_type {
            SourceStreamType::Brotli
            | SourceStreamType::Deflate
            | SourceStreamType::Gzip
            | SourceStreamType::Zstd => types.push(source_type),
            // Identity encoding and unknown encodings pass the raw response
            // body through. Unknown encodings do not cancel the request; the user
            // sees malformed output.
            SourceStreamType::None | SourceStreamType::Unknown => return Vec::new(),
        }
    }
    types
}

#[cfg(test)]
mod tests {
    use chromium_base::time::Time;
    use http_util::assemble_raw_headers;
    use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
    use net_http_s1::http_status_code::HttpStatusCode;

    use super::*;

    /// Answers the header parser's questions with empty results. Content
    /// encodings do not need them.
    struct NoHeaderDeps;

    impl ResponseHeadersDeps for NoHeaderDeps {
        fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
            None
        }

        fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
            None
        }

        fn parse_content_type(
            &self,
            _value: &[u8],
            mime_type: &mut Vec<u8>,
            charset: &mut Vec<u8>,
            had_charset: &mut bool,
        ) {
            mime_type.clear();
            charset.clear();
            *had_charset = false;
        }

        fn cache_control_immutable_enabled(&self) -> bool {
            false
        }

        fn record_enumeration(
            &self,
            _histogram: &str,
            _sample: HttpStatusCode,
            _boundary: HttpStatusCode,
        ) {
        }
    }

    #[test]
    fn content_encoding_types_of_headers() {
        use SourceStreamType::{Brotli, Deflate, Gzip, Zstd};
        let cases: Vec<(&str, Vec<SourceStreamType>)> = vec![
            ("HTTP/1.1 200 OK\n", vec![]),
            (
                "HTTP/1.1 200 OK\nContent-Encoding: deflate\n",
                vec![Deflate],
            ),
            ("HTTP/1.1 200 OK\nContent-Encoding: gzip\n", vec![Gzip]),
            ("HTTP/1.1 200 OK\nContent-Encoding: x-gzip\n", vec![Gzip]),
            ("HTTP/1.1 200 OK\nContent-Encoding: br\n", vec![Brotli]),
            ("HTTP/1.1 200 OK\nContent-Encoding: zstd\n", vec![Zstd]),
            (
                "HTTP/1.1 200 OK\nContent-Encoding: br, gzip\n",
                vec![Brotli, Gzip],
            ),
            (
                "HTTP/1.1 200 OK\nContent-Encoding: gzip, br\n",
                vec![Gzip, Brotli],
            ),
            ("HTTP/1.1 200 OK\nContent-Encoding: unknown\n", vec![]),
            ("HTTP/1.1 200 OK\nContent-Encoding: identity\n", vec![]),
            ("HTTP/1.1 200 OK\nContent-Encoding: gzip, unknown\n", vec![]),
            (
                "HTTP/1.1 200 OK\nContent-Encoding:  gzip, br\n",
                vec![Gzip, Brotli],
            ),
            ("HTTP/1.1 200 OK\ncontent-encoding: GZip\n", vec![Gzip]),
            ("HTTP/1.1 200 OK\nContent-Encoding: BR\n", vec![Brotli]),
            (
                "HTTP/1.1 200 OK\nContent-Encoding: deflate, gzip, br\n",
                vec![Deflate, Gzip, Brotli],
            ),
        ];
        for (raw, expected) in cases {
            let headers =
                HttpResponseHeaders::new(&NoHeaderDeps, &assemble_raw_headers(raw.as_bytes()));
            assert_eq!(get_content_encoding_types(&headers), expected, "{raw:?}");
        }
    }
}
