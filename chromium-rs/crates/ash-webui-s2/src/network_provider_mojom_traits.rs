// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/diagnostics_ui/mojom/network_provider_mojom_traits.{h,cc}`.
//!
//! Each `EnumTraits` specialization is a struct with `to_mojom` and
//! `from_mojom`. The matches cover every enumerator of both enums, so the
//! C++ `NOTREACHED()` after each switch cannot be reached with a Rust enum.

use ash_system_s2::diagnostics::networking_mojom as diagnostics_mojom;
use chromium_mojom::chromeos::services::network_config::public::mojom::cros_network_config as network_config_mojom;

/// `EnumTraits<diagnostics_mojom::SecurityType, network_config_mojom::SecurityType>`.
pub struct SecurityTypeEnumTraits;

impl SecurityTypeEnumTraits {
    /// `ToMojom`: network config security type to diagnostics security type.
    pub fn to_mojom(input: network_config_mojom::SecurityType) -> diagnostics_mojom::SecurityType {
        match input {
            network_config_mojom::SecurityType::kNone => diagnostics_mojom::SecurityType::None,
            network_config_mojom::SecurityType::kWep8021x => {
                diagnostics_mojom::SecurityType::Wep8021x
            }
            network_config_mojom::SecurityType::kWepPsk => diagnostics_mojom::SecurityType::WepPsk,
            network_config_mojom::SecurityType::kWpaEap => diagnostics_mojom::SecurityType::WpaEap,
            network_config_mojom::SecurityType::kWpaPsk => diagnostics_mojom::SecurityType::WpaPsk,
        }
    }

    /// `FromMojom`: diagnostics security type to network config security type.
    pub fn from_mojom(
        input: diagnostics_mojom::SecurityType,
    ) -> network_config_mojom::SecurityType {
        match input {
            diagnostics_mojom::SecurityType::None => network_config_mojom::SecurityType::kNone,
            diagnostics_mojom::SecurityType::Wep8021x => {
                network_config_mojom::SecurityType::kWep8021x
            }
            diagnostics_mojom::SecurityType::WepPsk => network_config_mojom::SecurityType::kWepPsk,
            diagnostics_mojom::SecurityType::WpaEap => network_config_mojom::SecurityType::kWpaEap,
            diagnostics_mojom::SecurityType::WpaPsk => network_config_mojom::SecurityType::kWpaPsk,
        }
    }
}

/// `EnumTraits<diagnostics_mojom::AuthenticationType, network_config_mojom::AuthenticationType>`.
pub struct AuthenticationTypeEnumTraits;

impl AuthenticationTypeEnumTraits {
    /// `ToMojom`: network config authentication type to diagnostics type.
    pub fn to_mojom(
        input: network_config_mojom::AuthenticationType,
    ) -> diagnostics_mojom::AuthenticationType {
        match input {
            network_config_mojom::AuthenticationType::kNone => {
                diagnostics_mojom::AuthenticationType::None
            }
            network_config_mojom::AuthenticationType::k8021x => {
                diagnostics_mojom::AuthenticationType::K8021x
            }
        }
    }

    /// `FromMojom`: diagnostics authentication type to network config type.
    pub fn from_mojom(
        input: diagnostics_mojom::AuthenticationType,
    ) -> network_config_mojom::AuthenticationType {
        match input {
            diagnostics_mojom::AuthenticationType::None => {
                network_config_mojom::AuthenticationType::kNone
            }
            diagnostics_mojom::AuthenticationType::K8021x => {
                network_config_mojom::AuthenticationType::k8021x
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn security_type_round_trips_every_value() {
        for input in [
            network_config_mojom::SecurityType::kNone,
            network_config_mojom::SecurityType::kWep8021x,
            network_config_mojom::SecurityType::kWepPsk,
            network_config_mojom::SecurityType::kWpaEap,
            network_config_mojom::SecurityType::kWpaPsk,
        ] {
            let mojom = SecurityTypeEnumTraits::to_mojom(input);
            assert_eq!(SecurityTypeEnumTraits::from_mojom(mojom), input);
        }
    }

    #[test]
    fn security_type_maps_each_value() {
        assert_eq!(
            SecurityTypeEnumTraits::to_mojom(network_config_mojom::SecurityType::kWpaPsk),
            diagnostics_mojom::SecurityType::WpaPsk
        );
        assert_eq!(
            SecurityTypeEnumTraits::from_mojom(diagnostics_mojom::SecurityType::WepPsk),
            network_config_mojom::SecurityType::kWepPsk
        );
    }

    #[test]
    fn authentication_type_round_trips_every_value() {
        for input in [
            network_config_mojom::AuthenticationType::kNone,
            network_config_mojom::AuthenticationType::k8021x,
        ] {
            let mojom = AuthenticationTypeEnumTraits::to_mojom(input);
            assert_eq!(AuthenticationTypeEnumTraits::from_mojom(mojom), input);
        }
        assert_eq!(
            AuthenticationTypeEnumTraits::to_mojom(
                network_config_mojom::AuthenticationType::k8021x
            ),
            diagnostics_mojom::AuthenticationType::K8021x
        );
    }

    /// The table of `SecurityTypeStateMatches`: every pair, in both directions.
    #[test]
    fn security_type_table_matches_both_directions() {
        let table = [
            (
                diagnostics_mojom::SecurityType::None,
                network_config_mojom::SecurityType::kNone,
            ),
            (
                diagnostics_mojom::SecurityType::Wep8021x,
                network_config_mojom::SecurityType::kWep8021x,
            ),
            (
                diagnostics_mojom::SecurityType::WepPsk,
                network_config_mojom::SecurityType::kWepPsk,
            ),
            (
                diagnostics_mojom::SecurityType::WpaEap,
                network_config_mojom::SecurityType::kWpaEap,
            ),
            (
                diagnostics_mojom::SecurityType::WpaPsk,
                network_config_mojom::SecurityType::kWpaPsk,
            ),
        ];
        assert_eq!(table.len(), 5);
        for (mojom, source) in table {
            assert_eq!(SecurityTypeEnumTraits::to_mojom(source), mojom);
            assert_eq!(SecurityTypeEnumTraits::from_mojom(mojom), source);
        }
    }

    /// The table of `AuthenticationTypeStateMatches`: every pair, in both
    /// directions.
    #[test]
    fn authentication_type_table_matches_both_directions() {
        let table = [
            (
                diagnostics_mojom::AuthenticationType::None,
                network_config_mojom::AuthenticationType::kNone,
            ),
            (
                diagnostics_mojom::AuthenticationType::K8021x,
                network_config_mojom::AuthenticationType::k8021x,
            ),
        ];
        assert_eq!(table.len(), 2);
        for (mojom, source) in table {
            assert_eq!(AuthenticationTypeEnumTraits::to_mojom(source), mojom);
            assert_eq!(AuthenticationTypeEnumTraits::from_mojom(mojom), source);
        }
    }
}
