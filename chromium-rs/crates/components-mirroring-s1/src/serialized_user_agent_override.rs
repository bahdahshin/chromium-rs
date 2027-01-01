// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sessions/core/serialized_user_agent_override.{h,cc}`.
//!
//! The strings are bytes, since a C++ `std::string` may hold any bytes.
//! `EstimateMemoryUsage` follows the C++ rule for a string: nothing for a short
//! string stored inline, otherwise the capacity plus one. The inline size used
//! here is the 22 bytes of libc++ on 64-bit systems. This value was not compared
//! with the C++ headers, and the capacity of a Rust `Vec` is not the capacity of
//! a C++ string.

/// Longest string that libc++ keeps inline (short string optimization).
const SHORT_STRING_CAPACITY: usize = 22;

/// Records a user-agent override and possibly user agent client hints, for
/// session and tab restore.
///
/// See also `blink::UserAgentOverride`, which this is a dependency-breaking
/// representation of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SerializedUserAgentOverride {
    /// The override of the User-Agent string. Empty means no override. If it is
    /// not empty, it is used as the user agent for the navigation entries of the
    /// tab.
    pub ua_string_override: Vec<u8>,
    /// The override of the user-agent client hints. Its format depends on the
    /// user, since content encodes it with `blink::UserAgentMetadata::Marshal()`.
    /// It is `None` if `ua_string_override` is empty.
    pub opaque_ua_metadata_override: Option<Vec<u8>>,
}

/// The heap use of a string, estimated as `EstimateMemoryUsage(std::string)`.
fn string_memory_usage(bytes: &[u8], capacity: usize) -> usize {
    if bytes.len() <= SHORT_STRING_CAPACITY {
        0
    } else {
        capacity.saturating_add(1)
    }
}

impl SerializedUserAgentOverride {
    /// `UserAgentOnly(ua)`: sets only the User-Agent string, with no client hints.
    pub fn user_agent_only(ua: &[u8]) -> Self {
        Self {
            ua_string_override: ua.to_vec(),
            opaque_ua_metadata_override: None,
        }
    }

    /// `EstimateMemoryUsage()`: the heap use of the two strings.
    pub fn estimate_memory_usage(&self) -> usize {
        let ua = string_memory_usage(&self.ua_string_override, self.ua_string_override.capacity());
        let metadata = self
            .opaque_ua_metadata_override
            .as_ref()
            .map_or(0, |metadata| {
                string_memory_usage(metadata, metadata.capacity())
            });
        ua.saturating_add(metadata)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_agent_only_sets_no_client_hints() {
        let override_value = SerializedUserAgentOverride::user_agent_only(b"Agent/1.0");
        assert_eq!(b"Agent/1.0".as_slice(), override_value.ua_string_override);
        assert_eq!(None, override_value.opaque_ua_metadata_override);
    }

    #[test]
    fn default_is_empty() {
        let default_value = SerializedUserAgentOverride::default();
        assert!(default_value.ua_string_override.is_empty());
        assert_eq!(None, default_value.opaque_ua_metadata_override);
        assert_eq!(0, default_value.estimate_memory_usage());
    }

    #[test]
    fn short_strings_are_inline() {
        let short = SerializedUserAgentOverride::user_agent_only(b"short");
        assert_eq!(0, short.estimate_memory_usage());
    }

    #[test]
    fn long_strings_count_their_capacity() {
        let long_ua = vec![b'a'; 100];
        let value = SerializedUserAgentOverride {
            ua_string_override: long_ua.clone(),
            opaque_ua_metadata_override: Some(long_ua.clone()),
        };
        let expected = long_ua.capacity() + 1 + long_ua.capacity() + 1;
        assert_eq!(expected, value.estimate_memory_usage());
    }

    #[test]
    fn clone_and_compare() {
        let value = SerializedUserAgentOverride {
            ua_string_override: b"ua\xff".to_vec(),
            opaque_ua_metadata_override: Some(vec![0, 1, 2]),
        };
        assert_eq!(value, value.clone());
    }
}
