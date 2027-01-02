// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The update channel of an isolated web app, from
//! `components/webapps/isolated_web_apps/types/update_channel.h` and `.cc`.

use std::fmt;
use std::sync::OnceLock;

use chromium_base::strings::is_string_utf8;

/// C++ `web_app::UpdateChannel`: a non-empty UTF-8 channel name.
///
/// The name is compared as bytes, as `std::string` is compared.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UpdateChannel {
    name: String,
}

impl UpdateChannel {
    /// C++ `UpdateChannel::default_channel`: the channel named "default".
    pub fn default_channel() -> &'static UpdateChannel {
        static DEFAULT_CHANNEL: OnceLock<UpdateChannel> = OnceLock::new();
        DEFAULT_CHANNEL.get_or_init(|| UpdateChannel {
            name: String::from("default"),
        })
    }

    /// C++ `UpdateChannel::Create`. Returns `None` where the C++ returns the
    /// `std::monostate` error: the input is empty or is not UTF-8. The check
    /// is `base::IsStringUTF8`, which also refuses noncharacters.
    pub fn create(input: &[u8]) -> Option<UpdateChannel> {
        if input.is_empty() || !is_string_utf8(input) {
            return None;
        }
        let name = String::from_utf8(input.to_vec()).ok()?;
        Some(UpdateChannel { name })
    }

    /// C++ `UpdateChannel::ToString`: the name of the channel.
    pub fn as_str(&self) -> &str {
        &self.name
    }
}

/// C++ `PrintTo`: writes the name of the channel.
impl fmt::Display for UpdateChannel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_accepts_non_empty_utf8() {
        let channel = UpdateChannel::create(b"beta").unwrap();
        assert_eq!("beta", channel.as_str());
        assert_eq!("beta", channel.to_string());
    }

    #[test]
    fn create_rejects_empty_and_invalid_utf8() {
        assert_eq!(None, UpdateChannel::create(b""));
        assert_eq!(None, UpdateChannel::create(&[0xff, 0x61]));
        // A noncharacter is not accepted by base::IsStringUTF8.
        assert_eq!(None, UpdateChannel::create("a\u{fffe}".as_bytes()));
    }

    #[test]
    fn default_channel_is_default() {
        assert_eq!("default", UpdateChannel::default_channel().as_str());
    }

    #[test]
    fn ordering_is_by_name() {
        let a = UpdateChannel::create(b"a").unwrap();
        let b = UpdateChannel::create(b"b").unwrap();
        assert!(a < b);
        assert_ne!(a, b);
        assert_eq!(a, a.clone());
    }
}
