// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The two messages of `colocation_proof_builder.cc`: `browser_actuator.ChromeColocationProof`
//! from `components/browser_actuator/colocation/proto/chrome_colocation_proof.proto`,
//! and `google.protobuf.Any`. The protocol buffer code is not generated for this crate,
//! so the two messages are written here with the wire helpers of `chromium_proto`.

use chromium_proto::wire::{get_plain, put_plain, Bytes, Error, Int64, Message, Reader, Str};

/// `browser_actuator::ChromeColocationProof`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChromeColocationProof {
    /// `bytes signature = 1`.
    pub signature: Vec<u8>,
    /// `int64 timestamp_seconds = 2`.
    pub timestamp_seconds: i64,
    unknown: Vec<u8>,
}

impl Message for ChromeColocationProof {
    fn merge_field(&mut self, number: u32, wire: u8, r: &mut Reader<'_>) -> Result<bool, Error> {
        match number {
            1 => get_plain::<Bytes>(&mut self.signature, number, wire, r, &mut self.unknown),
            2 => get_plain::<Int64>(
                &mut self.timestamp_seconds,
                number,
                wire,
                r,
                &mut self.unknown,
            ),
            _ => Ok(false),
        }
    }

    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown
    }

    fn encode_to(&self, w: &mut Vec<u8>) {
        put_plain::<Bytes>(w, 1, &self.signature);
        put_plain::<Int64>(w, 2, &self.timestamp_seconds);
        w.extend_from_slice(&self.unknown);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: ChromeColocationProof = ChromeColocationProof {
            signature: Vec::new(),
            timestamp_seconds: 0,
            unknown: Vec::new(),
        };
        &DEFAULT
    }
}

/// `google.protobuf.Any`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Any {
    /// `string type_url = 1`.
    pub type_url: String,
    /// `bytes value = 2`.
    pub value: Vec<u8>,
    unknown: Vec<u8>,
}

impl Message for Any {
    fn merge_field(&mut self, number: u32, wire: u8, r: &mut Reader<'_>) -> Result<bool, Error> {
        match number {
            1 => get_plain::<Str>(&mut self.type_url, number, wire, r, &mut self.unknown),
            2 => get_plain::<Bytes>(&mut self.value, number, wire, r, &mut self.unknown),
            _ => Ok(false),
        }
    }

    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown
    }

    fn encode_to(&self, w: &mut Vec<u8>) {
        put_plain::<Str>(w, 1, &self.type_url);
        put_plain::<Bytes>(w, 2, &self.value);
        w.extend_from_slice(&self.unknown);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: Any = Any {
            type_url: String::new(),
            value: Vec::new(),
            unknown: Vec::new(),
        };
        &DEFAULT
    }
}
