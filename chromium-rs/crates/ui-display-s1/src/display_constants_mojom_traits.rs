// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/display/mojom/display_constants_mojom_traits.{h,cc}`.
//!
//! Each C++ `EnumTraits` becomes a pair of functions, `..._to_mojom` and
//! `..._from_mojom`. The C++ ends each switch with `NOTREACHED()`. Both sides
//! list every value, so the matches are total and need no fall-through.
//! `ModesetFlags` has no enum: it is a bit set, stored as a `uint64` bitmask.

use ui_base_s1::display_constants::{
    ContentProtectionMethod, DisplayConnectionType, HdcpState, ModesetFlag, ModesetFlags,
    PanelOrientation, PrivacyScreenState, VariableRefreshRateState,
};

use crate::display_constants_mojom as wire;

/// `EnumTraits<DisplayConnectionType>::ToMojom`.
pub fn display_connection_type_to_mojom(
    connection_type: DisplayConnectionType,
) -> wire::DisplayConnectionType {
    match connection_type {
        DisplayConnectionType::None => wire::DisplayConnectionType::None,
        DisplayConnectionType::Unknown => wire::DisplayConnectionType::Unknown,
        DisplayConnectionType::Internal => wire::DisplayConnectionType::Internal,
        DisplayConnectionType::Vga => wire::DisplayConnectionType::Vga,
        DisplayConnectionType::Hdmi => wire::DisplayConnectionType::Hdmi,
        DisplayConnectionType::Dvi => wire::DisplayConnectionType::Dvi,
        DisplayConnectionType::DisplayPort => wire::DisplayConnectionType::DisplayPort,
        DisplayConnectionType::Network => wire::DisplayConnectionType::Network,
    }
}

/// `EnumTraits<DisplayConnectionType>::FromMojom`.
pub fn display_connection_type_from_mojom(
    connection_type: wire::DisplayConnectionType,
) -> DisplayConnectionType {
    match connection_type {
        wire::DisplayConnectionType::None => DisplayConnectionType::None,
        wire::DisplayConnectionType::Unknown => DisplayConnectionType::Unknown,
        wire::DisplayConnectionType::Internal => DisplayConnectionType::Internal,
        wire::DisplayConnectionType::Vga => DisplayConnectionType::Vga,
        wire::DisplayConnectionType::Hdmi => DisplayConnectionType::Hdmi,
        wire::DisplayConnectionType::Dvi => DisplayConnectionType::Dvi,
        wire::DisplayConnectionType::DisplayPort => DisplayConnectionType::DisplayPort,
        wire::DisplayConnectionType::Network => DisplayConnectionType::Network,
    }
}

/// `EnumTraits<HDCPState>::ToMojom`.
pub fn hdcp_state_to_mojom(state: HdcpState) -> wire::HdcpState {
    match state {
        HdcpState::Undesired => wire::HdcpState::Undesired,
        HdcpState::Desired => wire::HdcpState::Desired,
        HdcpState::Enabled => wire::HdcpState::Enabled,
    }
}

/// `EnumTraits<HDCPState>::FromMojom`.
pub fn hdcp_state_from_mojom(state: wire::HdcpState) -> HdcpState {
    match state {
        wire::HdcpState::Undesired => HdcpState::Undesired,
        wire::HdcpState::Desired => HdcpState::Desired,
        wire::HdcpState::Enabled => HdcpState::Enabled,
    }
}

/// `EnumTraits<ContentProtectionMethod>::ToMojom`.
pub fn content_protection_method_to_mojom(
    method: ContentProtectionMethod,
) -> wire::ContentProtectionMethod {
    match method {
        ContentProtectionMethod::None => wire::ContentProtectionMethod::None,
        ContentProtectionMethod::HdcpType0 => wire::ContentProtectionMethod::HdcpType0,
        ContentProtectionMethod::HdcpType1 => wire::ContentProtectionMethod::HdcpType1,
    }
}

/// `EnumTraits<ContentProtectionMethod>::FromMojom`.
pub fn content_protection_method_from_mojom(
    method: wire::ContentProtectionMethod,
) -> ContentProtectionMethod {
    match method {
        wire::ContentProtectionMethod::None => ContentProtectionMethod::None,
        wire::ContentProtectionMethod::HdcpType0 => ContentProtectionMethod::HdcpType0,
        wire::ContentProtectionMethod::HdcpType1 => ContentProtectionMethod::HdcpType1,
    }
}

/// `EnumTraits<PanelOrientation>::ToMojom`.
pub fn panel_orientation_to_mojom(rotation: PanelOrientation) -> wire::PanelOrientation {
    match rotation {
        PanelOrientation::Normal => wire::PanelOrientation::Normal,
        PanelOrientation::BottomUp => wire::PanelOrientation::BottomUp,
        PanelOrientation::LeftUp => wire::PanelOrientation::LeftUp,
        PanelOrientation::RightUp => wire::PanelOrientation::RightUp,
    }
}

/// `EnumTraits<PanelOrientation>::FromMojom`.
pub fn panel_orientation_from_mojom(rotation: wire::PanelOrientation) -> PanelOrientation {
    match rotation {
        wire::PanelOrientation::Normal => PanelOrientation::Normal,
        wire::PanelOrientation::BottomUp => PanelOrientation::BottomUp,
        wire::PanelOrientation::LeftUp => PanelOrientation::LeftUp,
        wire::PanelOrientation::RightUp => PanelOrientation::RightUp,
    }
}

/// `EnumTraits<PrivacyScreenState>::ToMojom`.
pub fn privacy_screen_state_to_mojom(state: PrivacyScreenState) -> wire::PrivacyScreenState {
    match state {
        PrivacyScreenState::Disabled => wire::PrivacyScreenState::Disabled,
        PrivacyScreenState::Enabled => wire::PrivacyScreenState::Enabled,
        PrivacyScreenState::DisabledLocked => wire::PrivacyScreenState::DisabledLocked,
        PrivacyScreenState::EnabledLocked => wire::PrivacyScreenState::EnabledLocked,
        PrivacyScreenState::NotSupported => wire::PrivacyScreenState::NotSupported,
    }
}

/// `EnumTraits<PrivacyScreenState>::FromMojom`.
pub fn privacy_screen_state_from_mojom(state: wire::PrivacyScreenState) -> PrivacyScreenState {
    match state {
        wire::PrivacyScreenState::Disabled => PrivacyScreenState::Disabled,
        wire::PrivacyScreenState::Enabled => PrivacyScreenState::Enabled,
        wire::PrivacyScreenState::DisabledLocked => PrivacyScreenState::DisabledLocked,
        wire::PrivacyScreenState::EnabledLocked => PrivacyScreenState::EnabledLocked,
        wire::PrivacyScreenState::NotSupported => PrivacyScreenState::NotSupported,
    }
}

/// `EnumTraits<VariableRefreshRateState>::ToMojom`.
pub fn variable_refresh_rate_state_to_mojom(
    state: VariableRefreshRateState,
) -> wire::VariableRefreshRateState {
    match state {
        VariableRefreshRateState::Disabled => wire::VariableRefreshRateState::Disabled,
        VariableRefreshRateState::Enabled => wire::VariableRefreshRateState::Enabled,
        VariableRefreshRateState::NotCapable => wire::VariableRefreshRateState::NotCapable,
    }
}

/// `EnumTraits<VariableRefreshRateState>::FromMojom`.
pub fn variable_refresh_rate_state_from_mojom(
    state: wire::VariableRefreshRateState,
) -> VariableRefreshRateState {
    match state {
        wire::VariableRefreshRateState::Disabled => VariableRefreshRateState::Disabled,
        wire::VariableRefreshRateState::Enabled => VariableRefreshRateState::Enabled,
        wire::VariableRefreshRateState::NotCapable => VariableRefreshRateState::NotCapable,
    }
}

/// The bit of `flag` in the `ModesetFlags` bitmask: `ModesetFlag` values start at
/// zero, so `TestModeset` is bit 0 (`base::EnumSet::ToEnumBitmask`).
fn modeset_flag_bit(flag: ModesetFlag) -> u64 {
    1u64 << (flag as u32)
}

/// The flags in the bitmask, in the order of `ModesetFlag`.
const MODESET_FLAGS: [ModesetFlag; 3] = [
    ModesetFlag::TestModeset,
    ModesetFlag::CommitModeset,
    ModesetFlag::SeamlessModeset,
];

/// `StructTraits<ModesetFlagsDataView, ModesetFlags>::bitmask`: the
/// `base::EnumSet::ToEnumBitmask` of the flags.
pub fn modeset_flags_bitmask(flags: &ModesetFlags) -> u64 {
    flags
        .iter()
        .fold(0, |bitmask, flag| bitmask | modeset_flag_bit(*flag))
}

/// `StructTraits<ModesetFlagsDataView, ModesetFlags>::Read`.
///
/// `base::EnumSet::FromEnumBitmask` keeps the bits of the `ModesetFlag` values
/// only, so bits above the last value are dropped, as the C++ `std::bitset` does.
/// The C++ always returns true, so the result is always `Some`.
pub fn modeset_flags_read(data: &wire::ModesetFlagsDataView) -> Option<ModesetFlags> {
    let bitmask = data.bitmask();
    Some(
        MODESET_FLAGS
            .iter()
            .filter(|flag| bitmask & modeset_flag_bit(**flag) != 0)
            .copied()
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_connection_type_values_match_the_mojom_values() {
        assert_eq!(wire::DisplayConnectionType::DisplayPort as u32, 32);
        assert_eq!(wire::DisplayConnectionType::Network as u32, 64);
        let all = [
            DisplayConnectionType::None,
            DisplayConnectionType::Unknown,
            DisplayConnectionType::Internal,
            DisplayConnectionType::Vga,
            DisplayConnectionType::Hdmi,
            DisplayConnectionType::Dvi,
            DisplayConnectionType::DisplayPort,
            DisplayConnectionType::Network,
        ];
        for value in all {
            assert_eq!(
                display_connection_type_from_mojom(display_connection_type_to_mojom(value)),
                value
            );
        }
    }

    #[test]
    fn hdcp_state_round_trips() {
        for value in [HdcpState::Undesired, HdcpState::Desired, HdcpState::Enabled] {
            assert_eq!(hdcp_state_from_mojom(hdcp_state_to_mojom(value)), value);
        }
        assert_eq!(
            hdcp_state_to_mojom(HdcpState::Enabled),
            wire::HdcpState::Enabled
        );
    }

    #[test]
    fn content_protection_method_round_trips() {
        for value in [
            ContentProtectionMethod::None,
            ContentProtectionMethod::HdcpType0,
            ContentProtectionMethod::HdcpType1,
        ] {
            assert_eq!(
                content_protection_method_from_mojom(content_protection_method_to_mojom(value)),
                value
            );
        }
        assert_eq!(
            content_protection_method_to_mojom(ContentProtectionMethod::HdcpType1),
            wire::ContentProtectionMethod::HdcpType1
        );
    }

    #[test]
    fn panel_orientation_round_trips_and_keeps_the_mojom_order() {
        for value in [
            PanelOrientation::Normal,
            PanelOrientation::BottomUp,
            PanelOrientation::LeftUp,
            PanelOrientation::RightUp,
        ] {
            assert_eq!(
                panel_orientation_from_mojom(panel_orientation_to_mojom(value)),
                value
            );
        }
        assert_eq!(wire::PanelOrientation::RightUp as u32, 3);
    }

    #[test]
    fn privacy_screen_state_round_trips() {
        for value in [
            PrivacyScreenState::Disabled,
            PrivacyScreenState::Enabled,
            PrivacyScreenState::DisabledLocked,
            PrivacyScreenState::EnabledLocked,
            PrivacyScreenState::NotSupported,
        ] {
            assert_eq!(
                privacy_screen_state_from_mojom(privacy_screen_state_to_mojom(value)),
                value
            );
        }
        assert_eq!(
            privacy_screen_state_to_mojom(PrivacyScreenState::NotSupported) as u32,
            4
        );
    }

    #[test]
    fn variable_refresh_rate_state_round_trips() {
        for value in [
            VariableRefreshRateState::Disabled,
            VariableRefreshRateState::Enabled,
            VariableRefreshRateState::NotCapable,
        ] {
            assert_eq!(
                variable_refresh_rate_state_from_mojom(variable_refresh_rate_state_to_mojom(value)),
                value
            );
        }
    }

    #[test]
    fn modeset_flags_bitmask_sets_one_bit_per_flag() {
        let mut flags = ModesetFlags::new();
        assert_eq!(modeset_flags_bitmask(&flags), 0);
        flags.insert(ModesetFlag::TestModeset);
        assert_eq!(modeset_flags_bitmask(&flags), 1);
        flags.insert(ModesetFlag::SeamlessModeset);
        assert_eq!(modeset_flags_bitmask(&flags), 0b101);
    }

    #[test]
    fn modeset_flags_read_keeps_known_bits_and_drops_the_rest() {
        let data = wire::ModesetFlagsDataView::new(0b1111_0010);
        let flags = modeset_flags_read(&data);
        let expected: ModesetFlags = [ModesetFlag::CommitModeset].into_iter().collect();
        assert_eq!(flags, Some(expected));
    }

    #[test]
    fn modeset_flags_bitmask_round_trips() {
        let flags: ModesetFlags = [ModesetFlag::CommitModeset, ModesetFlag::SeamlessModeset]
            .into_iter()
            .collect();
        let data = wire::ModesetFlagsDataView::new(modeset_flags_bitmask(&flags));
        assert_eq!(modeset_flags_read(&data), Some(flags));
    }
}
