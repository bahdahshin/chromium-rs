// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu::Mailbox`, `gpu::TracingImportance` and the mailbox name size.
//! From `gpu/command_buffer/common/mailbox.h` and `mailbox.cc`.

use std::cmp::Ordering;
use std::hash::{Hash, Hasher};

use third_party_api::crypto::SecureRandom;

/// `GL_MAILBOX_SIZE_CHROMIUM`, from gl2/gl2ext.h.
pub const GL_MAILBOX_SIZE_CHROMIUM: usize = 16;

/// Importance to use in tracing. Higher values get the memory cost attributed,
/// and equal values share the cost. We want the client to "win" over the
/// service, since the service is acting on its behalf.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum TracingImportance {
    #[default]
    NotOwner = 0,
    ServiceOwner = 1,
    ClientOwner = 2,
}

/// The bytes of a mailbox name, as signed bytes like the C++ `int8_t` array.
pub type Name = [i8; GL_MAILBOX_SIZE_CHROMIUM];

/// Index of the byte that holds the live flag.
const LIVE_MAILBOX_INDEX: usize = GL_MAILBOX_SIZE_CHROMIUM - 1;
/// The lowest bit of the last byte marks the mailbox as live (any bit would
/// work).
const LIVE_MAILBOX_FLAG: i8 = 0x1;

/// A mailbox is an unguessable name that references a SharedImage.
/// This name can be passed across processes permitting one process to share
/// a SharedImage with another. The mailbox name consists of a random
/// set of bytes, optionally with a checksum (in debug mode) to verify the
/// name is valid.
///
/// `Mailbox()` is the zero name, which is `Mailbox::default()`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mailbox {
    pub name: Name,
}

impl Mailbox {
    /// `Mailbox::FromVolatile`. Rust has no `volatile` qualifier: the caller
    /// copies the value out first, so this is a plain copy.
    pub fn from_volatile(other: &Mailbox) -> Mailbox {
        *other
    }

    /// `Mailbox::IsZero`.
    pub fn is_zero(&self) -> bool {
        self.name.iter().all(|&byte| byte == 0)
    }

    /// `Mailbox::SetZero`.
    pub fn set_zero(&mut self) {
        self.name = [0; GL_MAILBOX_SIZE_CHROMIUM];
    }

    /// `Mailbox::SetName`. The C++ `DCHECK` that the name is either zero or
    /// unchanged is not kept: it only fires on misuse in debug builds.
    pub fn set_name(&mut self, name: &Name) {
        self.name = *name;
    }

    /// `Mailbox::Generate`. The C++ version takes its bytes from
    /// `base::RandBytes`, which is a secure random source. This port takes the
    /// source as a parameter, so that the caller chooses it.
    pub fn generate(random: &dyn SecureRandom) -> Mailbox {
        let mut result = Mailbox::default();
        let mut bytes = [0u8; GL_MAILBOX_SIZE_CHROMIUM];
        random.fill(&mut bytes);
        for (dst, src) in result.name.iter_mut().zip(bytes) {
            *dst = src as i8;
        }
        // Ensure that the mailbox is non-zero.
        result.name[LIVE_MAILBOX_INDEX] |= LIVE_MAILBOX_FLAG;
        if cfg!(debug_assertions) {
            let mut value: i8 = 1;
            for &byte in result.name.iter().skip(1) {
                value ^= byte;
            }
            result.name[0] = value;
        }
        result
    }

    /// `Mailbox::Verify`. Checks the checksum in debug builds, as the C++ does
    /// with `NDEBUG` unset. Release builds always return true.
    pub fn verify(&self) -> bool {
        if cfg!(debug_assertions) {
            let mut value: i8 = 1;
            for &byte in &self.name {
                value ^= byte;
            }
            value == 0
        } else {
            true
        }
    }

    /// `Mailbox::ToU32`: the first four bytes of the name as a big-endian
    /// unsigned integer.
    pub fn to_u32(&self) -> u32 {
        let first = [
            self.name[0] as u8,
            self.name[1] as u8,
            self.name[2] as u8,
            self.name[3] as u8,
        ];
        u32::from_be_bytes(first)
    }

    /// `Mailbox::ToDebugString`: the bytes in hexadecimal, separated by colons.
    pub fn to_debug_string(&self) -> String {
        let mut text = String::new();
        for (index, &byte) in self.name.iter().enumerate() {
            if index > 0 {
                text.push(':');
            }
            text.push_str(&format!("{:02X}", byte as u8));
        }
        text
    }

    /// The name as unsigned bytes, the order that `memcmp` compares.
    fn unsigned_name(&self) -> [u8; GL_MAILBOX_SIZE_CHROMIUM] {
        self.name.map(|byte| byte as u8)
    }
}

impl PartialOrd for Mailbox {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// `Mailbox::operator<=>`. The bytes are compared as unsigned, as `memcmp`
/// does.
impl Ord for Mailbox {
    fn cmp(&self, other: &Self) -> Ordering {
        self.unsigned_name().cmp(&other.unsigned_name())
    }
}

/// `AbslHashValue` and `std::hash<gpu::Mailbox>`. The name is random bytes, so
/// the first four bytes are enough as a hash.
impl Hash for Mailbox {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u32(self.to_u32());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A random source that returns fixed bytes.
    struct FixedRandom(Vec<u8>);

    impl SecureRandom for FixedRandom {
        fn fill(&self, out: &mut [u8]) {
            for (dst, src) in out.iter_mut().zip(self.0.iter()) {
                *dst = *src;
            }
        }
    }

    #[test]
    fn default_is_zero() {
        let mailbox = Mailbox::default();
        assert!(mailbox.is_zero());
        assert_eq!(mailbox.name, [0i8; 16]);
    }

    #[test]
    fn set_zero_and_set_name() {
        let mut mailbox = Mailbox::default();
        let name: Name = [1; 16];
        mailbox.set_name(&name);
        assert!(!mailbox.is_zero());
        assert_eq!(mailbox.name, name);
        mailbox.set_zero();
        assert!(mailbox.is_zero());
    }

    #[test]
    fn to_u32_reads_first_four_bytes_big_endian() {
        let mut mailbox = Mailbox::default();
        mailbox.name[0] = 0x12;
        mailbox.name[1] = 0x34;
        mailbox.name[2] = 0x56;
        mailbox.name[3] = 0x78u8 as i8;
        assert_eq!(mailbox.to_u32(), 0x1234_5678);
        mailbox.name[0] = -1;
        assert_eq!(mailbox.to_u32() >> 24, 0xFF);
    }

    #[test]
    fn debug_string_is_hex_with_colons() {
        let mut mailbox = Mailbox::default();
        mailbox.name[0] = -1;
        mailbox.name[15] = 10;
        assert_eq!(
            mailbox.to_debug_string(),
            "FF:00:00:00:00:00:00:00:00:00:00:00:00:00:00:0A"
        );
    }

    #[test]
    fn ordering_compares_bytes_as_unsigned() {
        let mut low = Mailbox::default();
        low.name[0] = 1;
        let mut high = Mailbox::default();
        high.name[0] = -1; // 0xFF as unsigned.
        assert!(low < high);
        assert_eq!(low.cmp(&low), Ordering::Equal);
        assert_eq!(high.partial_cmp(&low), Some(Ordering::Greater));
    }

    #[test]
    fn generate_sets_live_flag_and_checksum() {
        let random = FixedRandom(vec![0x5A; 16]);
        let mailbox = Mailbox::generate(&random);
        assert!(!mailbox.is_zero());
        assert_eq!(mailbox.name[15] & LIVE_MAILBOX_FLAG, LIVE_MAILBOX_FLAG);
        assert!(mailbox.verify());
    }

    #[test]
    fn verify_fails_on_a_wrong_checksum() {
        let random = FixedRandom(vec![0x33; 16]);
        let mut mailbox = Mailbox::generate(&random);
        mailbox.name[5] ^= 0x10;
        if cfg!(debug_assertions) {
            assert!(!mailbox.verify());
        } else {
            assert!(mailbox.verify());
        }
    }

    #[test]
    fn tracing_importance_order() {
        assert!(TracingImportance::NotOwner < TracingImportance::ServiceOwner);
        assert!(TracingImportance::ServiceOwner < TracingImportance::ClientOwner);
        assert_eq!(TracingImportance::ClientOwner as i32, 2);
    }
}
