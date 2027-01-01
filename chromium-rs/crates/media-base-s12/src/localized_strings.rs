// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/localized_strings.h` and `localized_strings.cc`: the
//! text of the messages that the media code shows, from a provider that the
//! embedder sets.
//!
//! The C++ provider is one global function pointer. Here it is kept per thread,
//! as the rules of this port ask for global state. A thread that has not set a
//! provider gets empty text.
//!
//! Only the messages of the Linux and ChromeOS builds are listed. The Windows
//! and Android messages are left out.

use std::cell::Cell;

/// `MessageId`: the messages of the media code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageId {
    /// The name of the default audio device.
    DefaultAudioDeviceName = 0,
}

/// `LocalizedStringProvider`: returns the text of a message, as UTF-16 code
/// units.
pub type LocalizedStringProvider = fn(MessageId) -> Vec<u16>;

thread_local! {
    static PROVIDER: Cell<Option<LocalizedStringProvider>> = const { Cell::new(None) };
}

/// `media::SetLocalizedStringProvider`.
pub fn set_localized_string_provider(func: Option<LocalizedStringProvider>) {
    PROVIDER.with(|provider| provider.set(func));
}

/// `media::GetLocalizedStringUTF8`: the text as UTF-8. Unpaired surrogates
/// become U+FFFD.
pub fn get_localized_string_utf8(message_id: MessageId) -> String {
    String::from_utf16_lossy(&get_localized_string_utf16(message_id))
}

/// `media::GetLocalizedStringUTF16`: the text, or empty text if no provider is
/// set.
pub fn get_localized_string_utf16(message_id: MessageId) -> Vec<u16> {
    match PROVIDER.with(Cell::get) {
        Some(provider) => provider(message_id),
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(message_id: MessageId) -> Vec<u16> {
        match message_id {
            MessageId::DefaultAudioDeviceName => "Default".encode_utf16().collect(),
        }
    }

    #[test]
    fn empty_without_provider() {
        assert!(get_localized_string_utf16(MessageId::DefaultAudioDeviceName).is_empty());
        assert!(get_localized_string_utf8(MessageId::DefaultAudioDeviceName).is_empty());
    }

    #[test]
    fn uses_the_provider() {
        set_localized_string_provider(Some(provider));
        assert_eq!(
            get_localized_string_utf8(MessageId::DefaultAudioDeviceName),
            "Default"
        );
        assert_eq!(
            get_localized_string_utf16(MessageId::DefaultAudioDeviceName),
            "Default".encode_utf16().collect::<Vec<u16>>()
        );
        set_localized_string_provider(None);
    }

    #[test]
    fn unpaired_surrogate_becomes_replacement_character() {
        fn broken(_: MessageId) -> Vec<u16> {
            vec![0x61, 0xD800]
        }
        set_localized_string_provider(Some(broken));
        assert_eq!(
            get_localized_string_utf8(MessageId::DefaultAudioDeviceName),
            "a\u{FFFD}"
        );
        set_localized_string_provider(None);
    }
}
