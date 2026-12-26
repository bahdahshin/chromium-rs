// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/core/options_validation.h`:
//! checks the "extensible" options structs of the Mojo C API. Each such struct starts
//! with `struct_size`, and every other field is optional: a field is present when
//! `struct_size` covers it.
//!
//! The C++ reader takes a raw pointer, which must not be null or unaligned. A Rust
//! reference cannot be either, so those CHECKs are not in this port.

use std::marker::PhantomData;

/// The options structs: each has `struct_size` as its first member.
pub trait ExtensibleOptions {
    /// The `struct_size` member of the struct, as the caller set it.
    fn struct_size(&self) -> u32;
}

/// The smallest `struct_size` that is valid: the size of the field itself.
const MIN_STRUCT_SIZE: u32 = 4;

/// `GetSizeForReader`: 0 when `struct_size` is too small to be read, else the
/// `struct_size`, capped at the size of the struct.
pub fn get_size_for_reader<Options: ExtensibleOptions>(options: &Options) -> usize {
    let struct_size = options.struct_size();
    if struct_size < MIN_STRUCT_SIZE {
        return 0;
    }
    usize::try_from(struct_size)
        .unwrap_or(usize::MAX)
        .min(std::mem::size_of::<Options>())
}

/// `IsAligned<alignment>(pointer)`, for the alignment of `T`. A reference is always
/// aligned in Rust, so the reader checks it only as a debug assertion.
pub fn is_aligned<T>(value: &T) -> bool {
    let address = std::ptr::from_ref(value) as usize;
    address.is_multiple_of(std::mem::align_of::<T>())
}

/// `mojo_legacy::core::UserOptionsReader<Options>`.
pub struct UserOptionsReader<'a, Options: ExtensibleOptions> {
    // None when `struct_size` is too small to be read.
    options: Option<&'a Options>,
    _marker: PhantomData<Options>,
}

impl<'a, Options: ExtensibleOptions> UserOptionsReader<'a, Options> {
    /// Reads `options`. A `struct_size` below 4 makes the reader invalid, as in C++.
    pub fn new(options: &'a Options) -> Self {
        debug_assert!(is_aligned(options));
        let valid = get_size_for_reader(options) != 0;
        Self {
            options: valid.then_some(options),
            _marker: PhantomData,
        }
    }

    pub fn is_valid(&self) -> bool {
        self.options.is_some()
    }

    /// The options, or `None` if the reader is not valid. C++ DCHECKs validity here.
    pub fn options(&self) -> Option<&'a Options> {
        self.options
    }

    /// Whether the options have a member at `offset` of `size` bytes. This compares
    /// with `struct_size` only, as C++ does, and assumes that `offset` and `size`
    /// come from the layout of the struct. False if the reader is not valid.
    pub fn has_member(&self, offset: usize, size: usize) -> bool {
        let Some(options) = self.options else {
            return false;
        };
        let end = u64::try_from(offset)
            .unwrap_or(u64::MAX)
            .saturating_add(u64::try_from(size).unwrap_or(u64::MAX));
        u64::from(options.struct_size()) >= end
    }
}

/// `MOJO_LEGACY_OPTIONS_STRUCT_HAS_MEMBER(Options, member, reader)`: whether the
/// options of `reader` have `member`. The field's size is taken from the reader's
/// options, which are only looked at, never read as data.
#[macro_export]
macro_rules! options_struct_has_member {
    ($options:ty, $member:ident, $reader:expr) => {{
        let reader = &$reader;
        match reader.options() {
            Some(options) => reader.has_member(
                std::mem::offset_of!($options, $member),
                std::mem::size_of_val(&options.$member),
            ),
            None => false,
        }
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The test options struct. Its layout matches the C struct in the C++ test.
    #[repr(C, align(8))]
    #[derive(Clone, Copy, Debug, Default)]
    struct TestOptions {
        struct_size: u32,
        flags: u32,
        member1: u32,
        member2: u32,
    }

    impl ExtensibleOptions for TestOptions {
        fn struct_size(&self) -> u32 {
            self.struct_size
        }
    }

    const SIZE_OF_TEST_OPTIONS: u32 = std::mem::size_of::<TestOptions>() as u32;

    #[test]
    fn size_of_test_options_is_16() {
        assert_eq!(16, std::mem::size_of::<TestOptions>());
    }

    #[test]
    fn valid() {
        {
            let options = TestOptions {
                struct_size: SIZE_OF_TEST_OPTIONS,
                ..TestOptions::default()
            };
            let reader = UserOptionsReader::new(&options);
            assert!(reader.is_valid());
            assert!(options_struct_has_member!(TestOptions, flags, reader));
            assert!(options_struct_has_member!(TestOptions, member1, reader));
            assert!(options_struct_has_member!(TestOptions, member2, reader));
        }
        {
            // `struct_size` covers only the first 8 bytes: `struct_size` and nothing else.
            let options = TestOptions {
                struct_size: (std::mem::offset_of!(TestOptions, struct_size)
                    + std::mem::size_of::<u32>()) as u32,
                ..TestOptions::default()
            };
            let reader = UserOptionsReader::new(&options);
            assert!(reader.is_valid());
            assert!(!options_struct_has_member!(TestOptions, flags, reader));
            assert!(!options_struct_has_member!(TestOptions, member1, reader));
            assert!(!options_struct_has_member!(TestOptions, member2, reader));
        }
        {
            // `struct_size` covers `flags` and not the members after it.
            let options = TestOptions {
                struct_size: (std::mem::offset_of!(TestOptions, flags) + std::mem::size_of::<u32>())
                    as u32,
                ..TestOptions::default()
            };
            let reader = UserOptionsReader::new(&options);
            assert!(reader.is_valid());
            assert!(options_struct_has_member!(TestOptions, flags, reader));
            assert!(!options_struct_has_member!(TestOptions, member1, reader));
            assert!(!options_struct_has_member!(TestOptions, member2, reader));
        }
        {
            // A `struct_size` past the end of the struct: the members are all present.
            let options = TestOptions {
                struct_size: SIZE_OF_TEST_OPTIONS + 1,
                ..TestOptions::default()
            };
            let reader = UserOptionsReader::new(&options);
            assert!(reader.is_valid());
            assert!(options_struct_has_member!(TestOptions, flags, reader));
            assert!(options_struct_has_member!(TestOptions, member1, reader));
            assert!(options_struct_has_member!(TestOptions, member2, reader));
        }
        {
            let options = TestOptions {
                struct_size: SIZE_OF_TEST_OPTIONS + 4,
                ..TestOptions::default()
            };
            let reader = UserOptionsReader::new(&options);
            assert!(reader.is_valid());
            assert!(options_struct_has_member!(TestOptions, flags, reader));
            assert!(options_struct_has_member!(TestOptions, member1, reader));
            assert!(options_struct_has_member!(TestOptions, member2, reader));
        }
    }

    #[test]
    fn invalid() {
        // A size too small to hold the size field itself.
        for i in 0..std::mem::size_of::<u32>() {
            let options = TestOptions {
                struct_size: i as u32,
                ..TestOptions::default()
            };
            let reader = UserOptionsReader::new(&options);
            assert!(!reader.is_valid(), "{i}");
            assert!(reader.options().is_none());
            assert!(!options_struct_has_member!(TestOptions, flags, reader));
        }
    }
}
