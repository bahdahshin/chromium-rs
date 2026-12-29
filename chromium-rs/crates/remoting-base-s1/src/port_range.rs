// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port range policy for the host. Ports `remoting/base/port_range.{h,cc}`.

use std::fmt;

/// `PortRange`. A null range (both ports 0) allows all ports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PortRange {
    min_port: u16,
    max_port: u16,
}

/// The ASCII whitespace that `base::TrimWhitespaceASCII` removes.
fn is_base_ascii_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r')
}

impl PortRange {
    /// Creates a range. Returns `None` if the range is invalid. A valid range is
    /// either null (`min_port == 0 && max_port == 0`) or satisfies
    /// `0 < min_port <= max_port`.
    pub fn create(min_port: u16, max_port: u16) -> Option<PortRange> {
        let is_range_valid =
            (min_port == 0 && max_port == 0) || (min_port > 0 && min_port <= max_port);
        if !is_range_valid {
            return None;
        }
        Some(PortRange { min_port, max_port })
    }

    /// Parses a string of the form `<min_port>-<max_port>`, for example
    /// `12400-12409`. An empty string gives a null range. Unlike `create`,
    /// `0-0` is invalid. Returns `None` if parsing fails or the range is invalid.
    pub fn parse(port_range: &str) -> Option<PortRange> {
        if port_range.is_empty() {
            return Some(PortRange::default());
        }
        // Splits at the first '-' only, like base::SplitStringOnce.
        let (min_text, max_text) = port_range.split_once('-')?;
        let min_text = min_text.trim_matches(is_base_ascii_whitespace);
        let max_text = max_text.trim_matches(is_base_ascii_whitespace);
        let min_port: u32 = chromium_base::strings::string_to_int(min_text)?;
        let max_port: u32 = chromium_base::strings::string_to_int(max_text)?;
        if min_port == 0
            || min_port > u32::from(u16::MAX)
            || max_port == 0
            || max_port > u32::from(u16::MAX)
        {
            return None;
        }
        PortRange::create(min_port as u16, max_port as u16)
    }

    /// Returns true if the range is null (all ports allowed).
    pub fn is_null(&self) -> bool {
        self.min_port == 0 && self.max_port == 0
    }

    /// Minimum port number (inclusive). 0 if `is_null`.
    pub fn min_port(&self) -> u16 {
        self.min_port
    }

    /// Maximum port number (inclusive). 0 if `is_null`.
    pub fn max_port(&self) -> u16 {
        self.max_port
    }
}

impl fmt::Display for PortRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_null() {
            write!(f, "<no port range specified>")
        } else {
            write!(f, "[{}, {}]", self.min_port, self.max_port)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_empty() {
        let port_range = PortRange::parse("");
        assert!(port_range.is_some());
        assert!(port_range.is_some_and(|range| range.is_null()));
    }

    #[test]
    fn parse_valid() {
        let port_range = PortRange::parse("1-65535");
        assert!(port_range.is_some_and(|range| !range.is_null()
            && range.min_port() == 1
            && range.max_port() == 65535));

        let port_range = PortRange::parse(" 1 - 65535 ");
        assert!(port_range.is_some_and(|range| !range.is_null()
            && range.min_port() == 1
            && range.max_port() == 65535));

        let port_range = PortRange::parse("12400-12400");
        assert!(port_range.is_some_and(|range| !range.is_null()
            && range.min_port() == 12400
            && range.max_port() == 12400));
    }

    #[test]
    fn parse_invalid() {
        for text in [
            "-65535",
            "1-",
            "-",
            "-1-65535",
            "1--65535",
            "1-65535-",
            "0-65535",
            "0-0",
            "1-65536",
            "1-4294967295",
            "1foo-2bar",
            "10-1",
        ] {
            assert!(PortRange::parse(text).is_none(), "{text}");
        }
    }

    #[test]
    fn create() {
        assert!(PortRange::create(0, 0).is_some_and(|range| range.is_null()));
        assert!(PortRange::create(12400, 12409)
            .is_some_and(|range| range.min_port() == 12400 && range.max_port() == 12409));
        assert!(PortRange::create(12400, 12400).is_some());
        assert!(PortRange::create(100, 50).is_none());
        assert!(PortRange::create(0, 80).is_none());
        assert!(PortRange::create(80, 0).is_none());
        assert!(PortRange::create(1, 0).is_none());
    }

    #[test]
    fn output() {
        let port_range = PortRange::create(123, 456);
        let text = port_range
            .map(|range| range.to_string())
            .unwrap_or_default();
        assert!(text.contains("123") && text.contains("456"), "{text}");
    }

    #[test]
    fn equality() {
        let port_range_1 = PortRange::create(123, 456);
        let port_range_2 = PortRange::create(123, 456);
        let port_range_3 = PortRange::create(456, 789);
        assert!(port_range_1.is_some());
        assert_eq!(port_range_1, port_range_2);
        assert_ne!(port_range_1, port_range_3);
    }
}
