// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/public/stream_type.{h,cc}`.

use std::fmt;

use crate::types::StreamKind;

/// `feed::StreamType`: selects the stream. The default is the unknown stream.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StreamType {
    kind: StreamKind,
}

impl StreamType {
    /// `explicit StreamType(StreamKind k)`.
    pub const fn new(kind: StreamKind) -> Self {
        Self { kind }
    }

    /// `IsForYou()`.
    pub fn is_for_you(&self) -> bool {
        self.kind == StreamKind::ForYou
    }

    /// `IsValid()`.
    pub fn is_valid(&self) -> bool {
        self.kind != StreamKind::Unknown
    }

    /// `GetKind()`.
    pub fn get_kind(&self) -> StreamKind {
        self.kind
    }

    /// `ToString()`: a human-readable name, for debugging.
    pub fn to_string_name(&self) -> &'static str {
        match self.kind {
            StreamKind::Unknown => "Unknown",
            StreamKind::ForYou => "ForYou",
        }
    }
}

impl fmt::Display for StreamType {
    /// `operator<<(std::ostream&, const StreamType&)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.to_string_name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ports stream_type_unittest.cc.
    #[test]
    fn identity_test() {
        let for_you = StreamType::new(StreamKind::ForYou);
        let unknown = StreamType::default();

        assert!(for_you.is_for_you());
        assert!(for_you.is_valid());

        assert!(!unknown.is_for_you());
        assert!(!unknown.is_valid());
    }

    #[test]
    fn string_test() {
        let for_you = StreamType::new(StreamKind::ForYou);
        let unknown = StreamType::default();

        assert_eq!(for_you.to_string_name(), "ForYou");
        assert_eq!(unknown.to_string_name(), "Unknown");
    }
}
