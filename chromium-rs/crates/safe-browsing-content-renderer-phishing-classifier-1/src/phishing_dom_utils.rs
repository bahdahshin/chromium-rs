// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Checks whether a frame's document may be sent to phishing detection.
//!
//! The C++ function reads a `blink::WebLocalFrame`. This version takes the
//! few values it reads as plain data, so that the decision can be tested
//! without Blink.

/// Result of [`can_perform_phishing_detection`]. Values match the C++ enum
/// `PhishingProcessStatus`. The C++ `kMaxValue` sentinel is not ported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhishingProcessStatus {
    Valid = 0,
    InvalidUrlFormat = 1,
    InvalidDomLoader = 2,
}

/// The parts of a frame that the check reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameState<'a> {
    /// The URL of the document, as its spec string. It is parsed with
    /// `url_parse_s1::gurl`, as the C++ `GURL` is.
    pub document_url: &'a str,
    /// The HTTP method of the document loader, or `None` if the frame has no
    /// document loader.
    pub document_loader_http_method: Option<&'a str>,
}

/// Decides whether a frame's document may be used for phishing detection.
///
/// `frame` is `None` when the C++ frame pointer is null. Only http and https
/// URLs that were loaded with GET are classified. The checks run in the same
/// order as the C++: first the frame, then the URL scheme, then the loader.
/// So a non-http URL is reported as an invalid URL even when the loader is
/// also missing.
pub fn can_perform_phishing_detection(frame: Option<&FrameState<'_>>) -> PhishingProcessStatus {
    let Some(frame) = frame else {
        return PhishingProcessStatus::InvalidDomLoader;
    };

    let url = url_parse_s1::gurl(frame.document_url);
    if !url.scheme_is_http_or_https() {
        return PhishingProcessStatus::InvalidUrlFormat;
    }

    // The C++ compares the method with "GET" exactly. A lowercase "get" is
    // rejected.
    match frame.document_loader_http_method {
        Some("GET") => PhishingProcessStatus::Valid,
        _ => PhishingProcessStatus::InvalidDomLoader,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_frame_is_invalid_dom_loader() {
        assert_eq!(
            can_perform_phishing_detection(None),
            PhishingProcessStatus::InvalidDomLoader
        );
    }

    #[test]
    fn scheme_is_compared_case_insensitively_as_gurl_does() {
        let frame = FrameState {
            document_url: "HTTPS://EXAMPLE.com/",
            document_loader_http_method: Some("GET"),
        };
        assert_eq!(
            can_perform_phishing_detection(Some(&frame)),
            PhishingProcessStatus::Valid
        );
    }

    #[test]
    fn non_http_scheme_is_invalid_url_even_without_loader() {
        let frame = FrameState {
            document_url: "file:///tmp/a.html",
            document_loader_http_method: None,
        };
        assert_eq!(
            can_perform_phishing_detection(Some(&frame)),
            PhishingProcessStatus::InvalidUrlFormat
        );
    }

    #[test]
    fn http_and_https_with_get_are_valid() {
        for url in ["http://example.com/", "https://example.com/"] {
            let frame = FrameState {
                document_url: url,
                document_loader_http_method: Some("GET"),
            };
            assert_eq!(
                can_perform_phishing_detection(Some(&frame)),
                PhishingProcessStatus::Valid
            );
        }
    }

    #[test]
    fn missing_loader_or_non_get_method_is_invalid_dom_loader() {
        let no_loader = FrameState {
            document_url: "https://example.com/",
            document_loader_http_method: None,
        };
        assert_eq!(
            can_perform_phishing_detection(Some(&no_loader)),
            PhishingProcessStatus::InvalidDomLoader
        );

        for method in ["POST", "get", "HEAD"] {
            let frame = FrameState {
                document_url: "https://example.com/",
                document_loader_http_method: Some(method),
            };
            assert_eq!(
                can_perform_phishing_detection(Some(&frame)),
                PhishingProcessStatus::InvalidDomLoader
            );
        }
    }
}
