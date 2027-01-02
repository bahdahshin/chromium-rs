// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `browser_actuator.ChromeProfileRegistryEntry`, from
//! `components/browser_actuator/public/profile_registry/proto/chrome_profile_registry_entry.proto`.
//! The protocol buffer code is not generated for this crate, so the message is
//! written here with the wire helpers of `chromium_proto`.

use chromium_proto::wire::{get_plain, put_plain, Error, Message, Reader, Str};

/// `browser_actuator::ChromeProfileRegistryEntry`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChromeProfileRegistryEntry {
    /// `string gaia_id = 1`: the obfuscated GAIA ID of the primary account.
    pub gaia_id: String,
    /// `string profile_dir = 2`: the basename of the profile directory.
    pub profile_dir: String,
    /// `string bundle_id = 3`: the macOS bundle identifier of the application.
    pub bundle_id: String,
    /// `string mach_service_name = 4`: the Mach bootstrap service name.
    pub mach_service_name: String,
    /// `string client_id = 5`: the sync client ID of the profile.
    pub client_id: String,
    unknown: Vec<u8>,
}

impl ChromeProfileRegistryEntry {
    /// `GetTypeName()`: the full name of the message, without the type URL prefix.
    pub const TYPE_NAME: &'static str = "browser_actuator.ChromeProfileRegistryEntry";
}

impl Message for ChromeProfileRegistryEntry {
    fn merge_field(&mut self, number: u32, wire: u8, r: &mut Reader<'_>) -> Result<bool, Error> {
        let field = match number {
            1 => &mut self.gaia_id,
            2 => &mut self.profile_dir,
            3 => &mut self.bundle_id,
            4 => &mut self.mach_service_name,
            5 => &mut self.client_id,
            _ => return Ok(false),
        };
        get_plain::<Str>(field, number, wire, r, &mut self.unknown)
    }

    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown
    }

    fn encode_to(&self, w: &mut Vec<u8>) {
        put_plain::<Str>(w, 1, &self.gaia_id);
        put_plain::<Str>(w, 2, &self.profile_dir);
        put_plain::<Str>(w, 3, &self.bundle_id);
        put_plain::<Str>(w, 4, &self.mach_service_name);
        put_plain::<Str>(w, 5, &self.client_id);
        w.extend_from_slice(&self.unknown);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: ChromeProfileRegistryEntry = ChromeProfileRegistryEntry {
            gaia_id: String::new(),
            profile_dir: String::new(),
            bundle_id: String::new(),
            mach_service_name: String::new(),
            client_id: String::new(),
            unknown: Vec::new(),
        };
        &DEFAULT
    }
}
