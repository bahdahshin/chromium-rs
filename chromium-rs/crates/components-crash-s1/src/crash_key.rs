// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/crash/core/common/crash_key.h` and `crash_key.cc`.
//!
//! A crash key is a name with a value that a crash report records. The C++
//! header picks one of two implementations at build time. The Crashpad
//! annotation is the default here, because Linux and ChromeOS use Crashpad. The
//! Breakpad storage (CastOS) is in `crash_key_breakpad`, as `CrashKeyStringBreakpad`.
//!
//! Crash keys are meant to be `static`. `CrashKeyString::new()` is `const`, so a
//! key can be a `static` in Rust as well.

use std::sync::Mutex;

pub use crate::crash_key_crashpad::{
    get_crash_key_value, initialize_crash_keys, initialize_crash_keys_for_testing,
    reset_crash_keys_for_testing,
};

/// A crash key that a crash report records, as `crashpad::Annotation` is.
/// Annotations are shared between threads, so this trait is `Send + Sync`.
pub trait Annotation: Send + Sync {
    /// The name of the crash key.
    fn name(&self) -> &str;
    /// The value, or empty if it is not set.
    fn value(&self) -> Vec<u8>;
    fn is_set(&self) -> bool;
    /// Unsets the value.
    fn clear(&self);
    /// True if the value is a string (`crashpad::Annotation::Type::kString`).
    /// Only string annotations are written to the crash report as text.
    fn is_string(&self) -> bool {
        true
    }
}

/// The interface of a crash key that a `ScopedCrashKeyString` sets and clears.
pub trait CrashKeyLike {
    fn set(&self, value: &[u8]);
    fn clear(&self);
}

/// A crash key string with a name, and a value of at most `MAX_LENGTH` bytes.
/// Longer values are truncated.
///
/// The name must be a constant string, and the value should identify the
/// crash. Keep the key in a `static`, as in C++.
///
/// Example:
/// ```
/// use components_crash_s1::crash_key::CrashKeyString;
/// static URL_KEY: CrashKeyString<256> = CrashKeyString::new("url");
/// URL_KEY.set(b"https://example.com/");
/// ```
#[derive(Debug)]
pub struct CrashKeyString<const MAX_LENGTH: usize> {
    name: &'static str,
    value: Mutex<Option<Vec<u8>>>,
}

impl<const MAX_LENGTH: usize> CrashKeyString<MAX_LENGTH> {
    /// Creates a crash key that is not set.
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            value: Mutex::new(None),
        }
    }

    /// Sets the value, truncated to `MAX_LENGTH` bytes.
    pub fn set(&self, value: &[u8]) {
        let kept = value.get(..MAX_LENGTH).unwrap_or(value);
        *self.lock_value() = Some(kept.to_vec());
    }

    /// Unsets the value.
    pub fn clear(&self) {
        *self.lock_value() = None;
    }

    pub fn is_set(&self) -> bool {
        self.lock_value().is_some()
    }

    fn lock_value(&self) -> std::sync::MutexGuard<'_, Option<Vec<u8>>> {
        self.value
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl<const MAX_LENGTH: usize> Annotation for CrashKeyString<MAX_LENGTH> {
    fn name(&self) -> &str {
        self.name
    }

    fn value(&self) -> Vec<u8> {
        self.lock_value().clone().unwrap_or_default()
    }

    fn is_set(&self) -> bool {
        CrashKeyString::is_set(self)
    }

    fn clear(&self) {
        CrashKeyString::clear(self);
    }
}

impl<const MAX_LENGTH: usize> CrashKeyLike for CrashKeyString<MAX_LENGTH> {
    fn set(&self, value: &[u8]) {
        CrashKeyString::set(self, value);
    }

    fn clear(&self) {
        CrashKeyString::clear(self);
    }
}

/// Clears the crash key when it goes out of scope. It sets the key on creation.
///
/// Example:
/// ```
/// use components_crash_s1::crash_key::{CrashKeyString, ScopedCrashKeyString};
/// static KEY: CrashKeyString<32> = CrashKeyString::new("DoSomething-data");
/// let _scoper = ScopedCrashKeyString::new(&KEY, b"data");
/// ```
#[must_use]
pub struct ScopedCrashKeyString<'a, K: CrashKeyLike + ?Sized> {
    crash_key: &'a K,
}

impl<'a, K: CrashKeyLike + ?Sized> ScopedCrashKeyString<'a, K> {
    pub fn new(crash_key: &'a K, value: &[u8]) -> Self {
        crash_key.set(value);
        Self { crash_key }
    }
}

impl<K: CrashKeyLike + ?Sized> Drop for ScopedCrashKeyString<'_, K> {
    fn drop(&mut self) {
        self.crash_key.clear();
    }
}

/// Formats stack trace addresses as hexadecimal numbers, separated by spaces. The
/// result is at most `max_length` bytes. An address that does not fit is left
/// out together with the ones after it, so no address is cut.
///
/// This is `internal::FormatStackTrace()` in C++. The addresses are passed in,
/// because `base::debug::StackTrace` is not part of this port.
pub fn format_stack_trace(addresses: &[usize], max_length: usize) -> Vec<u8> {
    let mut value: Vec<u8> = Vec::new();
    for address in addresses {
        let address_as_string = format!("0x{address:x}");
        if value.len() + address_as_string.len() > max_length {
            break;
        }
        value.extend_from_slice(address_as_string.as_bytes());
        value.push(b' ');
    }
    if value.last() == Some(&b' ') {
        value.pop();
    }
    value
}

/// Formats the stack trace addresses as a string of hexadecimal numbers, and
/// sets them in `key`. See `format_stack_trace()`.
pub fn set_crash_key_string_to_stack_trace<const SIZE: usize>(
    key: &CrashKeyString<SIZE>,
    addresses: &[usize],
) {
    key.set(&format_stack_trace(addresses, SIZE));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_crash_key_string_sets_and_clears() {
        let key: CrashKeyString<32> = CrashKeyString::new("test-scope");
        assert!(!key.is_set());
        {
            let _scoper = ScopedCrashKeyString::new(&key, b"value");
            assert!(key.is_set());
            assert_eq!(key.value(), b"value".to_vec());
        }
        assert!(!key.is_set());
    }

    #[test]
    fn set_truncates_to_max_length() {
        let key: CrashKeyString<4> = CrashKeyString::new("short");
        key.set(b"abcdefgh");
        assert_eq!(key.value(), b"abcd".to_vec());
        key.clear();
        assert!(!key.is_set());
        assert!(key.value().is_empty());
    }

    #[test]
    fn format_stack_trace_limits() {
        let addresses = [0x0bad_beef, 0x7777_8888, 0xabc, 0xddeeff, 0x1234_5678];

        assert_eq!(format_stack_trace(&addresses, 3), Vec::<u8>::new());
        assert_eq!(format_stack_trace(&addresses, 16), b"0xbadbeef".to_vec());
        assert_eq!(
            format_stack_trace(&addresses, 30),
            b"0xbadbeef 0x77778888 0xabc".to_vec()
        );
        assert_eq!(
            format_stack_trace(&addresses, 128),
            b"0xbadbeef 0x77778888 0xabc 0xddeeff 0x12345678".to_vec()
        );
    }

    #[test]
    fn format_stack_trace_64_bit() {
        let addresses = [0xbaaa_abaa_aaba_usize, 0x1000_0000_0000_0000];

        assert_eq!(format_stack_trace(&addresses, 8), Vec::<u8>::new());
        assert_eq!(
            format_stack_trace(&addresses, 20),
            b"0xbaaaabaaaaba".to_vec()
        );
        assert_eq!(
            format_stack_trace(&addresses, 35),
            b"0xbaaaabaaaaba 0x1000000000000000".to_vec()
        );
    }

    #[test]
    fn format_stack_trace_empty() {
        assert_eq!(format_stack_trace(&[], 100), Vec::<u8>::new());
    }

    #[test]
    fn set_stack_trace_uses_given_addresses() {
        // The C++ test uses the live stack trace. Here the addresses are given.
        let key: CrashKeyString<1024> = CrashKeyString::new("test-trace");
        assert!(!key.is_set());
        set_crash_key_string_to_stack_trace(&key, &[0x10, 0x20]);
        assert!(key.is_set());
        assert_eq!(key.value(), b"0x10 0x20".to_vec());
    }

    #[test]
    fn c_array_of_keys_are_independent() {
        let keys: [CrashKeyString<8>; 3] = [
            CrashKeyString::new("test-1"),
            CrashKeyString::new("test-2"),
            CrashKeyString::new("test-3"),
        ];
        assert!(!keys[0].is_set());
        assert!(!keys[1].is_set());
        assert!(!keys[2].is_set());
        keys[1].set(b"test");
        assert!(!keys[0].is_set());
        assert!(keys[1].is_set());
        assert!(!keys[2].is_set());
    }

    #[test]
    fn crash_key_string_name_is_kept() {
        let key: CrashKeyString<8> = CrashKeyString::new("named");
        assert_eq!(Annotation::name(&key), "named");
    }
}
