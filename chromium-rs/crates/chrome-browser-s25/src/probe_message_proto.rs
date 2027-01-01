// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The messages of `chrome/browser/net/probe_message.proto`, written as the
//! generator writes them. The generated classes are not in `chromium-proto`,
//! so this module stands in for them, with the wire format of `chromium-proto`.

use std::sync::LazyLock;

use chromium_proto::wire::{self, EnumType, Message};

/// `ProbePacket::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProbePacket_Type(pub i32);

impl ProbePacket_Type {
    pub const UNKNOWN: Self = Self(0);
    pub const HELLO_REQUEST: Self = Self(1);
    pub const HELLO_REPLY: Self = Self(2);
    pub const PROBE_REQUEST: Self = Self(3);
    pub const PROBE_REPLY: Self = Self(4);
}

impl Default for ProbePacket_Type {
    fn default() -> Self {
        Self::UNKNOWN
    }
}

impl EnumType for ProbePacket_Type {
    const CLOSED: bool = true;
    fn number(self) -> i32 {
        self.0
    }
    fn from_number(number: i32) -> Self {
        Self(number)
    }
    fn is_valid(self) -> bool {
        matches!(self.0, 0..=4)
    }
}

/// `ProbePacket::Header`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProbePacket_Header {
    pub version: Option<u32>,
    pub checksum: Option<u32>,
    pub r#type: Option<ProbePacket_Type>,
    /// Fields that this version does not know, as they were read.
    pub unknown_fields: Vec<u8>,
}

impl ProbePacket_Header {
    pub fn version(&self) -> u32 {
        self.version.unwrap_or(0)
    }
    pub fn has_version(&self) -> bool {
        self.version.is_some()
    }
    pub fn checksum(&self) -> u32 {
        self.checksum.unwrap_or(0)
    }
    pub fn has_checksum(&self) -> bool {
        self.checksum.is_some()
    }
    pub fn r#type(&self) -> ProbePacket_Type {
        self.r#type.unwrap_or_default()
    }
    pub fn has_type(&self) -> bool {
        self.r#type.is_some()
    }
}

impl Message for ProbePacket_Header {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_opt::<wire::Uint32>(
                &mut self.version,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            2 => wire::get_opt::<wire::Uint32>(
                &mut self.checksum,
                2,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            3 => wire::get_opt::<wire::Enum<ProbePacket_Type>>(
                &mut self.r#type,
                3,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Uint32>(w, 1, &self.version);
        wire::put_opt::<wire::Uint32>(w, 2, &self.checksum);
        wire::put_opt::<wire::Enum<ProbePacket_Type>>(w, 3, &self.r#type);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn is_initialized(&self) -> bool {
        self.version.is_some()
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<ProbePacket_Header> =
            LazyLock::new(<ProbePacket_Header as Default>::default);
        &DEFAULT
    }
}

/// `ProbePacket::Token`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProbePacket_Token {
    pub timestamp_micros: Option<u64>,
    /// 16-byte MD5 hash value for authorization.
    pub hash: Option<Vec<u8>>,
    /// Fields that this version does not know, as they were read.
    pub unknown_fields: Vec<u8>,
}

impl ProbePacket_Token {
    pub fn timestamp_micros(&self) -> u64 {
        self.timestamp_micros.unwrap_or(0)
    }
    pub fn has_timestamp_micros(&self) -> bool {
        self.timestamp_micros.is_some()
    }
    pub fn hash(&self) -> &[u8] {
        self.hash.as_deref().unwrap_or(&[])
    }
    pub fn has_hash(&self) -> bool {
        self.hash.is_some()
    }
}

impl Message for ProbePacket_Token {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_opt::<wire::Uint64>(
                &mut self.timestamp_micros,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            2 => wire::get_opt::<wire::Bytes>(&mut self.hash, 2, wire, r, &mut self.unknown_fields),
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Uint64>(w, 1, &self.timestamp_micros);
        wire::put_opt::<wire::Bytes>(w, 2, &self.hash);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn is_initialized(&self) -> bool {
        self.timestamp_micros.is_some() && self.hash.is_some()
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<ProbePacket_Token> =
            LazyLock::new(<ProbePacket_Token as Default>::default);
        &DEFAULT
    }
}

/// `ProbePacket`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProbePacket {
    pub header: Option<ProbePacket_Header>,
    pub token: Option<ProbePacket_Token>,
    /// For differentiating different batches of packets.
    pub group_id: Option<u32>,
    /// Packet index in each batch.
    pub packet_index: Option<u32>,
    /// Specify the probe packet size.
    pub probe_size_bytes: Option<u32>,
    /// Time duration between sending two consecutive packets.
    pub pacing_interval_micros: Option<u32>,
    /// Total number of probe packets to send from the server.
    pub number_probe_packets: Option<u32>,
    pub server_processing_micros: Option<i64>,
    pub padding: Option<Vec<u8>>,
    /// Fields that this version does not know, as they were read.
    pub unknown_fields: Vec<u8>,
}

impl ProbePacket {
    pub fn header(&self) -> &ProbePacket_Header {
        self.header
            .as_ref()
            .unwrap_or_else(|| ProbePacket_Header::default_instance())
    }
    pub fn has_header(&self) -> bool {
        self.header.is_some()
    }
    pub fn token(&self) -> &ProbePacket_Token {
        self.token
            .as_ref()
            .unwrap_or_else(|| ProbePacket_Token::default_instance())
    }
    pub fn has_token(&self) -> bool {
        self.token.is_some()
    }
    pub fn group_id(&self) -> u32 {
        self.group_id.unwrap_or(0)
    }
    pub fn has_group_id(&self) -> bool {
        self.group_id.is_some()
    }
    pub fn packet_index(&self) -> u32 {
        self.packet_index.unwrap_or(0)
    }
    pub fn has_packet_index(&self) -> bool {
        self.packet_index.is_some()
    }
    pub fn probe_size_bytes(&self) -> u32 {
        self.probe_size_bytes.unwrap_or(0)
    }
    pub fn has_probe_size_bytes(&self) -> bool {
        self.probe_size_bytes.is_some()
    }
    pub fn pacing_interval_micros(&self) -> u32 {
        self.pacing_interval_micros.unwrap_or(0)
    }
    pub fn has_pacing_interval_micros(&self) -> bool {
        self.pacing_interval_micros.is_some()
    }
    pub fn number_probe_packets(&self) -> u32 {
        self.number_probe_packets.unwrap_or(0)
    }
    pub fn has_number_probe_packets(&self) -> bool {
        self.number_probe_packets.is_some()
    }
    pub fn server_processing_micros(&self) -> i64 {
        self.server_processing_micros.unwrap_or(0)
    }
    pub fn has_server_processing_micros(&self) -> bool {
        self.server_processing_micros.is_some()
    }
    pub fn padding(&self) -> &[u8] {
        self.padding.as_deref().unwrap_or(&[])
    }
    pub fn has_padding(&self) -> bool {
        self.padding.is_some()
    }
}

impl Message for ProbePacket {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_opt::<wire::Msg<ProbePacket_Header>>(
                &mut self.header,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            2 => wire::get_opt::<wire::Msg<ProbePacket_Token>>(
                &mut self.token,
                2,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            3 => wire::get_opt::<wire::Uint32>(
                &mut self.group_id,
                3,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            4 => wire::get_opt::<wire::Uint32>(
                &mut self.packet_index,
                4,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            5 => wire::get_opt::<wire::Uint32>(
                &mut self.probe_size_bytes,
                5,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            6 => wire::get_opt::<wire::Uint32>(
                &mut self.pacing_interval_micros,
                6,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            7 => wire::get_opt::<wire::Uint32>(
                &mut self.number_probe_packets,
                7,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            8 => wire::get_opt::<wire::Bytes>(
                &mut self.padding,
                8,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            9 => wire::get_opt::<wire::Int64>(
                &mut self.server_processing_micros,
                9,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Msg<ProbePacket_Header>>(w, 1, &self.header);
        wire::put_opt::<wire::Msg<ProbePacket_Token>>(w, 2, &self.token);
        wire::put_opt::<wire::Uint32>(w, 3, &self.group_id);
        wire::put_opt::<wire::Uint32>(w, 4, &self.packet_index);
        wire::put_opt::<wire::Uint32>(w, 5, &self.probe_size_bytes);
        wire::put_opt::<wire::Uint32>(w, 6, &self.pacing_interval_micros);
        wire::put_opt::<wire::Uint32>(w, 7, &self.number_probe_packets);
        wire::put_opt::<wire::Bytes>(w, 8, &self.padding);
        wire::put_opt::<wire::Int64>(w, 9, &self.server_processing_micros);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn is_initialized(&self) -> bool {
        self.header.as_ref().is_none_or(Message::is_initialized)
            && self.token.as_ref().is_none_or(Message::is_initialized)
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<ProbePacket> = LazyLock::new(<ProbePacket as Default>::default);
        &DEFAULT
    }
}

/// The key that `ProbeMessage` XORs the packets with.
pub const ENCODING_STRING: [u8; 45] = [
    0x54, 0xd3, 0x3f, 0xa5, 0x68, 0x32, 0x9c, 0x8e, 0x6e, 0xf1, 0x51, 0x36, 0xbc, 0x7b, 0xc6, 0x2d,
    0x34, 0xfa, 0x24, 0x66, 0xb9, 0x5b, 0xa6, 0xcd, 0x40, 0x36, 0x2c, 0xdf, 0xb3, 0x69, 0x2d, 0xe6,
    0x76, 0x9e, 0x56, 0x8d, 0x58, 0x64, 0xd9, 0x6b, 0x45, 0xf6, 0x3d, 0xbe, 0x4f,
];
