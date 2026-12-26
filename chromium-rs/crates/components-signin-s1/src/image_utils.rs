// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/zucchini/image_utils.h` and `image_utils.cc`.
//!
//! `LOG(ERROR)` in `IsImageSizeValid` is left out.

use std::fmt::{self, Display};
use std::ops::Deref;

use crate::buffer_view::{BufferRegion, ConstBufferView};
use crate::typed_value::TypedValue;

/// An offset in an executable image.
pub type OffsetT = u32;
/// The largest offset that an image can use.
pub const OFFSET_BOUND: OffsetT = OffsetT::MAX / 2;
/// An offset that is not valid.
pub const INVALID_OFFSET: OffsetT = OffsetT::MAX - 1;
/// The key of a value in a table.
pub type KeyT = u32;

/// `IsImageSizeValid`: whether `size` is at most `OFFSET_BOUND`.
///
/// The C++ writes a `LOG(ERROR)` line with `label`, `size` and the bound when the
/// size is too large. That log is not ported, so `label` is not used.
pub fn is_image_size_valid(size: u64, _label: &str) -> bool {
    size <= u64::from(OFFSET_BOUND)
}

/// The width of a pointer in an image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Bitness {
    Bit32 = 4,
    Bit64 = 8,
}

/// `WidthOf`: the width in bytes.
pub fn width_of(bitness: Bitness) -> u32 {
    bitness as u32
}

/// The tag of a type of reference.
pub enum TypeTagMarker {}
/// The tag of a pool of references.
pub enum PoolTagMarker {}

/// A type of reference.
pub type TypeTag = TypedValue<TypeTagMarker, u8>;
/// A pool of references.
pub type PoolTag = TypedValue<PoolTagMarker, u8>;

/// Typically used to identify raw data.
pub const NO_TYPE_TAG: TypeTag = TypeTag::new(0xFF);
/// No pool.
pub const NO_POOL_TAG: PoolTag = PoolTag::new(0xFF);

/// The width, the type tag and the pool tag of a kind of reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReferenceTypeTraits {
    pub width: OffsetT,
    pub type_tag: TypeTag,
    pub pool_tag: PoolTag,
}

impl ReferenceTypeTraits {
    /// The constructor that takes the three values.
    pub const fn new(width: OffsetT, type_tag: TypeTag, pool_tag: PoolTag) -> Self {
        ReferenceTypeTraits {
            width,
            type_tag,
            pool_tag,
        }
    }
}

/// A reference from a location to a target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Reference {
    pub location: OffsetT,
    pub target: OffsetT,
}

/// Reads references in order.
pub trait ReferenceReader {
    /// `GetNext`: the next reference, or `None` at the end.
    fn get_next(&mut self) -> Option<Reference>;
}

/// Writes references in order.
pub trait ReferenceWriter {
    /// `PutNext`.
    fn put_next(&mut self, reference: Reference);
}

/// Mixes the old and the new targets of a reference.
pub trait ReferenceMixer {
    /// `Mix`: the bytes that replace the old target by the new one.
    fn mix(&mut self, old_offset: OffsetT, new_offset: OffsetT) -> ConstBufferView<'_>;
}

/// A region of the source and the same region of the destination that are equal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Equivalence {
    pub src_offset: OffsetT,
    pub dst_offset: OffsetT,
    pub length: OffsetT,
}

impl Equivalence {
    /// `src_end`. Wraps around like the C++ unsigned sum.
    pub fn src_end(&self) -> OffsetT {
        self.src_offset.wrapping_add(self.length)
    }

    /// `dst_end`. Wraps around like the C++ unsigned sum.
    pub fn dst_end(&self) -> OffsetT {
        self.dst_offset.wrapping_add(self.length)
    }
}

/// An equivalence with the similarity of its two sides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EquivalenceCandidate {
    pub eq: Equivalence,
    pub similarity: f64,
}

/// `ExeTypeToUint32`: the four bytes of a type name, as a little-endian number.
pub const fn exe_type_to_uint32(exe_type: &[u8; 4]) -> u32 {
    ((exe_type[3] as u32) << 24)
        | ((exe_type[2] as u32) << 16)
        | ((exe_type[1] as u32) << 8)
        | (exe_type[0] as u32)
}

/// The type of an executable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum ExecutableType {
    Unknown = u32::MAX,
    NoOp = exe_type_to_uint32(b"NoOp"),
    Win32X86 = exe_type_to_uint32(b"Px86"),
    Win32X64 = exe_type_to_uint32(b"Px64"),
    ElfX86 = exe_type_to_uint32(b"Ex86"),
    ElfX64 = exe_type_to_uint32(b"Ex64"),
    ElfAArch32 = exe_type_to_uint32(b"EA32"),
    ElfAArch64 = exe_type_to_uint32(b"EA64"),
    Dex = exe_type_to_uint32(b"DEX "),
    Ztf = exe_type_to_uint32(b"ZTF "),
}

const KNOWN_EXECUTABLE_TYPES: [ExecutableType; 10] = [
    ExecutableType::Unknown,
    ExecutableType::NoOp,
    ExecutableType::Win32X86,
    ExecutableType::Win32X64,
    ExecutableType::ElfX86,
    ExecutableType::ElfX64,
    ExecutableType::ElfAArch32,
    ExecutableType::ElfAArch64,
    ExecutableType::Dex,
    ExecutableType::Ztf,
];

/// `CastToExecutableType`: the type with this value, or `Unknown`.
pub fn cast_to_executable_type(possible_exe_type: u32) -> ExecutableType {
    KNOWN_EXECUTABLE_TYPES
        .iter()
        .copied()
        .find(|t| *t as u32 == possible_exe_type)
        .unwrap_or(ExecutableType::Unknown)
}

/// `CastExecutableTypeToString`: the name of the type. The bytes are the four
/// characters of the name, cut at the first zero byte, as C++ does for a string.
/// The name is returned as bytes, since it is not always valid UTF-8.
pub fn cast_executable_type_to_string(exe_type: ExecutableType) -> Vec<u8> {
    let v = exe_type as u32;
    let bytes = [v as u8, (v >> 8) as u8, (v >> 16) as u8, (v >> 24) as u8];
    bytes.iter().copied().take_while(|&b| b != 0).collect()
}

/// The offset `value` as an `OffsetT`.
///
/// # Panics
///
/// Panics if `value` does not fit in an `OffsetT` (`CHECK` in C++).
fn checked_offset(value: usize) -> OffsetT {
    assert!(
        u32::try_from(value).is_ok(),
        "offset {value} does not fit in an OffsetT"
    );
    value as OffsetT
}

/// A region of an image with its executable type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Element {
    base: BufferRegion,
    pub exe_type: ExecutableType,
}

impl Element {
    /// The constructor that takes the region and the type.
    pub const fn new(region: BufferRegion, exe_type: ExecutableType) -> Self {
        Element {
            base: region,
            exe_type,
        }
    }

    /// The explicit constructor from a region. The type is `NoOp`.
    pub const fn from_region(region: BufferRegion) -> Self {
        Element::new(region, ExecutableType::NoOp)
    }

    /// `BeginOffset`.
    ///
    /// # Panics
    ///
    /// Panics if the offset does not fit in an `OffsetT`.
    pub fn begin_offset(&self) -> OffsetT {
        checked_offset(self.lo())
    }

    /// `EndOffset`.
    ///
    /// # Panics
    ///
    /// Panics if the offset does not fit in an `OffsetT`.
    pub fn end_offset(&self) -> OffsetT {
        checked_offset(self.hi())
    }

    /// `region`: the region without the type.
    pub fn region(&self) -> BufferRegion {
        self.base
    }
}

/// `Element` inherits from `BufferRegion` in C++, so its fields are reachable.
impl Deref for Element {
    type Target = BufferRegion;

    fn deref(&self) -> &BufferRegion {
        &self.base
    }
}

/// A pair of elements that match, one from the old image and one from the new.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElementMatch {
    pub old_element: Element,
    pub new_element: Element,
}

impl ElementMatch {
    /// `IsValid`: both elements have the same type.
    pub fn is_valid(&self) -> bool {
        self.old_element.exe_type == self.new_element.exe_type
    }

    /// `exe_type`: the type of the old element.
    pub fn exe_type(&self) -> ExecutableType {
        self.old_element.exe_type
    }
}

impl ElementMatch {
    /// `ElementMatch::ToString`: "old offset+old size=new offset+new size".
    pub fn to_text(&self) -> String {
        format!(
            "{}+{}={}+{}",
            self.old_element.offset,
            self.old_element.size,
            self.new_element.offset,
            self.new_element.size
        )
    }
}

impl Display for ElementMatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(offset: usize, size: usize, exe_type: ExecutableType) -> Element {
        Element::new(BufferRegion { offset, size }, exe_type)
    }

    #[test]
    fn bitness() {
        assert_eq!(4, width_of(Bitness::Bit32));
        assert_eq!(8, width_of(Bitness::Bit64));
    }

    #[test]
    fn cast_executable_type_to_string_test() {
        assert_eq!(
            b"NoOp".to_vec(),
            cast_executable_type_to_string(ExecutableType::NoOp)
        );
        assert_eq!(
            b"Px86".to_vec(),
            cast_executable_type_to_string(ExecutableType::Win32X86)
        );
        assert_eq!(
            b"EA64".to_vec(),
            cast_executable_type_to_string(ExecutableType::ElfAArch64)
        );
        assert_eq!(
            b"DEX ".to_vec(),
            cast_executable_type_to_string(ExecutableType::Dex)
        );
    }

    #[test]
    fn element_match_to_string() {
        const ANY_TYPE: ExecutableType = ExecutableType::Win32X86;
        assert_eq!(
            "1+2=3+4",
            ElementMatch {
                old_element: element(1, 2, ANY_TYPE),
                new_element: element(3, 4, ANY_TYPE),
            }
            .to_text()
        );
        assert_eq!(
            "1000000000+1=0+1000000000",
            ElementMatch {
                old_element: element(1_000_000_000, 1, ANY_TYPE),
                new_element: element(0, 1_000_000_000, ANY_TYPE),
            }
            .to_text()
        );
    }

    #[test]
    fn is_image_size_valid_test() {
        assert!(is_image_size_valid(0, "test"));
        assert!(is_image_size_valid(u64::from(OFFSET_BOUND), "test"));
        assert!(!is_image_size_valid(u64::from(OFFSET_BOUND) + 1, "test"));
        assert!(!is_image_size_valid((1u64 << 32) + 1, "test"));
        assert!(!is_image_size_valid(u64::MAX, "test"));
    }
}
