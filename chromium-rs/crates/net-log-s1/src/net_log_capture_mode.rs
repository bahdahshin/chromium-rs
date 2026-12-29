// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net::NetLogCaptureMode` from `net/log/net_log_capture_mode.h` and `.cc`.

use net_base_s1::url_util::remove_credentials_from_url;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

/// How much an observer of the NetLog gets. The values are ordered from the
/// least to the most detail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum NetLogCaptureMode {
    /// Only parameters that are known to be safe to share are kept. The list
    /// is `HEAVILY_REDACTED_PARAM_ALLOWLIST`.
    HeavilyRedacted = 0,
    /// Most headers are kept. Cookies and authentication are stripped, and
    /// socket bytes are not logged.
    Default = 1,
    /// Everything from `Default`, plus cookies and authentication.
    IncludeSensitive = 2,
    /// Everything, including the bytes read and written to sockets.
    Everything = 3,
}

impl NetLogCaptureMode {
    /// `kLast`.
    pub const LAST: Self = Self::Everything;

    /// Every capture mode, from the least to the most detail.
    pub const ALL: [Self; 4] = [
        Self::HeavilyRedacted,
        Self::Default,
        Self::IncludeSensitive,
        Self::Everything,
    ];
}

/// `NetLogCaptureModeSet`: a bit for each capture mode.
pub type NetLogCaptureModeSet = u8;

/// `NetLogCaptureModeToBit`.
pub const fn net_log_capture_mode_to_bit(capture_mode: NetLogCaptureMode) -> NetLogCaptureModeSet {
    1 << (capture_mode as u8)
}

/// `NetLogCaptureModeSetContains`.
pub const fn net_log_capture_mode_set_contains(
    capture_mode: NetLogCaptureMode,
    set: NetLogCaptureModeSet,
) -> bool {
    set & net_log_capture_mode_to_bit(capture_mode) != 0
}

/// `NetLogCaptureModeSetAdd`. Returns whether the set is not empty, as the C++
/// `bool` return of the `|=` does.
pub fn net_log_capture_mode_set_add(
    value: NetLogCaptureMode,
    set: &mut NetLogCaptureModeSet,
) -> bool {
    *set |= net_log_capture_mode_to_bit(value);
    *set != 0
}

/// `NetLogCaptureIncludesSensitive`.
pub const fn net_log_capture_includes_sensitive(capture_mode: NetLogCaptureMode) -> bool {
    (capture_mode as u8) >= (NetLogCaptureMode::IncludeSensitive as u8)
}

/// `NetLogCaptureIncludesSocketBytes`.
pub const fn net_log_capture_includes_socket_bytes(capture_mode: NetLogCaptureMode) -> bool {
    matches!(capture_mode, NetLogCaptureMode::Everything)
}

/// `SanitizeUrlForNetLog`: the spec of `url`, with the credentials removed
/// unless the capture mode includes sensitive data. The bytes are the spec, so
/// they may not be UTF-8.
pub fn sanitize_url_for_net_log<D: UrlFunctions>(
    deps: &D,
    url: &GURL,
    capture_mode: NetLogCaptureMode,
) -> Vec<u8> {
    if !url.is_valid()
        || (!url.has_username() && !url.has_password())
        || net_log_capture_includes_sensitive(capture_mode)
    {
        return url.possibly_invalid_spec().to_vec();
    }
    let mut sanitized = remove_credentials_from_url(deps, url).spec().to_vec();
    sanitized.extend_from_slice(b" (credentials redacted)");
    sanitized
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_mode_hides_sensitive_data_and_socket_bytes() {
        let mode = NetLogCaptureMode::Default;
        assert!(!net_log_capture_includes_sensitive(mode));
        assert!(!net_log_capture_includes_socket_bytes(mode));
    }

    #[test]
    fn include_sensitive_mode_shows_sensitive_data_only() {
        let mode = NetLogCaptureMode::IncludeSensitive;
        assert!(net_log_capture_includes_sensitive(mode));
        assert!(!net_log_capture_includes_socket_bytes(mode));
    }

    #[test]
    fn everything_mode_shows_everything() {
        let mode = NetLogCaptureMode::Everything;
        assert!(net_log_capture_includes_sensitive(mode));
        assert!(net_log_capture_includes_socket_bytes(mode));
    }

    #[test]
    fn capture_mode_sets_hold_one_bit_per_mode() {
        let mut set: NetLogCaptureModeSet = 0;
        assert!(!net_log_capture_mode_set_contains(
            NetLogCaptureMode::Default,
            set
        ));
        assert!(net_log_capture_mode_set_add(
            NetLogCaptureMode::Default,
            &mut set
        ));
        assert!(net_log_capture_mode_set_contains(
            NetLogCaptureMode::Default,
            set
        ));
        assert!(!net_log_capture_mode_set_contains(
            NetLogCaptureMode::Everything,
            set
        ));
        assert_eq!(
            net_log_capture_mode_to_bit(NetLogCaptureMode::Everything),
            8
        );
        assert_eq!(NetLogCaptureMode::LAST, NetLogCaptureMode::Everything);
    }
}
