// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/type_dex.h`: the DEX file format types, which
//! are plain data. The structs are `repr(C, packed)` as the C++ is packed with
//! `#pragma pack(push, 1)`.

/// `zucchini::dex::FormatId`: groups the Dalvik instructions by layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum FormatId {
    /// 22b.
    B,
    /// 21c, 22c, 31c, 35c, 3rc, 45cc, 4rcc.
    C,
    /// 21h.
    H,
    /// 31i.
    I,
    /// 51l.
    L,
    /// 11n.
    N,
    /// 21s, 22s.
    S,
    /// 10t, 20t, 21t, 22t, 30t, 31t.
    T,
    /// 10x, 11x, 12x, 22x, 23x, 32x.
    X,
}

/// `zucchini::dex::Instruction`: the entry of one opcode, or of a run of
/// successive opcodes that share a format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Instruction {
    /// The opcode that identifies the instruction.
    pub opcode: u8,
    /// Number of uint16_t units for the instruction.
    pub layout: u8,
    /// Identifier that groups similar instructions, as quick filter.
    pub format: FormatId,
    /// Number of successive opcodes that have the same format.
    pub variant: u8,
}

impl Instruction {
    /// `Instruction(opcode, layout, format, variant)`. `variant` is 1 when the
    /// C++ default argument is used.
    pub const fn new(opcode: u8, layout: u8, format: FormatId, variant: u8) -> Self {
        Self {
            opcode,
            layout,
            format,
            variant,
        }
    }
}

/// `zucchini::dex::kByteCode`: the instruction table. Each entry covers `variant` successive opcodes from its `opcode`, so the table is not indexed by opcode.
pub const BYTE_CODE: [Instruction; 64] = [
    Instruction::new(0x00, 1, FormatId::X, 1),
    Instruction::new(0x01, 1, FormatId::X, 1),
    Instruction::new(0x02, 2, FormatId::X, 1),
    Instruction::new(0x03, 3, FormatId::X, 1),
    Instruction::new(0x04, 1, FormatId::X, 1),
    Instruction::new(0x05, 2, FormatId::X, 1),
    Instruction::new(0x06, 3, FormatId::X, 1),
    Instruction::new(0x07, 1, FormatId::X, 1),
    Instruction::new(0x08, 2, FormatId::X, 1),
    Instruction::new(0x09, 3, FormatId::X, 1),
    Instruction::new(0x0A, 1, FormatId::X, 1),
    Instruction::new(0x0B, 1, FormatId::X, 1),
    Instruction::new(0x0C, 1, FormatId::X, 1),
    Instruction::new(0x0D, 1, FormatId::X, 1),
    Instruction::new(0x0E, 1, FormatId::X, 1),
    Instruction::new(0x0F, 1, FormatId::X, 1),
    Instruction::new(0x10, 1, FormatId::X, 1),
    Instruction::new(0x11, 1, FormatId::X, 1),
    Instruction::new(0x12, 1, FormatId::N, 1),
    Instruction::new(0x13, 2, FormatId::S, 1),
    Instruction::new(0x14, 3, FormatId::I, 1),
    Instruction::new(0x15, 2, FormatId::H, 1),
    Instruction::new(0x16, 2, FormatId::S, 1),
    Instruction::new(0x17, 3, FormatId::I, 1),
    Instruction::new(0x18, 5, FormatId::L, 1),
    Instruction::new(0x19, 2, FormatId::H, 1),
    Instruction::new(0x1A, 2, FormatId::C, 1),
    Instruction::new(0x1B, 3, FormatId::C, 1),
    Instruction::new(0x1C, 2, FormatId::C, 1),
    Instruction::new(0x1D, 1, FormatId::X, 1),
    Instruction::new(0x1E, 1, FormatId::X, 1),
    Instruction::new(0x1F, 2, FormatId::C, 1),
    Instruction::new(0x20, 2, FormatId::C, 1),
    Instruction::new(0x21, 1, FormatId::X, 1),
    Instruction::new(0x22, 2, FormatId::C, 1),
    Instruction::new(0x23, 2, FormatId::C, 1),
    Instruction::new(0x24, 3, FormatId::C, 1),
    Instruction::new(0x25, 3, FormatId::C, 1),
    Instruction::new(0x26, 3, FormatId::T, 1),
    Instruction::new(0x27, 1, FormatId::X, 1),
    Instruction::new(0x28, 1, FormatId::T, 1),
    Instruction::new(0x29, 2, FormatId::T, 1),
    Instruction::new(0x2A, 3, FormatId::T, 1),
    Instruction::new(0x2B, 3, FormatId::T, 1),
    Instruction::new(0x2C, 3, FormatId::T, 1),
    Instruction::new(0x2D, 2, FormatId::X, 5),
    Instruction::new(0x32, 2, FormatId::T, 6),
    Instruction::new(0x38, 2, FormatId::T, 6),
    // Instruction::new(0x3E, 1, FormatId::X, 6), unused
    Instruction::new(0x44, 2, FormatId::X, 14),
    Instruction::new(0x52, 2, FormatId::C, 14),
    Instruction::new(0x60, 2, FormatId::C, 14),
    Instruction::new(0x6E, 3, FormatId::C, 5),
    // Instruction::new(0x73, 1, FormatId::X, 1), unused
    Instruction::new(0x74, 3, FormatId::C, 5),
    // Instruction::new(0x79, 1, FormatId::X, 2), unused
    Instruction::new(0x7B, 1, FormatId::X, 21),
    Instruction::new(0x90, 2, FormatId::X, 32),
    Instruction::new(0xB0, 1, FormatId::X, 32),
    Instruction::new(0xD0, 2, FormatId::S, 8),
    Instruction::new(0xD8, 2, FormatId::B, 11),
    // Instruction::new(0xE3, 1, FormatId::X, 23), unused
    Instruction::new(0xFA, 4, FormatId::C, 1),
    Instruction::new(0xFB, 4, FormatId::C, 1),
    Instruction::new(0xFC, 3, FormatId::C, 1),
    Instruction::new(0xFD, 3, FormatId::C, 1),
    Instruction::new(0xFE, 2, FormatId::C, 1),
    Instruction::new(0xFF, 2, FormatId::C, 1),
];

/// `zucchini::dex::HeaderItem`: the header at the start of a DEX file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct HeaderItem {
    pub magic: [u8; 8],
    pub checksum: u32,
    pub signature: [u8; 20],
    pub file_size: u32,
    pub header_size: u32,
    pub endian_tag: u32,
    pub link_size: u32,
    pub link_off: u32,
    pub map_off: u32,
    pub string_ids_size: u32,
    pub string_ids_off: u32,
    pub type_ids_size: u32,
    pub type_ids_off: u32,
    pub proto_ids_size: u32,
    pub proto_ids_off: u32,
    pub field_ids_size: u32,
    pub field_ids_off: u32,
    pub method_ids_size: u32,
    pub method_ids_off: u32,
    pub class_defs_size: u32,
    pub class_defs_off: u32,
    pub data_size: u32,
    pub data_off: u32,
}

/// `zucchini::dex::StringIdItem`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct StringIdItem {
    pub string_data_off: u32,
}

/// `zucchini::dex::TypeIdItem`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct TypeIdItem {
    pub descriptor_idx: u32,
}

/// `zucchini::dex::ProtoIdItem`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct ProtoIdItem {
    pub shorty_idx: u32,
    pub return_type_idx: u32,
    pub parameters_off: u32,
}

/// `zucchini::dex::FieldIdItem`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct FieldIdItem {
    pub class_idx: u16,
    pub type_idx: u16,
    pub name_idx: u32,
}

/// `zucchini::dex::MethodIdItem`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct MethodIdItem {
    pub class_idx: u16,
    pub proto_idx: u16,
    pub name_idx: u32,
}

/// `zucchini::dex::ClassDefItem`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct ClassDefItem {
    pub class_idx: u32,
    pub access_flags: u32,
    pub superclass_idx: u32,
    pub interfaces_off: u32,
    pub source_file_idx: u32,
    pub annotations_off: u32,
    pub class_data_off: u32,
    pub static_values_off: u32,
}

/// `zucchini::dex::CallSiteIdItem`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct CallSiteIdItem {
    pub call_site_off: u32,
}

/// `zucchini::dex::MethodHandleType`. The sentinel `kMaxMethodHandleType` is
/// [`MethodHandleType::MAX_METHOD_HANDLE_TYPE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum MethodHandleType {
    // FieldId
    StaticPut = 0x00,
    StaticGet = 0x01,
    InstancePut = 0x02,
    InstanceGet = 0x03,
    // MethodId
    InvokeStatic = 0x04,
    InvokeInstance = 0x05,
    InvokeConstructor = 0x06,
    InvokeDirect = 0x07,
    InvokeInterface = 0x08,
}

impl MethodHandleType {
    /// Sentinel. If new types are added put them before this and increment.
    pub const MAX_METHOD_HANDLE_TYPE: u16 = 0x09;
}

/// `zucchini::dex::MethodHandleItem`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct MethodHandleItem {
    pub method_handle_type: u16,
    pub unused_1: u16,
    pub field_or_method_id: u16,
    pub unused_2: u16,
}

/// `zucchini::dex::CodeItem`. Variable-length data follows the fixed part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct CodeItem {
    pub registers_size: u16,
    pub ins_size: u16,
    pub outs_size: u16,
    pub tries_size: u16,
    pub debug_info_off: u32,
    pub insns_size: u32,
}

/// `zucchini::dex::kMaxItemListSize`.
pub const MAX_ITEM_LIST_SIZE: u32 = 21;

pub const TYPE_HEADER_ITEM: u16 = 0x0000;
pub const TYPE_STRING_ID_ITEM: u16 = 0x0001;
pub const TYPE_TYPE_ID_ITEM: u16 = 0x0002;
pub const TYPE_PROTO_ID_ITEM: u16 = 0x0003;
pub const TYPE_FIELD_ID_ITEM: u16 = 0x0004;
pub const TYPE_METHOD_ID_ITEM: u16 = 0x0005;
pub const TYPE_CLASS_DEF_ITEM: u16 = 0x0006;
pub const TYPE_CALL_SITE_ID_ITEM: u16 = 0x0007;
pub const TYPE_METHOD_HANDLE_ITEM: u16 = 0x0008;
pub const TYPE_MAP_LIST: u16 = 0x1000;
pub const TYPE_TYPE_LIST: u16 = 0x1001;
pub const TYPE_ANNOTATION_SET_REF_LIST: u16 = 0x1002;
pub const TYPE_ANNOTATION_SET_ITEM: u16 = 0x1003;
pub const TYPE_CLASS_DATA_ITEM: u16 = 0x2000;
pub const TYPE_CODE_ITEM: u16 = 0x2001;
pub const TYPE_STRING_DATA_ITEM: u16 = 0x2002;
pub const TYPE_DEBUG_INFO_ITEM: u16 = 0x2003;
pub const TYPE_ANNOTATION_ITEM: u16 = 0x2004;
pub const TYPE_ENCODED_ARRAY_ITEM: u16 = 0x2005;
pub const TYPE_ANNOTATIONS_DIRECTORY_ITEM: u16 = 0x2006;
pub const TYPE_HIDDEN_API_CLASS_DATA_ITEM: u16 = 0xF000;

/// `zucchini::dex::MapItem`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct MapItem {
    pub r#type: u16,
    pub unused: u16,
    pub size: u32,
    pub offset: u32,
}

/// `zucchini::dex::MapList`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct MapList {
    pub size: u32,
    pub list: [MapItem; MAX_ITEM_LIST_SIZE as usize],
}

/// `zucchini::dex::TypeItem`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct TypeItem {
    pub type_idx: u16,
}

/// `zucchini::dex::AnnotationSetRefItem`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct AnnotationSetRefItem {
    pub annotations_off: u32,
}

/// `zucchini::dex::AnnotationOffItem`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct AnnotationOffItem {
    pub annotation_off: u32,
}

/// `zucchini::dex::FieldAnnotation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct FieldAnnotation {
    pub field_idx: u32,
    pub annotations_off: u32,
}

/// `zucchini::dex::MethodAnnotation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct MethodAnnotation {
    pub method_idx: u32,
    pub annotations_off: u32,
}

/// `zucchini::dex::ParameterAnnotation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct ParameterAnnotation {
    pub method_idx: u32,
    pub annotations_off: u32,
}

/// `zucchini::dex::AnnotationsDirectoryItem`. The annotation arrays follow the
/// fixed part: `fields_size` field annotations, then
/// `annotated_methods_size` method annotations, then
/// `annotated_parameters_size` parameter annotations. Each is 8 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct AnnotationsDirectoryItem {
    pub class_annotations_off: u32,
    pub fields_size: u32,
    pub annotated_methods_size: u32,
    pub annotated_parameters_size: u32,
}

/// `zucchini::dex::TryItem`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct TryItem {
    pub start_addr: u32,
    pub insn_count: u16,
    pub handler_off: u16,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_sizes_match_the_dex_format() {
        assert_eq!(std::mem::size_of::<HeaderItem>(), 112);
        assert_eq!(std::mem::size_of::<MapItem>(), 12);
        assert_eq!(std::mem::size_of::<CodeItem>(), 16);
        assert_eq!(std::mem::size_of::<TryItem>(), 8);
    }

    #[test]
    fn byte_code_entries() {
        assert_eq!(BYTE_CODE.len(), 64);
        assert_eq!(BYTE_CODE[0], Instruction::new(0x00, 1, FormatId::X, 1));
        assert_eq!(BYTE_CODE[18], Instruction::new(0x12, 1, FormatId::N, 1));
        assert_eq!(BYTE_CODE[45], Instruction::new(0x2D, 2, FormatId::X, 5));
        assert_eq!(BYTE_CODE[63], Instruction::new(0xFF, 2, FormatId::C, 1));
    }
}
