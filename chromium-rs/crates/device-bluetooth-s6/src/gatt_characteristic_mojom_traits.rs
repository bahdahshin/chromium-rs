// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/public/mojom/gatt_characteristic_mojom_traits.{h,cc}`.
//!
//! The C++ `StructTraits` for the properties and the permissions of a GATT
//! characteristic. The getters of the C++ traits are the functions of the
//! [`properties`] and [`permissions`] modules, named as in C++. The C++ `Read`
//! of a data view is `from_mojom`. The C++ `Read` always returns true, so the
//! Rust function returns the value.

use chromium_mojom::device::bluetooth::public::mojom::gatt_characteristic_permissions::GattCharacteristicPermissions;
use chromium_mojom::device::bluetooth::public::mojom::gatt_characteristic_properties::GattCharacteristicProperties;
use device_bluetooth_s1::bluetooth_gatt_characteristic::{
    Permissions, Properties, PERMISSION_NONE, PERMISSION_READ, PERMISSION_READ_ENCRYPTED,
    PERMISSION_READ_ENCRYPTED_AUTHENTICATED, PERMISSION_WRITE, PERMISSION_WRITE_ENCRYPTED,
    PERMISSION_WRITE_ENCRYPTED_AUTHENTICATED, PROPERTY_AUTHENTICATED_SIGNED_WRITES,
    PROPERTY_BROADCAST, PROPERTY_EXTENDED_PROPERTIES, PROPERTY_INDICATE, PROPERTY_NONE,
    PROPERTY_NOTIFY, PROPERTY_READ, PROPERTY_READ_ENCRYPTED, PROPERTY_READ_ENCRYPTED_AUTHENTICATED,
    PROPERTY_RELIABLE_WRITE, PROPERTY_WRITABLE_AUXILIARIES, PROPERTY_WRITE,
    PROPERTY_WRITE_ENCRYPTED, PROPERTY_WRITE_ENCRYPTED_AUTHENTICATED,
    PROPERTY_WRITE_WITHOUT_RESPONSE,
};

/// `StructTraits<GattCharacteristicPropertiesDataView, Properties>`.
pub mod properties {
    use super::*;

    /// The getter `broadcast()`.
    pub fn broadcast(input: Properties) -> bool {
        (input & PROPERTY_BROADCAST) != 0
    }

    /// The getter `read()`.
    pub fn read(input: Properties) -> bool {
        (input & PROPERTY_READ) != 0
    }

    /// The getter `write_without_response()`.
    pub fn write_without_response(input: Properties) -> bool {
        (input & PROPERTY_WRITE_WITHOUT_RESPONSE) != 0
    }

    /// The getter `write()`.
    pub fn write(input: Properties) -> bool {
        (input & PROPERTY_WRITE) != 0
    }

    /// The getter `notify()`.
    pub fn notify(input: Properties) -> bool {
        (input & PROPERTY_NOTIFY) != 0
    }

    /// The getter `indicate()`.
    pub fn indicate(input: Properties) -> bool {
        (input & PROPERTY_INDICATE) != 0
    }

    /// The getter `authenticated_signed_writes()`.
    pub fn authenticated_signed_writes(input: Properties) -> bool {
        (input & PROPERTY_AUTHENTICATED_SIGNED_WRITES) != 0
    }

    /// The getter `extended_properties()`.
    pub fn extended_properties(input: Properties) -> bool {
        (input & PROPERTY_EXTENDED_PROPERTIES) != 0
    }

    /// The getter `reliable_write()`.
    pub fn reliable_write(input: Properties) -> bool {
        (input & PROPERTY_RELIABLE_WRITE) != 0
    }

    /// The getter `writable_auxiliaries()`.
    pub fn writable_auxiliaries(input: Properties) -> bool {
        (input & PROPERTY_WRITABLE_AUXILIARIES) != 0
    }

    /// The getter `read_encrypted()`.
    pub fn read_encrypted(input: Properties) -> bool {
        (input & PROPERTY_READ_ENCRYPTED) != 0
    }

    /// The getter `write_encrypted()`.
    pub fn write_encrypted(input: Properties) -> bool {
        (input & PROPERTY_WRITE_ENCRYPTED) != 0
    }

    /// The getter `read_encrypted_authenticated()`.
    pub fn read_encrypted_authenticated(input: Properties) -> bool {
        (input & PROPERTY_READ_ENCRYPTED_AUTHENTICATED) != 0
    }

    /// The getter `write_encrypted_authenticated()`.
    pub fn write_encrypted_authenticated(input: Properties) -> bool {
        (input & PROPERTY_WRITE_ENCRYPTED_AUTHENTICATED) != 0
    }

    /// `Read(input, output)`: the bits that are set in the mojom struct.
    pub fn from_mojom(input: &GattCharacteristicProperties) -> Properties {
        let flags = [
            (input.broadcast, PROPERTY_BROADCAST),
            (input.read, PROPERTY_READ),
            (
                input.write_without_response,
                PROPERTY_WRITE_WITHOUT_RESPONSE,
            ),
            (input.write, PROPERTY_WRITE),
            (input.notify, PROPERTY_NOTIFY),
            (input.indicate, PROPERTY_INDICATE),
            (
                input.authenticated_signed_writes,
                PROPERTY_AUTHENTICATED_SIGNED_WRITES,
            ),
            (input.extended_properties, PROPERTY_EXTENDED_PROPERTIES),
            (input.reliable_write, PROPERTY_RELIABLE_WRITE),
            (input.writable_auxiliaries, PROPERTY_WRITABLE_AUXILIARIES),
            (input.read_encrypted, PROPERTY_READ_ENCRYPTED),
            (input.write_encrypted, PROPERTY_WRITE_ENCRYPTED),
            (
                input.read_encrypted_authenticated,
                PROPERTY_READ_ENCRYPTED_AUTHENTICATED,
            ),
            (
                input.write_encrypted_authenticated,
                PROPERTY_WRITE_ENCRYPTED_AUTHENTICATED,
            ),
        ];
        let mut output = PROPERTY_NONE;
        for (set, bit) in flags {
            if set {
                output |= bit;
            }
        }
        output
    }
}

/// `StructTraits<GattCharacteristicPermissionsDataView, Permissions>`.
pub mod permissions {
    use super::*;

    /// The getter `read()`.
    pub fn read(input: Permissions) -> bool {
        (input & PERMISSION_READ) != 0
    }

    /// The getter `write()`.
    pub fn write(input: Permissions) -> bool {
        (input & PERMISSION_WRITE) != 0
    }

    /// The getter `read_encrypted()`.
    pub fn read_encrypted(input: Permissions) -> bool {
        (input & PERMISSION_READ_ENCRYPTED) != 0
    }

    /// The getter `write_encrypted()`.
    pub fn write_encrypted(input: Permissions) -> bool {
        (input & PERMISSION_WRITE_ENCRYPTED) != 0
    }

    /// The getter `read_encrypted_authenticated()`.
    pub fn read_encrypted_authenticated(input: Permissions) -> bool {
        (input & PERMISSION_READ_ENCRYPTED_AUTHENTICATED) != 0
    }

    /// The getter `write_encrypted_authenticated()`.
    pub fn write_encrypted_authenticated(input: Permissions) -> bool {
        (input & PERMISSION_WRITE_ENCRYPTED_AUTHENTICATED) != 0
    }

    /// `Read(input, output)`: the bits that are set in the mojom struct.
    pub fn from_mojom(input: &GattCharacteristicPermissions) -> Permissions {
        let flags = [
            (input.read, PERMISSION_READ),
            (input.write, PERMISSION_WRITE),
            (input.read_encrypted, PERMISSION_READ_ENCRYPTED),
            (input.write_encrypted, PERMISSION_WRITE_ENCRYPTED),
            (
                input.read_encrypted_authenticated,
                PERMISSION_READ_ENCRYPTED_AUTHENTICATED,
            ),
            (
                input.write_encrypted_authenticated,
                PERMISSION_WRITE_ENCRYPTED_AUTHENTICATED,
            ),
        ];
        let mut output = PERMISSION_NONE;
        for (set, bit) in flags {
            if set {
                output |= bit;
            }
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn properties_from_mojom_sets_each_bit() {
        let all = GattCharacteristicProperties {
            broadcast: true,
            read: true,
            write_without_response: true,
            write: true,
            notify: true,
            indicate: true,
            authenticated_signed_writes: true,
            extended_properties: true,
            reliable_write: true,
            writable_auxiliaries: true,
            read_encrypted: true,
            write_encrypted: true,
            read_encrypted_authenticated: true,
            write_encrypted_authenticated: true,
        };
        let bits = properties::from_mojom(&all);
        assert_eq!(
            bits,
            PROPERTY_BROADCAST
                | PROPERTY_READ
                | PROPERTY_WRITE_WITHOUT_RESPONSE
                | PROPERTY_WRITE
                | PROPERTY_NOTIFY
                | PROPERTY_INDICATE
                | PROPERTY_AUTHENTICATED_SIGNED_WRITES
                | PROPERTY_EXTENDED_PROPERTIES
                | PROPERTY_RELIABLE_WRITE
                | PROPERTY_WRITABLE_AUXILIARIES
                | PROPERTY_READ_ENCRYPTED
                | PROPERTY_WRITE_ENCRYPTED
                | PROPERTY_READ_ENCRYPTED_AUTHENTICATED
                | PROPERTY_WRITE_ENCRYPTED_AUTHENTICATED
        );
        assert!(properties::broadcast(bits));
        assert!(properties::write_encrypted_authenticated(bits));
        assert_eq!(
            properties::from_mojom(&GattCharacteristicProperties::default()),
            PROPERTY_NONE
        );
    }

    #[test]
    fn permissions_round_trip_each_getter() {
        let input = GattCharacteristicPermissions {
            read: false,
            write: true,
            read_encrypted: false,
            write_encrypted: true,
            read_encrypted_authenticated: true,
            write_encrypted_authenticated: false,
        };
        let bits = permissions::from_mojom(&input);
        assert_eq!(
            bits,
            PERMISSION_WRITE | PERMISSION_WRITE_ENCRYPTED | PERMISSION_READ_ENCRYPTED_AUTHENTICATED
        );
        assert!(!permissions::read(bits));
        assert!(permissions::write(bits));
        assert!(!permissions::read_encrypted(bits));
        assert!(permissions::write_encrypted(bits));
        assert!(permissions::read_encrypted_authenticated(bits));
        assert!(!permissions::write_encrypted_authenticated(bits));
    }
}
