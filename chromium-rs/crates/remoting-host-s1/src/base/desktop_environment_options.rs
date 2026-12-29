// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Options for creating a desktop environment. Ports
//! `remoting/host/base/desktop_environment_options.{h,cc}`.

use chromium_base::time::TimeDelta;
use remoting_base_s1::session_policies::SessionPolicies;
use remoting_base_s2::session_options::SessionOptions;

use crate::webrtc_types::DesktopCaptureOptions;

/// `BUILDFLAG(IS_LINUX)`. This crate is the Linux build, so it is true. ChromeOS
/// is not Linux here.
const IS_LINUX: bool = true;

/// `AudioPlaybackMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AudioPlaybackMode {
    Unknown,
    /// Audio is played on the local (host) machine.
    LocalOnly,
    /// Audio is played on the remote (client) and the local (host) machine.
    RemoteAndLocal,
    /// Audio is played on the remote (client) machine.
    RemoteOnly,
}

impl AudioPlaybackMode {
    /// `kMaxValue`, which is `kRemoteOnly`.
    pub const MAX_VALUE: AudioPlaybackMode = AudioPlaybackMode::RemoteOnly;
}

/// `DesktopEnvironmentOptions`.
#[derive(Clone, Debug, PartialEq)]
pub struct DesktopEnvironmentOptions {
    /// True if curtain mode should be enabled by the desktop environments. Not
    /// every desktop environment supports it.
    enable_curtaining: bool,
    /// True if the local privacy overlay should be enabled on supported platforms.
    enable_privacy_overlay: bool,
    /// True if user-interactive windows should be displayed on the desktop.
    enable_user_interface: bool,
    /// True if a notification should be shown when a remote user is connected.
    enable_notifications: bool,
    /// True if the session should be terminated when local input is detected.
    terminate_upon_input: bool,
    /// True if this host has the remote WebAuthn feature enabled.
    enable_remote_webauthn: bool,
    /// True if security key (gnubby) forwarding is enabled.
    enable_security_key: bool,
    /// True if the video capturer should run on a dedicated thread.
    capture_video_on_dedicated_thread: bool,
    /// Maximum session duration after which the session is terminated.
    maximum_session_duration: TimeDelta,
    /// Audio playback mode for the session.
    audio_playback_mode: AudioPlaybackMode,
    /// The options to initialize the desktop capturer.
    desktop_capture_options: DesktopCaptureOptions,
}

impl Default for DesktopEnvironmentOptions {
    /// The default constructor, which calls `Initialize`.
    fn default() -> Self {
        let mut options = Self {
            enable_curtaining: false,
            enable_privacy_overlay: false,
            enable_user_interface: true,
            enable_notifications: true,
            terminate_upon_input: false,
            enable_remote_webauthn: false,
            enable_security_key: false,
            capture_video_on_dedicated_thread: false,
            maximum_session_duration: TimeDelta::default(),
            audio_playback_mode: AudioPlaybackMode::RemoteAndLocal,
            desktop_capture_options: DesktopCaptureOptions::default(),
        };
        options.initialize();
        options
    }
}

impl DesktopEnvironmentOptions {
    /// Returns the options with default parameters, and with the capture
    /// options from `DesktopCaptureOptions::CreateDefault()`.
    pub fn create_default() -> Self {
        let mut options = Self {
            desktop_capture_options: DesktopCaptureOptions::create_default(),
            ..Self::default()
        };
        options.initialize();
        options
    }

    /// Sets the defaults that both constructors share. Apple builds also set
    /// `allow_iosurface`, which is not ported.
    fn initialize(&mut self) {
        self.desktop_capture_options.detect_updated_region = true;
    }

    pub fn enable_curtaining(&self) -> bool {
        self.enable_curtaining
    }

    pub fn set_enable_curtaining(&mut self, enabled: bool) {
        self.enable_curtaining = enabled;
    }

    pub fn enable_privacy_overlay(&self) -> bool {
        self.enable_privacy_overlay
    }

    pub fn set_enable_privacy_overlay(&mut self, enabled: bool) {
        self.enable_privacy_overlay = enabled;
    }

    pub fn enable_user_interface(&self) -> bool {
        self.enable_user_interface
    }

    pub fn set_enable_user_interface(&mut self, enabled: bool) {
        self.enable_user_interface = enabled;
    }

    pub fn enable_notifications(&self) -> bool {
        self.enable_notifications
    }

    pub fn set_enable_notifications(&mut self, enabled: bool) {
        self.enable_notifications = enabled;
    }

    pub fn terminate_upon_input(&self) -> bool {
        self.terminate_upon_input
    }

    pub fn set_terminate_upon_input(&mut self, enabled: bool) {
        self.terminate_upon_input = enabled;
    }

    pub fn enable_remote_webauthn(&self) -> bool {
        self.enable_remote_webauthn
    }

    pub fn set_enable_remote_webauthn(&mut self, enabled: bool) {
        self.enable_remote_webauthn = enabled;
    }

    pub fn enable_security_key(&self) -> bool {
        self.enable_security_key
    }

    pub fn set_enable_security_key(&mut self, enabled: bool) {
        self.enable_security_key = enabled;
    }

    pub fn maximum_session_duration(&self) -> TimeDelta {
        self.maximum_session_duration
    }

    pub fn set_maximum_session_duration(&mut self, duration: TimeDelta) {
        self.maximum_session_duration = duration;
    }

    /// `capture_video_on_dedicated_thread()`, for the Linux build: the stored
    /// value.
    pub fn capture_video_on_dedicated_thread(&self) -> bool {
        self.capture_video_on_dedicated_thread_for(IS_LINUX)
    }

    /// `capture_video_on_dedicated_thread()` with the platform as a parameter, so
    /// that the other branch, which returns false, can be tested. The C++ returns
    /// the stored value only on Linux.
    fn capture_video_on_dedicated_thread_for(&self, is_linux: bool) -> bool {
        is_linux && self.capture_video_on_dedicated_thread
    }

    pub fn set_capture_video_on_dedicated_thread(&mut self, use_dedicated_thread: bool) {
        self.capture_video_on_dedicated_thread = use_dedicated_thread;
    }

    pub fn audio_playback_mode(&self) -> AudioPlaybackMode {
        self.audio_playback_mode
    }

    pub fn set_audio_playback_mode(&mut self, mode: AudioPlaybackMode) {
        self.audio_playback_mode = mode;
    }

    /// `desktop_capture_options() const`.
    pub fn desktop_capture_options(&self) -> &DesktopCaptureOptions {
        &self.desktop_capture_options
    }

    /// `desktop_capture_options()`, the non-const overload.
    pub fn desktop_capture_options_mut(&mut self) -> &mut DesktopCaptureOptions {
        &mut self.desktop_capture_options
    }

    /// Reads the configuration from `options`. Options that are not set keep
    /// their value. The Apple and Windows options are not ported. The
    /// PipeWire options are set as on Linux builds with PipeWire, which is
    /// assumed here: `WEBRTC_USE_PIPEWIRE` is not checked.
    pub fn apply_session_options(&mut self, options: &SessionOptions) {
        // This field is for test purposes. Usually it should not be set to false.
        if let Some(detect_updated_region) = options.detect_updated_region {
            self.desktop_capture_options.detect_updated_region = detect_updated_region;
        }
        if let Some(use_dedicated_thread) = options.capture_video_on_dedicated_thread {
            self.set_capture_video_on_dedicated_thread(use_dedicated_thread);
        }
        if let Some(enabled) = options.enable_privacy_overlay {
            self.set_enable_privacy_overlay(enabled);
        }
        self.desktop_capture_options.allow_pipewire = true;
        self.desktop_capture_options.pipewire_use_damage_region = true;
    }

    /// Reads the configuration from `policies`.
    pub fn apply_session_policies(&mut self, policies: &SessionPolicies) {
        if let Some(curtain_required) = policies.curtain_required {
            self.set_enable_curtaining(curtain_required);
        }
        // `allow_webauthn_forwarding` does not override `enable_remote_webauthn`
        // if it was not enabled for this connection mode.
        if self.enable_remote_webauthn() {
            if let Some(allowed) = policies.allow_webauthn_forwarding {
                self.set_enable_remote_webauthn(allowed);
            }
        }
        if self.enable_security_key() {
            if let Some(allowed) = policies.allow_security_key_forwarding {
                self.set_enable_security_key(allowed);
            }
        }
        if !policies.is_host_to_client_audio_allowed() {
            self.set_audio_playback_mode(AudioPlaybackMode::LocalOnly);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The other two tests of the C++ file check the ScreenCaptureKit capturer
    // that only the Apple build sets. They are not ported.
    #[test]
    fn dedicated_thread_is_only_used_on_linux() {
        let mut options = DesktopEnvironmentOptions::default();
        options.set_capture_video_on_dedicated_thread(true);
        assert!(options.capture_video_on_dedicated_thread());
        assert!(options.capture_video_on_dedicated_thread_for(true));
        // The ChromeOS branch of the C++ returns false.
        assert!(!options.capture_video_on_dedicated_thread_for(false));
    }

    #[test]
    fn disabled_privacy_overlay_does_not_enable_sck_capturer() {
        let mut options = DesktopEnvironmentOptions::default();
        let session_options = SessionOptions {
            enable_privacy_overlay: Some(false),
            ..SessionOptions::default()
        };
        options.apply_session_options(&session_options);

        assert!(!options.enable_privacy_overlay());
        assert!(!options.desktop_capture_options().allow_sck_capturer);
    }
}
