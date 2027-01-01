// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/contextual_tasks/internal/proto/ai_thread_entity.proto`, the
//! message that the AI thread sync bridge stores on disk.
//!
//! The message is proto2 and lite. It has no generated Rust version in
//! `chromium-proto`, so it is written here by hand with the same wire helpers
//! as the generated code.
//!
//! ```text
//! message AiThreadEntity {
//!   optional sync_pb.AiThreadSpecifics specifics = 1;
//!   message LocalData { optional string last_turn_id = 1; }
//!   optional LocalData local_data = 2;
//! }
//! ```

use std::sync::LazyLock;

use chromium_proto::components::sync::protocol::ai_thread_specifics::AiThreadSpecifics;
use chromium_proto::wire::{self, Message};

/// `contextual_tasks::proto::AiThreadEntity`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiThreadEntity {
    /// `specifics`: the thread data that is synced.
    pub specifics: Option<AiThreadSpecifics>,
    /// `local_data`: the data that is stored on this device only.
    pub local_data: Option<AiThreadEntityLocalData>,
    pub unknown_fields: Vec<u8>,
}

/// `contextual_tasks::proto::AiThreadEntity::LocalData`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiThreadEntityLocalData {
    /// `last_turn_id`: the last turn ID known to the client. It is not synced.
    pub last_turn_id: Option<String>,
    pub unknown_fields: Vec<u8>,
}

impl AiThreadEntity {
    /// `specifics()`: the specifics, or the default instance if they are not set.
    pub fn specifics(&self) -> &AiThreadSpecifics {
        self.specifics
            .as_ref()
            .unwrap_or_else(|| <AiThreadSpecifics as Message>::default_instance())
    }

    /// `set_allocated_specifics`: sets the specifics.
    pub fn set_specifics(&mut self, specifics: AiThreadSpecifics) {
        self.specifics = Some(specifics);
    }
}

impl Message for AiThreadEntity {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_opt::<wire::Msg<AiThreadSpecifics>>(
                &mut self.specifics,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            2 => wire::get_opt::<wire::Msg<AiThreadEntityLocalData>>(
                &mut self.local_data,
                2,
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
        wire::put_opt::<wire::Msg<AiThreadSpecifics>>(w, 1, &self.specifics);
        wire::put_opt::<wire::Msg<AiThreadEntityLocalData>>(w, 2, &self.local_data);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<AiThreadEntity> = LazyLock::new(AiThreadEntity::default);
        &DEFAULT
    }
}

impl Message for AiThreadEntityLocalData {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_opt::<wire::Str>(
                &mut self.last_turn_id,
                1,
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
        wire::put_opt::<wire::Str>(w, 1, &self.last_turn_id);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<AiThreadEntityLocalData> =
            LazyLock::new(AiThreadEntityLocalData::default);
        &DEFAULT
    }
}
