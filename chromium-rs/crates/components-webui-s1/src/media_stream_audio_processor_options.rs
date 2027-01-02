// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The audio processing options of a media stream, Blink's
//! `third_party/blink/renderer/platform/mediastream/
//! media_stream_audio_processor_options.{h,cc}`.
//!
//! The C++ functions read `media::IsSystemLoopbackAsAecReferenceEnabled()` and
//! related switches as globals. Here they are methods of
//! [`EchoCancelSwitches`], which [`FeatureList`] implements through
//! `media_base_s2::media_switches`. The build flags (`BUILDFLAG(...)`) are the
//! `BUILD_*` constants of `media_base_s2::media_switches`.
//!
//! The build flag `CHROME_WIDE_ECHO_CANCELLATION` is the constant
//! `BUILD_CHROME_WIDE_ECHO_CANCELLATION` of `media_base_s2`. Where the C++
//! compares or defaults differently under it, the Rust code tests that constant,
//! so both values of the flag run the same code. The `VoiceIsolationType::Default`
//! variant is kept in both cases; only its default value depends on the flag.

use chromium_base::feature::FeatureList;
use media_base_s1::audio_parameters::ECHO_CANCELLER;
use media_base_s2::media_switches::{
    is_chrome_wide_echo_cancellation_enabled, is_system_loopback_as_aec_reference_enabled,
    is_system_loopback_as_aec_reference_forced_on, BUILD_CHROME_WIDE_ECHO_CANCELLATION,
};

/// `kEchoCancellationModeAll`.
pub const ECHO_CANCELLATION_MODE_ALL: &str = "all";

/// `kEchoCancellationModeRemoteOnly`.
pub const ECHO_CANCELLATION_MODE_REMOTE_ONLY: &str = "remote-only";

/// `blink::EchoCancellationMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum EchoCancellationMode {
    /// `kDisabled`.
    Disabled = 0,
    /// `kBrowserDecides`, the default.
    BrowserDecides = 1,
    /// `kRemoteOnly`.
    RemoteOnly = 2,
    /// `kAll`.
    All = 3,
}

impl EchoCancellationMode {
    /// `kMaxValue`, the same as `kAll`.
    pub const MAX_VALUE: EchoCancellationMode = EchoCancellationMode::All;
}

/// `EchoCancellationModeToString`.
pub const fn echo_cancellation_mode_to_string(mode: EchoCancellationMode) -> &'static str {
    match mode {
        EchoCancellationMode::Disabled => "disabled",
        EchoCancellationMode::BrowserDecides => "browser-decides",
        EchoCancellationMode::All => ECHO_CANCELLATION_MODE_ALL,
        EchoCancellationMode::RemoteOnly => ECHO_CANCELLATION_MODE_REMOTE_ONLY,
    }
}

/// `AudioProcessingProperties::VoiceIsolationType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VoiceIsolationType {
    /// `kVoiceIsolationDefault`: the voice isolation the system selects. The
    /// C++ enum has it only without `CHROME_WIDE_ECHO_CANCELLATION`.
    Default,
    /// `kVoiceIsolationDisabled`.
    Disabled,
    /// `kVoiceIsolationEnabled`.
    Enabled,
}

/// `AudioProcessingProperties::kVoiceIsolationDefaultValue`.
pub const VOICE_ISOLATION_DEFAULT_VALUE: VoiceIsolationType = if BUILD_CHROME_WIDE_ECHO_CANCELLATION
{
    VoiceIsolationType::Disabled
} else {
    VoiceIsolationType::Default
};

/// `blink::AudioProcessingProperties`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioProcessingProperties {
    /// `echo_cancellation_mode`, `kBrowserDecides` by default.
    pub echo_cancellation_mode: EchoCancellationMode,
    /// `auto_gain_control`, true by default.
    pub auto_gain_control: bool,
    /// `noise_suppression`, true by default.
    pub noise_suppression: bool,
    /// `voice_isolation`, [`VOICE_ISOLATION_DEFAULT_VALUE`] by default.
    pub voice_isolation: VoiceIsolationType,
}

impl Default for AudioProcessingProperties {
    fn default() -> Self {
        AudioProcessingProperties {
            echo_cancellation_mode: EchoCancellationMode::BrowserDecides,
            auto_gain_control: true,
            noise_suppression: true,
            voice_isolation: VOICE_ISOLATION_DEFAULT_VALUE,
        }
    }
}

static DISABLED_PROPERTIES: AudioProcessingProperties = AudioProcessingProperties {
    echo_cancellation_mode: EchoCancellationMode::Disabled,
    auto_gain_control: false,
    noise_suppression: false,
    voice_isolation: VOICE_ISOLATION_DEFAULT_VALUE,
};

impl AudioProcessingProperties {
    /// `AudioProcessingProperties::Disabled()`: disables the properties that
    /// are enabled by default.
    pub fn disabled() -> &'static AudioProcessingProperties {
        &DISABLED_PROPERTIES
    }

    /// `HasSameSessionIdentityProperties`. The voice isolation counts here only
    /// in the chrome-wide build.
    pub fn has_same_session_identity_properties(&self, other: &Self) -> bool {
        self.echo_cancellation_mode == other.echo_cancellation_mode
            && (!BUILD_CHROME_WIDE_ECHO_CANCELLATION
                || self.voice_isolation == other.voice_isolation)
    }

    /// `HasSameInterlockingProperties`. The voice isolation counts here only
    /// outside the chrome-wide build.
    pub fn has_same_interlocking_properties(&self, other: &Self) -> bool {
        self.auto_gain_control == other.auto_gain_control
            && self.noise_suppression == other.noise_suppression
            && (BUILD_CHROME_WIDE_ECHO_CANCELLATION
                || self.voice_isolation == other.voice_isolation)
    }

    /// `ToString`. The text ends with ", " as in the C++.
    pub fn to_string_for_log(&self) -> String {
        format!(
            "echo_cancellation_mode: {}, auto_gain_control: {}, noise_suppression: {}, ",
            echo_cancellation_mode_to_string(self.echo_cancellation_mode),
            self.auto_gain_control,
            self.noise_suppression,
        )
    }
}

/// The switches that [`EchoCanceller`] reads. The C++ reads them as globals.
pub trait EchoCancelSwitches {
    /// `media::IsChromeWideEchoCancellationEnabled()`.
    fn is_chrome_wide_echo_cancellation_enabled(&self) -> bool;
    /// `media::IsSystemLoopbackAsAecReferenceEnabled()`.
    fn is_system_loopback_as_aec_reference_enabled(&self) -> bool;
    /// `media::IsSystemLoopbackAsAecReferenceForcedOn()`.
    fn is_system_loopback_as_aec_reference_forced_on(&self) -> bool;
}

impl EchoCancelSwitches for FeatureList {
    fn is_chrome_wide_echo_cancellation_enabled(&self) -> bool {
        is_chrome_wide_echo_cancellation_enabled(self)
    }

    fn is_system_loopback_as_aec_reference_enabled(&self) -> bool {
        is_system_loopback_as_aec_reference_enabled(self)
    }

    fn is_system_loopback_as_aec_reference_forced_on(&self) -> bool {
        is_system_loopback_as_aec_reference_forced_on(self)
    }
}

/// `EchoCanceller::IsPlatformAecAvailable`. `available_platform_effects` is a
/// bit mask of `media::AudioParameters` effects.
pub const fn is_platform_aec_available(available_platform_effects: i32) -> bool {
    available_platform_effects & ECHO_CANCELLER != 0
}

/// `EchoCanceller::IsSystemWideAecAvailable`.
pub fn is_system_wide_aec_available(
    available_platform_effects: i32,
    switches: &impl EchoCancelSwitches,
) -> bool {
    is_platform_aec_available(available_platform_effects)
        || switches.is_system_loopback_as_aec_reference_enabled()
}

/// `blink::EchoCanceller::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EchoCancellerType {
    /// `kNone`.
    None,
    /// `kPlatformProvided`.
    PlatformProvided,
    /// `kChromeWide`.
    ChromeWide,
    /// `kLoopbackBased`.
    LoopbackBased,
    /// `kPeerConnection`.
    PeerConnection,
}

/// `EchoCanceller::ApmLocation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ApmLocation {
    /// `kRenderer`.
    Renderer,
    /// `kAudioService`.
    AudioService,
}

/// `blink::EchoCanceller`: the echo canceller that a set of options chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EchoCanceller {
    type_: EchoCancellerType,
}

impl EchoCanceller {
    fn new(type_: EchoCancellerType) -> Self {
        EchoCanceller { type_ }
    }

    /// `EchoCanceller::From(const AudioProcessingProperties&, int)`.
    pub fn from_properties(
        properties: &AudioProcessingProperties,
        available_platform_effects: i32,
        switches: &impl EchoCancelSwitches,
    ) -> Self {
        Self::from_mode(
            properties.echo_cancellation_mode,
            available_platform_effects,
            switches,
        )
    }

    /// `EchoCanceller::From(EchoCancellationMode, int)`.
    ///
    /// # Panics
    ///
    /// For `EchoCancellationMode::All`, if the system-wide echo canceller is
    /// not available: the C++ `CHECK` in `GetSystemWideAec`.
    pub fn from_mode(
        mode: EchoCancellationMode,
        available_platform_effects: i32,
        switches: &impl EchoCancelSwitches,
    ) -> Self {
        let type_ = match mode {
            EchoCancellationMode::Disabled => EchoCancellerType::None,
            EchoCancellationMode::BrowserDecides => {
                get_preferred_aec(available_platform_effects, switches)
            }
            EchoCancellationMode::RemoteOnly => EchoCancellerType::PeerConnection,
            EchoCancellationMode::All => get_system_wide_aec(available_platform_effects, switches),
        };
        Self::new(type_)
    }

    /// `EchoCanceller::MakeForTesting`.
    pub fn make_for_testing(type_: EchoCancellerType) -> Self {
        Self::new(type_)
    }

    /// `type()`.
    pub fn type_(&self) -> EchoCancellerType {
        self.type_
    }

    /// `IsEnabled()`.
    pub fn is_enabled(&self) -> bool {
        self.type_ != EchoCancellerType::None
    }

    /// `IsPlatformProvided()`.
    pub fn is_platform_provided(&self) -> bool {
        self.type_ == EchoCancellerType::PlatformProvided
    }

    /// `IsChromeProvided()`.
    pub fn is_chrome_provided(&self) -> bool {
        matches!(
            self.type_,
            EchoCancellerType::ChromeWide
                | EchoCancellerType::LoopbackBased
                | EchoCancellerType::PeerConnection
        )
    }

    /// `NeedSystemLoopback()`.
    pub fn need_system_loopback(&self) -> bool {
        self.type_ == EchoCancellerType::LoopbackBased
    }

    /// `GetApmLocation()`.
    pub fn get_apm_location(&self, switches: &impl EchoCancelSwitches) -> ApmLocation {
        if matches!(
            self.type_,
            EchoCancellerType::PeerConnection | EchoCancellerType::PlatformProvided
        ) {
            return ApmLocation::Renderer;
        }
        if matches!(
            self.type_,
            EchoCancellerType::ChromeWide | EchoCancellerType::LoopbackBased
        ) {
            return ApmLocation::AudioService;
        }
        if switches.is_chrome_wide_echo_cancellation_enabled() {
            return ApmLocation::AudioService;
        }
        ApmLocation::Renderer
    }

    /// `ToString()`.
    pub const fn to_string_name(&self) -> &'static str {
        match self.type_ {
            EchoCancellerType::None => "None",
            EchoCancellerType::PlatformProvided => "PlatformProvided",
            EchoCancellerType::ChromeWide => "ChromeWide",
            EchoCancellerType::LoopbackBased => "LoopbackBased",
            EchoCancellerType::PeerConnection => "PeerConnection",
        }
    }
}

/// `EchoCanceller::GetPreferredAec`.
fn get_preferred_aec(
    available_platform_effects: i32,
    switches: &impl EchoCancelSwitches,
) -> EchoCancellerType {
    if switches.is_system_loopback_as_aec_reference_forced_on() {
        return EchoCancellerType::LoopbackBased;
    }
    // The platform AEC effect is only exposed where platform echo cancellation
    // is a default behaviour or enforced by a feature flag.
    if is_platform_aec_available(available_platform_effects) {
        return EchoCancellerType::PlatformProvided;
    }
    if switches.is_chrome_wide_echo_cancellation_enabled() {
        return EchoCancellerType::ChromeWide;
    }
    EchoCancellerType::PeerConnection
}

/// `EchoCanceller::GetSystemWideAec`.
///
/// # Panics
///
/// If the platform echo canceller is not available, as the C++ `CHECK` does.
fn get_system_wide_aec(
    available_platform_effects: i32,
    switches: &impl EchoCancelSwitches,
) -> EchoCancellerType {
    if switches.is_system_loopback_as_aec_reference_enabled() {
        return EchoCancellerType::LoopbackBased;
    }
    assert!(
        is_platform_aec_available(available_platform_effects),
        "system-wide echo cancellation needs the platform echo canceller"
    );
    EchoCancellerType::PlatformProvided
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Switches with fixed answers, so that every branch can be reached.
    #[derive(Clone, Copy)]
    struct FakeSwitches {
        chrome_wide: bool,
        loopback: bool,
        forced_on: bool,
    }

    impl EchoCancelSwitches for FakeSwitches {
        fn is_chrome_wide_echo_cancellation_enabled(&self) -> bool {
            self.chrome_wide
        }
        fn is_system_loopback_as_aec_reference_enabled(&self) -> bool {
            self.loopback
        }
        fn is_system_loopback_as_aec_reference_forced_on(&self) -> bool {
            self.forced_on
        }
    }

    const NONE: FakeSwitches = FakeSwitches {
        chrome_wide: false,
        loopback: false,
        forced_on: false,
    };

    #[test]
    fn mode_strings() {
        assert_eq!(
            echo_cancellation_mode_to_string(EchoCancellationMode::Disabled),
            "disabled"
        );
        assert_eq!(
            echo_cancellation_mode_to_string(EchoCancellationMode::BrowserDecides),
            "browser-decides"
        );
        assert_eq!(
            echo_cancellation_mode_to_string(EchoCancellationMode::All),
            "all"
        );
        assert_eq!(
            echo_cancellation_mode_to_string(EchoCancellationMode::RemoteOnly),
            "remote-only"
        );
        assert_eq!(EchoCancellationMode::MAX_VALUE, EchoCancellationMode::All);
    }

    #[test]
    fn defaults_match_the_struct_initialisers() {
        let props = AudioProcessingProperties::default();
        assert_eq!(
            props.echo_cancellation_mode,
            EchoCancellationMode::BrowserDecides
        );
        assert!(props.auto_gain_control);
        assert!(props.noise_suppression);
        assert_eq!(props.voice_isolation, VOICE_ISOLATION_DEFAULT_VALUE);
    }

    #[test]
    fn disabled_turns_off_the_defaults() {
        let disabled = AudioProcessingProperties::disabled();
        assert_eq!(
            disabled.echo_cancellation_mode,
            EchoCancellationMode::Disabled
        );
        assert!(!disabled.auto_gain_control);
        assert!(!disabled.noise_suppression);
    }

    #[test]
    fn same_properties_compare_by_group() {
        let base = AudioProcessingProperties::default();
        let mut other = base;
        other.echo_cancellation_mode = EchoCancellationMode::RemoteOnly;
        assert!(!base.has_same_session_identity_properties(&other));
        assert!(base.has_same_interlocking_properties(&other));

        let mut agc = base;
        agc.auto_gain_control = false;
        assert!(base.has_same_session_identity_properties(&agc));
        assert!(!base.has_same_interlocking_properties(&agc));
    }

    #[test]
    fn voice_isolation_compares_in_the_group_of_its_build() {
        let base = AudioProcessingProperties::default();
        let mut other = base;
        other.voice_isolation = VoiceIsolationType::Enabled;
        // Outside the chrome-wide build the voice isolation is an interlocking
        // property, so it is compared in the second group.
        assert_eq!(
            base.has_same_interlocking_properties(&other),
            BUILD_CHROME_WIDE_ECHO_CANCELLATION
        );
        assert_eq!(
            base.has_same_session_identity_properties(&other),
            !BUILD_CHROME_WIDE_ECHO_CANCELLATION
        );
    }

    #[test]
    fn to_string_keeps_the_trailing_separator() {
        let props = AudioProcessingProperties::default();
        assert_eq!(
            props.to_string_for_log(),
            "echo_cancellation_mode: browser-decides, auto_gain_control: true, \
             noise_suppression: true, "
        );
    }

    #[test]
    fn platform_aec_is_a_bit_test() {
        assert!(is_platform_aec_available(ECHO_CANCELLER));
        assert!(is_platform_aec_available(ECHO_CANCELLER | 0x40));
        assert!(!is_platform_aec_available(0));
        assert!(!is_platform_aec_available(0x40));
    }

    #[test]
    fn system_wide_availability_uses_the_loopback_switch() {
        assert!(!is_system_wide_aec_available(0, &NONE));
        let loopback = FakeSwitches {
            loopback: true,
            ..NONE
        };
        assert!(is_system_wide_aec_available(0, &loopback));
    }

    #[test]
    fn browser_decides_prefers_loopback_then_platform_then_chrome_wide() {
        let forced = FakeSwitches {
            forced_on: true,
            ..NONE
        };
        let e = EchoCanceller::from_mode(
            EchoCancellationMode::BrowserDecides,
            ECHO_CANCELLER,
            &forced,
        );
        assert_eq!(e.type_(), EchoCancellerType::LoopbackBased);

        let e =
            EchoCanceller::from_mode(EchoCancellationMode::BrowserDecides, ECHO_CANCELLER, &NONE);
        assert_eq!(e.type_(), EchoCancellerType::PlatformProvided);

        let chrome_wide = FakeSwitches {
            chrome_wide: true,
            ..NONE
        };
        let e = EchoCanceller::from_mode(EchoCancellationMode::BrowserDecides, 0, &chrome_wide);
        assert_eq!(e.type_(), EchoCancellerType::ChromeWide);

        let e = EchoCanceller::from_mode(EchoCancellationMode::BrowserDecides, 0, &NONE);
        assert_eq!(e.type_(), EchoCancellerType::PeerConnection);
    }

    #[test]
    fn disabled_and_remote_only_do_not_look_at_the_platform() {
        let e = EchoCanceller::from_mode(EchoCancellationMode::Disabled, ECHO_CANCELLER, &NONE);
        assert_eq!(e.type_(), EchoCancellerType::None);
        assert!(!e.is_enabled());
        let e = EchoCanceller::from_mode(EchoCancellationMode::RemoteOnly, ECHO_CANCELLER, &NONE);
        assert_eq!(e.type_(), EchoCancellerType::PeerConnection);
        assert!(e.is_chrome_provided());
    }

    #[test]
    fn all_uses_loopback_or_platform() {
        let loopback = FakeSwitches {
            loopback: true,
            ..NONE
        };
        let e = EchoCanceller::from_mode(EchoCancellationMode::All, 0, &loopback);
        assert_eq!(e.type_(), EchoCancellerType::LoopbackBased);
        assert!(e.need_system_loopback());

        let e = EchoCanceller::from_mode(EchoCancellationMode::All, ECHO_CANCELLER, &NONE);
        assert_eq!(e.type_(), EchoCancellerType::PlatformProvided);
        assert!(e.is_platform_provided());
    }

    #[test]
    #[should_panic(expected = "platform echo canceller")]
    fn all_without_any_echo_canceller_panics_like_the_check() {
        let _ = EchoCanceller::from_mode(EchoCancellationMode::All, 0, &NONE);
    }

    #[test]
    fn apm_location_follows_the_type_then_the_switch() {
        let renderer = EchoCanceller::make_for_testing(EchoCancellerType::PeerConnection);
        assert_eq!(renderer.get_apm_location(&NONE), ApmLocation::Renderer);
        let platform = EchoCanceller::make_for_testing(EchoCancellerType::PlatformProvided);
        assert_eq!(platform.get_apm_location(&NONE), ApmLocation::Renderer);
        let chrome = EchoCanceller::make_for_testing(EchoCancellerType::ChromeWide);
        assert_eq!(chrome.get_apm_location(&NONE), ApmLocation::AudioService);
        let loopback = EchoCanceller::make_for_testing(EchoCancellerType::LoopbackBased);
        assert_eq!(loopback.get_apm_location(&NONE), ApmLocation::AudioService);

        let none = EchoCanceller::make_for_testing(EchoCancellerType::None);
        assert_eq!(none.get_apm_location(&NONE), ApmLocation::Renderer);
        let cw = FakeSwitches {
            chrome_wide: true,
            ..NONE
        };
        assert_eq!(none.get_apm_location(&cw), ApmLocation::AudioService);
    }

    #[test]
    fn type_names() {
        assert_eq!(
            EchoCanceller::make_for_testing(EchoCancellerType::None).to_string_name(),
            "None"
        );
        assert_eq!(
            EchoCanceller::make_for_testing(EchoCancellerType::PlatformProvided).to_string_name(),
            "PlatformProvided"
        );
        assert_eq!(
            EchoCanceller::make_for_testing(EchoCancellerType::LoopbackBased).to_string_name(),
            "LoopbackBased"
        );
    }

    #[test]
    fn is_chrome_provided_covers_three_types() {
        for (ty, expected) in [
            (EchoCancellerType::None, false),
            (EchoCancellerType::PlatformProvided, false),
            (EchoCancellerType::ChromeWide, true),
            (EchoCancellerType::LoopbackBased, true),
            (EchoCancellerType::PeerConnection, true),
        ] {
            assert_eq!(
                EchoCanceller::make_for_testing(ty).is_chrome_provided(),
                expected
            );
        }
    }
}
