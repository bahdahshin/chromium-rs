// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/browser_actuator/public/profile_registry/profile_registry_entry_serializer.{h,cc}`.

use chromium_proto::wire::Message;

use crate::colocation_proto::Any;
use crate::profile_registry_proto::ChromeProfileRegistryEntry;

/// The prefix of the type URL of every message in an `Any`.
const TYPE_URL_PREFIX: &str = "type.googleapis.com/";

/// `SerializeProfileRegistryEntryAsAny`: the serialized `google.protobuf.Any`
/// that holds `entry`.
pub fn serialize_profile_registry_entry_as_any(entry: &ChromeProfileRegistryEntry) -> Vec<u8> {
    let mut any = Any::default();
    any.type_url = format!("{TYPE_URL_PREFIX}{}", ChromeProfileRegistryEntry::TYPE_NAME);
    any.value = entry.encode();
    any.encode()
}

/// `ParseProfileRegistryEntryFromAny`: the entry in the serialized `Any`. `None`
/// if the bytes are not an `Any`, if its type URL is another message, or if its
/// value does not parse.
pub fn parse_profile_registry_entry_from_any(
    serialized_any: &[u8],
) -> Option<ChromeProfileRegistryEntry> {
    let any = Any::decode(serialized_any).ok()?;
    if any.type_url != format!("{TYPE_URL_PREFIX}{}", ChromeProfileRegistryEntry::TYPE_NAME) {
        return None;
    }
    ChromeProfileRegistryEntry::decode(&any.value).ok()
}

#[cfg(test)]
#[path = "profile_registry_entry_serializer_tests.rs"]
mod tests;
