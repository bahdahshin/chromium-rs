// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The messages that the device authorization storage writes: the parts of
//! `components/webauthn/core/browser/device_authorization/proto/device_authorization_key.proto`
//! and `device_authorization_local_storage.proto` that the storage uses.
//!
//! These two files are not in `chromium-proto`, so the messages are written
//! here, in the form of the generated code of `chromium-proto`. The field
//! numbers and types are the ones of the `.proto` files. The names follow the
//! generated names of nested messages, `Outer_Inner`.

#![allow(non_camel_case_types)]

use std::collections::BTreeMap;
use std::sync::LazyLock;

use chromium_proto::wire::{self, Message};

/// `sync_pb.GetDeviceAuthorizationKeyResponse.DeviceAuthorizationKey`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKey {
    pub version: Option<i32>,
    pub key: Option<Vec<u8>>,
    /// Fields that this version does not know, as they were read.
    pub unknown_fields: Vec<u8>,
}

impl Message for GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKey {
    fn merge_field(
        &mut self,
        number: u32,
        wire_type: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_opt::<wire::Int32>(
                &mut self.version,
                1,
                wire_type,
                r,
                &mut self.unknown_fields,
            ),
            2 => wire::get_opt::<wire::Bytes>(
                &mut self.key,
                2,
                wire_type,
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
        wire::put_opt::<wire::Int32>(w, 1, &self.version);
        wire::put_opt::<wire::Bytes>(w, 2, &self.key);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKey> =
            LazyLock::new(
                <GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKey as Default>::default,
            );
        &DEFAULT
    }
}

/// `sync_pb.GetDeviceAuthorizationKeyResponse.DeviceAuthorizationKeys`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKeys {
    pub keys: Vec<GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKey>,
    /// Fields that this version does not know, as they were read.
    pub unknown_fields: Vec<u8>,
}

impl Message for GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKeys {
    fn merge_field(
        &mut self,
        number: u32,
        wire_type: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => {
                wire::get_rep::<wire::Msg<GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKey>>(
                    &mut self.keys,
                    1,
                    wire_type,
                    r,
                    &mut self.unknown_fields,
                )
            }
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_rep::<wire::Msg<GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKey>>(
            w, 1, &self.keys,
        );
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKeys> =
            LazyLock::new(
                <GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKeys as Default>::default,
            );
        &DEFAULT
    }
}

/// `webauthn.CachedDeviceAuthorizationKeys`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CachedDeviceAuthorizationKeys {
    /// Version of the cache when the keys were stored.
    pub cache_version: Option<i32>,
    /// The cached device authorization keys.
    pub keys: Option<GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKeys>,
    /// Fields that this version does not know, as they were read.
    pub unknown_fields: Vec<u8>,
}

impl CachedDeviceAuthorizationKeys {
    /// `has_keys()`.
    pub fn has_keys(&self) -> bool {
        self.keys.is_some()
    }

    /// `keys()`: the default instance if the field is not set.
    pub fn keys(&self) -> &GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKeys {
        self.keys
            .as_ref()
            .unwrap_or_else(|| <GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKeys as Message>::default_instance())
    }

    /// `mutable_keys()`: sets the field, and returns it.
    pub fn mutable_keys(
        &mut self,
    ) -> &mut GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKeys {
        self.keys.get_or_insert_with(Default::default)
    }

    /// `cache_version()`: zero if the field is not set.
    pub fn cache_version(&self) -> i32 {
        self.cache_version.unwrap_or(0)
    }
}

impl Message for CachedDeviceAuthorizationKeys {
    fn merge_field(
        &mut self,
        number: u32,
        wire_type: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_opt::<wire::Int32>(
                &mut self.cache_version,
                1,
                wire_type,
                r,
                &mut self.unknown_fields,
            ),
            2 => wire::get_opt::<
                wire::Msg<GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKeys>,
            >(&mut self.keys, 2, wire_type, r, &mut self.unknown_fields),
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Int32>(w, 1, &self.cache_version);
        wire::put_opt::<wire::Msg<GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKeys>>(
            w, 2, &self.keys,
        );
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<CachedDeviceAuthorizationKeys> =
            LazyLock::new(<CachedDeviceAuthorizationKeys as Default>::default);
        &DEFAULT
    }
}

/// `webauthn.DeviceAuthorizationLocalStorage`: the keys of each account, by
/// Gaia ID.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceAuthorizationLocalStorage {
    pub keys_by_gaia_id: BTreeMap<String, CachedDeviceAuthorizationKeys>,
    /// Fields that this version does not know, as they were read.
    pub unknown_fields: Vec<u8>,
}

impl Message for DeviceAuthorizationLocalStorage {
    fn merge_field(
        &mut self,
        number: u32,
        wire_type: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_map::<wire::Str, wire::Msg<CachedDeviceAuthorizationKeys>>(
                &mut self.keys_by_gaia_id,
                1,
                wire_type,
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
        wire::put_map::<wire::Str, wire::Msg<CachedDeviceAuthorizationKeys>>(
            w,
            1,
            &self.keys_by_gaia_id,
        );
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<DeviceAuthorizationLocalStorage> =
            LazyLock::new(<DeviceAuthorizationLocalStorage as Default>::default);
        &DEFAULT
    }
}
