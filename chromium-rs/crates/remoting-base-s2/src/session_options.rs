// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Session based host options, sent from the client. Ports
//! `remoting/base/session_options.{h,cc}`.
//!
//! The Mac and Windows options (`Enable-Sck-Capturer`, `Allow-Dxgi-Capturer`)
//! are not in this port, because only the Linux side is ported. The other
//! options are the same on every system.

use std::fmt;

use chromium_base::strings::string_to_int;
use chromium_base::value::{Dict, Value};
use remoting_base_s1::session_options_constants::{
    SESSION_OPTION_AV1_ACTIVE_MAP, SESSION_OPTION_AV1_ENCODER_SPEED,
    SESSION_OPTION_CAPTURE_VIDEO_ON_DEDICATED_THREAD, SESSION_OPTION_DETECT_UPDATED_REGION,
    SESSION_OPTION_DISABLE_UDP, SESSION_OPTION_ENABLE_PRIVACY_OVERLAY,
    SESSION_OPTION_TERMINATE_LOCAL_SESSION, SESSION_OPTION_VP9_ENCODER_SPEED,
};

/// The boolean option keys, in the order of the C++ `kBoolFieldsMap` (sorted by
/// key). `operator<<` prints them in this order.
const BOOL_KEYS: [&str; 6] = [
    SESSION_OPTION_AV1_ACTIVE_MAP,
    SESSION_OPTION_CAPTURE_VIDEO_ON_DEDICATED_THREAD,
    SESSION_OPTION_DETECT_UPDATED_REGION,
    SESSION_OPTION_DISABLE_UDP,
    SESSION_OPTION_ENABLE_PRIVACY_OVERLAY,
    SESSION_OPTION_TERMINATE_LOCAL_SESSION,
];

/// The integer option keys, in the order of the C++ `kIntFieldsMap`.
const INT_KEYS: [&str; 2] = [
    SESSION_OPTION_AV1_ENCODER_SPEED,
    SESSION_OPTION_VP9_ENCODER_SPEED,
];

/// `ParseBool`. An empty value is true.
fn parse_bool(value: &str) -> Option<bool> {
    let lowercase_value = value.to_ascii_lowercase();
    if lowercase_value.is_empty() || lowercase_value == "true" || lowercase_value == "1" {
        return Some(true);
    }
    if lowercase_value == "false" || lowercase_value == "0" {
        return Some(false);
    }
    // C++ logs a warning here. Logging is not ported.
    None
}

/// `ParseInt`.
fn parse_int(value: &str) -> Option<i32> {
    // C++ logs a warning here. Logging is not ported.
    string_to_int::<i32>(value)
}

/// Session based host options sent from the client. A `None` option means the
/// option is unset, and the default value of each field is used.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionOptions {
    /// Whether to detect updated regions when capturing the screen. Unset means
    /// false. Key: `Detect-Updated-Region`.
    pub detect_updated_region: Option<bool>,
    /// Whether video capture should run on a dedicated thread. Unset means
    /// false. Key: `Capture-Video-On-Dedicated-Thread`.
    pub capture_video_on_dedicated_thread: Option<bool>,
    /// Whether to disable UDP connections. Unset means false. Key: `Disable-UDP`.
    pub disable_udp: Option<bool>,
    /// Encoder speed for the VP9 codec. Unset means the codec default. Values
    /// outside the range of the encoder are clamped by the encoder. Key:
    /// `Vp9-Encoder-Speed`.
    pub vp9_encoder_speed: Option<i32>,
    /// Whether the active map is enabled for the AV1 codec. Unset means false.
    /// Key: `Av1-Active-Map`.
    pub av1_active_map: Option<bool>,
    /// Encoder speed for the AV1 codec. Unset means the codec default. Key:
    /// `Av1-Encoder-Speed`.
    pub av1_encoder_speed: Option<i32>,
    /// Whether to enable the local privacy overlay during a remote session.
    /// Unset means false. Key: `Enable-Privacy-Overlay-Alpha`.
    pub enable_privacy_overlay: Option<bool>,
    /// Whether to terminate existing local graphical sessions on Linux when
    /// Curtain Mode is required. Unset means false. Key:
    /// `Terminate-Local-Session`.
    pub terminate_local_session: Option<bool>,
}

impl SessionOptions {
    /// Parses key-value pairs from `dict`. Unsupported keys, non-string values
    /// and values that cannot be converted to the expected type are ignored.
    /// `SessionOptions::Parse`.
    pub fn parse(dict: &Dict) -> SessionOptions {
        let mut options = SessionOptions::default();
        for (key, value) in dict {
            // C++ logs a warning for each ignored key or value. Logging is not
            // ported.
            let Value::String(string_val) = value else {
                continue;
            };
            if let Some(field) = options.bool_field_mut(key) {
                if let Some(bool_val) = parse_bool(string_val) {
                    *field = Some(bool_val);
                }
                continue;
            }
            if let Some(field) = options.int_field_mut(key) {
                if let Some(int_val) = parse_int(string_val) {
                    *field = Some(int_val);
                }
            }
        }
        options
    }

    /// The boolean field of `key`, or `None` if `key` is not a boolean option.
    fn bool_field_mut(&mut self, key: &str) -> Option<&mut Option<bool>> {
        match key {
            SESSION_OPTION_AV1_ACTIVE_MAP => Some(&mut self.av1_active_map),
            SESSION_OPTION_CAPTURE_VIDEO_ON_DEDICATED_THREAD => {
                Some(&mut self.capture_video_on_dedicated_thread)
            }
            SESSION_OPTION_DETECT_UPDATED_REGION => Some(&mut self.detect_updated_region),
            SESSION_OPTION_DISABLE_UDP => Some(&mut self.disable_udp),
            SESSION_OPTION_ENABLE_PRIVACY_OVERLAY => Some(&mut self.enable_privacy_overlay),
            SESSION_OPTION_TERMINATE_LOCAL_SESSION => Some(&mut self.terminate_local_session),
            _ => None,
        }
    }

    /// The integer field of `key`, or `None` if `key` is not an integer option.
    fn int_field_mut(&mut self, key: &str) -> Option<&mut Option<i32>> {
        match key {
            SESSION_OPTION_AV1_ENCODER_SPEED => Some(&mut self.av1_encoder_speed),
            SESSION_OPTION_VP9_ENCODER_SPEED => Some(&mut self.vp9_encoder_speed),
            _ => None,
        }
    }

    /// The boolean field of `key` for reading, or `None` if `key` is not a
    /// boolean option.
    fn bool_field(&self, key: &str) -> Option<Option<bool>> {
        match key {
            SESSION_OPTION_AV1_ACTIVE_MAP => Some(self.av1_active_map),
            SESSION_OPTION_CAPTURE_VIDEO_ON_DEDICATED_THREAD => {
                Some(self.capture_video_on_dedicated_thread)
            }
            SESSION_OPTION_DETECT_UPDATED_REGION => Some(self.detect_updated_region),
            SESSION_OPTION_DISABLE_UDP => Some(self.disable_udp),
            SESSION_OPTION_ENABLE_PRIVACY_OVERLAY => Some(self.enable_privacy_overlay),
            SESSION_OPTION_TERMINATE_LOCAL_SESSION => Some(self.terminate_local_session),
            _ => None,
        }
    }

    /// The integer field of `key` for reading, or `None` if `key` is not an
    /// integer option.
    fn int_field(&self, key: &str) -> Option<Option<i32>> {
        match key {
            SESSION_OPTION_AV1_ENCODER_SPEED => Some(self.av1_encoder_speed),
            SESSION_OPTION_VP9_ENCODER_SPEED => Some(self.vp9_encoder_speed),
            _ => None,
        }
    }
}

/// `operator<<`. Prints each option as `key: value`, with `<unspecified>` for
/// an unset option.
impl fmt::Display for SessionOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{ ")?;
        let mut first = true;
        for key in BOOL_KEYS {
            if !first {
                write!(f, ", ")?;
            }
            first = false;
            write!(f, "{key}: ")?;
            match self.bool_field(key).flatten() {
                None => write!(f, "<unspecified>")?,
                Some(value) => write!(f, "{}", u8::from(value))?,
            }
        }
        for key in INT_KEYS {
            if !first {
                write!(f, ", ")?;
            }
            first = false;
            write!(f, "{key}: ")?;
            match self.int_field(key).flatten() {
                None => write!(f, "<unspecified>")?,
                Some(value) => write!(f, "{value}")?,
            }
        }
        write!(f, " }}")
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn dict(entries: &[(&str, &str)]) -> Dict {
        let mut dict = BTreeMap::new();
        for (key, value) in entries {
            dict.insert(key.to_string(), Value::from(*value));
        }
        dict
    }

    #[test]
    fn parse_all_supported_fields() {
        let dict = dict(&[
            (SESSION_OPTION_DETECT_UPDATED_REGION, "true"),
            (SESSION_OPTION_CAPTURE_VIDEO_ON_DEDICATED_THREAD, "0"),
            (SESSION_OPTION_DISABLE_UDP, ""),
            (SESSION_OPTION_AV1_ACTIVE_MAP, "FALSE"),
            (SESSION_OPTION_ENABLE_PRIVACY_OVERLAY, "true"),
            (SESSION_OPTION_VP9_ENCODER_SPEED, "4"),
            (SESSION_OPTION_AV1_ENCODER_SPEED, "-200"),
            (SESSION_OPTION_TERMINATE_LOCAL_SESSION, "true"),
        ]);
        let options = SessionOptions::parse(&dict);
        assert_eq!(options.detect_updated_region, Some(true));
        assert_eq!(options.capture_video_on_dedicated_thread, Some(false));
        assert_eq!(options.disable_udp, Some(true));
        assert_eq!(options.av1_active_map, Some(false));
        assert_eq!(options.enable_privacy_overlay, Some(true));
        assert_eq!(options.vp9_encoder_speed, Some(4));
        assert_eq!(options.av1_encoder_speed, Some(-200));
        assert_eq!(options.terminate_local_session, Some(true));
    }

    #[test]
    fn parse_ignores_unsupported_field() {
        let dict = dict(&[
            (SESSION_OPTION_DETECT_UPDATED_REGION, "true"),
            ("Unsupported-Key", "foo"),
        ]);
        let options = SessionOptions::parse(&dict);
        assert_eq!(options.detect_updated_region, Some(true));
    }

    #[test]
    fn parse_ignores_invalid_bool() {
        let dict = dict(&[(SESSION_OPTION_DETECT_UPDATED_REGION, "not_a_bool")]);
        assert_eq!(SessionOptions::parse(&dict), SessionOptions::default());
    }

    #[test]
    fn parse_ignores_invalid_int() {
        let dict = dict(&[(SESSION_OPTION_VP9_ENCODER_SPEED, "not_an_int")]);
        assert_eq!(SessionOptions::parse(&dict), SessionOptions::default());
    }

    // The C++ test sets keys for the other systems, which the Linux port does
    // not know. Those keys are unsupported here, and are ignored.
    #[test]
    fn ignore_non_applicable_os_keys() {
        let dict = dict(&[
            (SESSION_OPTION_DETECT_UPDATED_REGION, "true"),
            ("Enable-Sck-Capturer", "true"),
            ("Allow-Dxgi-Capturer", "true"),
        ]);
        let options = SessionOptions::parse(&dict);
        assert_eq!(options.detect_updated_region, Some(true));
    }

    #[test]
    fn equality() {
        let options1 = SessionOptions {
            detect_updated_region: Some(true),
            vp9_encoder_speed: Some(3),
            ..SessionOptions::default()
        };
        let mut options2 = options1.clone();
        assert_eq!(options1, options2);
        options2.vp9_encoder_speed = Some(4);
        assert_ne!(options1, options2);
    }

    #[test]
    fn stream_output() {
        let options = SessionOptions {
            detect_updated_region: Some(true),
            ..SessionOptions::default()
        };
        let text = options.to_string();
        assert!(text.contains("Detect-Updated-Region: 1"));
        assert!(text.contains("Vp9-Encoder-Speed: <unspecified>"));
    }
}
