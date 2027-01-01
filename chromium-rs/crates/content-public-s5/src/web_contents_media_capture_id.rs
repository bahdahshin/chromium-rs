// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/web_contents_media_capture_id.h` and
//! `web_contents_media_capture_id.cc`.
//!
//! The ID of a tab that is captured, which is written as a string such as
//! `web-contents-media-stream://12:34?local_echo=false`.

use chromium_mojom::ipc::constants::kRoutingIdNone;
use std::fmt;

/// `kWebContentsCaptureScheme`: the scheme that starts the string of an ID.
pub const WEB_CONTENTS_CAPTURE_SCHEME: &str = "web-contents-media-stream://";

/// The option that turns off local echo, after `?`.
const DISABLE_LOCAL_ECHO_FLAG: &str = "local_echo=false";
/// The character that starts the options.
const OPTION_START: char = '?';
/// The character that separates the options.
const OPTION_SEPARATOR: char = '&';

/// `WebContentsMediaCaptureId`.
///
/// The fields are compared in their order, as the defaulted `operator<=>` of
/// the C++ does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct WebContentsMediaCaptureId {
    /// The render process of the main frame. `kRoutingIdNone` by default.
    pub render_process_id: i32,
    /// The routing ID of the main render frame. `kRoutingIdNone` by default.
    pub main_render_frame_id: i32,
    /// Whether the captured tab does not echo its own audio.
    pub disable_local_echo: bool,
}

impl Default for WebContentsMediaCaptureId {
    fn default() -> Self {
        Self {
            render_process_id: kRoutingIdNone,
            main_render_frame_id: kRoutingIdNone,
            disable_local_echo: false,
        }
    }
}

impl WebContentsMediaCaptureId {
    /// `WebContentsMediaCaptureId(int, int)`.
    pub fn new(render_process_id: i32, main_render_frame_id: i32) -> Self {
        Self {
            render_process_id,
            main_render_frame_id,
            disable_local_echo: false,
        }
    }

    /// `WebContentsMediaCaptureId(int, int, bool)`.
    pub fn with_disable_local_echo(
        render_process_id: i32,
        main_render_frame_id: i32,
        disable_local_echo: bool,
    ) -> Self {
        Self {
            render_process_id,
            main_render_frame_id,
            disable_local_echo,
        }
    }

    /// `is_null()`: true if the render process ID or the frame ID is negative.
    pub fn is_null(&self) -> bool {
        self.render_process_id < 0 || self.main_render_frame_id < 0
    }

    /// `Parse`: reads an ID from `s`. Returns `None` when `s` is not an ID.
    ///
    /// The C++ writes the result to an output pointer, which may be null. Here
    /// the result is the return value, and nothing is written when `None` is
    /// returned.
    pub fn parse(s: &str) -> Option<Self> {
        let (render_process_id, main_render_frame_id) = extract_tab_capture_target(s)?;
        let disable_local_echo = extract_options(s)?;
        Some(Self {
            render_process_id,
            main_render_frame_id,
            disable_local_echo,
        })
    }
}

impl fmt::Display for WebContentsMediaCaptureId {
    /// `ToString()`: the scheme, the two IDs with a `:` between them, and the
    /// option `?local_echo=false` when local echo is disabled.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}{}:{}",
            WEB_CONTENTS_CAPTURE_SCHEME, self.render_process_id, self.main_render_frame_id
        )?;
        if self.disable_local_echo {
            write!(f, "{}{}", OPTION_START, DISABLE_LOCAL_ECHO_FLAG)?;
        }
        Ok(())
    }
}

/// `ExtractTabCaptureTarget`: the two IDs after the scheme. Returns `None`
/// when the scheme is missing, when there is no `:`, or when an ID is not an
/// integer.
fn extract_tab_capture_target(device_id_param: &str) -> Option<(i32, i32)> {
    let device_id = device_id_param.strip_prefix(WEB_CONTENTS_CAPTURE_SCHEME)?;
    let sep_pos = device_id.find(':')?;
    let component1 = device_id.get(..sep_pos)?;
    let rest = device_id.get(sep_pos + 1..)?;
    let component2 = rest.get(..rest.find(OPTION_START).unwrap_or(rest.len()))?;
    let render_process_id = chromium_base::strings::string_to_int::<i32>(component1)?;
    let main_render_frame_id = chromium_base::strings::string_to_int::<i32>(component2)?;
    Some((render_process_id, main_render_frame_id))
}

/// `ExtractOptions`: whether local echo is disabled. Returns `None` when an
/// option is not known. Without options, local echo is not disabled.
fn extract_options(device_id: &str) -> Option<bool> {
    let mut disable_local_echo = false;
    // The options are the text after the `?`, separated by `&`. `option_pos`
    // is the position of the `?`, or of the `&` before the current option.
    let Some(mut option_pos) = device_id.find(OPTION_START) else {
        return Some(false);
    };
    while option_pos < device_id.len() {
        let option_pos_end = device_id
            .get(option_pos + 1..)
            .and_then(|tail| tail.find(OPTION_SEPARATOR))
            .map_or(device_id.len(), |found| option_pos + 1 + found);
        let component = device_id.get(option_pos + 1..option_pos_end)?;
        if component == DISABLE_LOCAL_ECHO_FLAG {
            disable_local_echo = true;
        } else {
            // Some unknown parameter is specified, and thus this ID is invalid.
            return None;
        }
        option_pos = option_pos_end;
    }
    Some(disable_local_echo)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_null_routing_ids() {
        let id = WebContentsMediaCaptureId::default();
        assert_eq!(id.render_process_id, kRoutingIdNone);
        assert_eq!(id.main_render_frame_id, kRoutingIdNone);
        assert!(!id.disable_local_echo);
        assert!(id.is_null());
    }

    #[test]
    fn is_null_for_negative_ids() {
        assert!(WebContentsMediaCaptureId::new(-1, 3).is_null());
        assert!(WebContentsMediaCaptureId::new(3, -1).is_null());
        assert!(!WebContentsMediaCaptureId::new(0, 0).is_null());
    }

    #[test]
    fn to_string_without_and_with_local_echo_flag() {
        let id = WebContentsMediaCaptureId::new(12, 34);
        assert_eq!(id.to_string(), "web-contents-media-stream://12:34");
        let id = WebContentsMediaCaptureId::with_disable_local_echo(12, 34, true);
        assert_eq!(
            id.to_string(),
            "web-contents-media-stream://12:34?local_echo=false"
        );
    }

    #[test]
    fn parse_round_trips() {
        let id = WebContentsMediaCaptureId::with_disable_local_echo(5, 6, true);
        assert_eq!(WebContentsMediaCaptureId::parse(&id.to_string()), Some(id));
        let id = WebContentsMediaCaptureId::new(7, 8);
        assert_eq!(WebContentsMediaCaptureId::parse(&id.to_string()), Some(id));
    }

    #[test]
    fn parse_accepts_plus_sign_and_stops_at_option() {
        let id =
            WebContentsMediaCaptureId::parse("web-contents-media-stream://+4:9?local_echo=false");
        assert_eq!(
            id,
            Some(WebContentsMediaCaptureId::with_disable_local_echo(
                4, 9, true
            ))
        );
    }

    #[test]
    fn parse_rejects_bad_input() {
        // No scheme.
        assert_eq!(WebContentsMediaCaptureId::parse("1:2"), None);
        // No separator between the IDs.
        assert_eq!(
            WebContentsMediaCaptureId::parse("web-contents-media-stream://12"),
            None
        );
        // An ID that is not an integer.
        assert_eq!(
            WebContentsMediaCaptureId::parse("web-contents-media-stream://a:2"),
            None
        );
        // An unknown option.
        assert_eq!(
            WebContentsMediaCaptureId::parse("web-contents-media-stream://1:2?foo"),
            None
        );
        // A `?` with nothing after it is an empty unknown option.
        assert_eq!(
            WebContentsMediaCaptureId::parse("web-contents-media-stream://1:2?"),
            None
        );
    }

    #[test]
    fn parse_reads_options_separated_by_ampersand() {
        // The known option may be repeated. Each option is compared in full.
        assert_eq!(
            WebContentsMediaCaptureId::parse(
                "web-contents-media-stream://1:2?local_echo=false&local_echo=false"
            ),
            Some(WebContentsMediaCaptureId::with_disable_local_echo(
                1, 2, true
            ))
        );
        assert_eq!(
            WebContentsMediaCaptureId::parse("web-contents-media-stream://1:2?local_echo=false&x"),
            None
        );
    }
}
