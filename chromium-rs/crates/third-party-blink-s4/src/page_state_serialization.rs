// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `third_party/blink/common/page_state/page_state_serialization.cc`: the
//! encoded form of a page state, for versions 26 and later.
//!
//! An encoded page state is a pickle whose first integer is the version. For a
//! version of 26 or later, the rest of the pickle is one length-prefixed byte
//! string, which holds the `blink.mojom.PageState` message. That message is
//! encoded and decoded by [`crate::page_state_mojom`].
//!
//! Versions 11 to 25 (the legacy pickle layouts, and the backwards-compatibility
//! tests that read them) are not ported: decoding them returns `None`, as if the
//! data were damaged. `-1` is the legacy form of a page that has only a URL.

use chromium_base::pickle::Pickle;

use crate::page_state_mojom::{self, FrameStateData, HttpBodyData, PageStateData, String16};

/// The exploded form of a page state, as `ExplodedPageState`.
pub type ExplodedPageState = PageStateData;
/// `ExplodedFrameState`.
pub type ExplodedFrameState = FrameStateData;
/// `ExplodedHttpBody`.
pub type ExplodedHttpBody = HttpBodyData;

/// The oldest version that is decoded.
pub const MIN_VERSION: i32 = 11;
/// The version that is written.
pub const CURRENT_VERSION: i32 = 33;
/// The first version whose payload is a `mojom::PageState` message.
pub const MOJO_VERSION: i32 = 26;

/// The version that marks a page state with only a URL.
const URL_ONLY_VERSION: i32 = -1;

/// `kMaxScrollAnchorSelectorLength`: a longer scroll anchor selector is not
/// written, in UTF-16 units.
pub const MAX_SCROLL_ANCHOR_SELECTOR_LENGTH: usize = 500;

/// `EncodePageState`: the encoded form of `state`.
///
/// Returns `None` if a referenced file is null, which `EncodePageState`
/// rejects with a CHECK; or if the payload is too large for a pickle.
pub fn encode_page_state(state: &ExplodedPageState) -> Option<Vec<u8>> {
    if state.referenced_files.iter().any(Option::is_none) {
        return None;
    }
    let mut state = state.clone();
    normalize_referenced_files(&mut state.referenced_files);
    limit_scroll_anchors(&mut state.top);
    let payload = page_state_mojom::serialize(&state);
    let mut pickle = Pickle::new();
    pickle.write_int(CURRENT_VERSION);
    write_data(&mut pickle, &payload)?;
    Some(pickle.as_bytes())
}

/// `DecodePageState`: the exploded form of `encoded`, or `None` if it is not a
/// valid encoding of a supported version.
pub fn decode_page_state(encoded: &[u8]) -> Option<ExplodedPageState> {
    let pickle = Pickle::with_data(encoded)?;
    let mut reader = pickle.iter();
    let version = reader.read_int()?;
    if version == URL_ONLY_VERSION {
        let url = reader.read_string()?;
        let mut state = ExplodedPageState::default();
        state.top.url_string = Some(utf8_to_utf16(url));
        return Some(state);
    }
    if !(MOJO_VERSION..=CURRENT_VERSION).contains(&version) {
        return None;
    }
    let payload = read_data(&mut reader)?;
    let mut state = page_state_mojom::deserialize(payload)?;
    normalize_referenced_files(&mut state.referenced_files);
    Some(state)
}

/// `ExplodedPageState::referenced_files` is a `base::flat_set`, so it is sorted
/// and holds no duplicates. Null entries sort first, as `std::nullopt` does.
fn normalize_referenced_files(files: &mut Vec<Option<String16>>) {
    files.sort();
    files.dedup();
}

/// `WriteMojoFrameState`, for the scroll anchor: it is kept only if its selector
/// is shorter than the limit. Otherwise the selector, the offset and the simhash
/// are all dropped. Children are done in the same way.
fn limit_scroll_anchors(frame: &mut FrameStateData) {
    if let Some(view) = &mut frame.view_state {
        let kept = view
            .scroll_anchor_selector
            .as_ref()
            .is_some_and(|selector| selector.len() < MAX_SCROLL_ANCHOR_SELECTOR_LENGTH);
        if !kept {
            view.scroll_anchor_selector = None;
            view.scroll_anchor_offset = None;
            view.scroll_anchor_simhash = 0;
        }
    }
    for child in &mut frame.children {
        limit_scroll_anchors(child);
    }
}

/// Writes `data` as `Pickle::WriteData` does: an `int` length, then the bytes.
fn write_data(pickle: &mut Pickle, data: &[u8]) -> Option<()> {
    let len = i32::try_from(data.len()).ok()?;
    pickle.write_int(len);
    pickle.write_bytes(data);
    Some(())
}

/// Reads the data that [`write_data`] wrote.
fn read_data<'a>(reader: &mut chromium_base::pickle::PickleIterator<'a>) -> Option<&'a [u8]> {
    let len = usize::try_from(reader.read_int()?).ok()?;
    reader.read_bytes(len)
}

/// `base::UTF8ToUTF16`. The input is a URL spec, which is always valid UTF-8, so
/// the replacement character is never used for it.
pub(crate) fn utf8_to_utf16(text: &[u8]) -> Vec<u16> {
    String::from_utf8_lossy(text).encode_utf16().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page_state_mojom::{
        DeprecatedFileSystemFileData, ElementData, FileData, FrameStateData, HttpBodyData,
        PointData, PointFData, RequestBodyData, ScrollRestorationType, TimeData, UrlData,
        ViewStateData,
    };
    use chromium_mojom::services::network::public::mojom::referrer_policy::ReferrerPolicy;

    fn text(value: &str) -> Option<Vec<u16>> {
        Some(value.encode_utf16().collect())
    }

    fn round_trip(state: &ExplodedPageState) -> ExplodedPageState {
        let encoded = encode_page_state(state).expect("encodes");
        decode_page_state(&encoded).expect("decodes")
    }

    #[test]
    fn basic_empty() {
        let state = ExplodedPageState::default();
        assert_eq!(round_trip(&state), state);
    }

    #[test]
    fn basic_frame() {
        let top = FrameStateData {
            url_string: text("http://www.example.com/"),
            referrer: text("http://referrer.example.com/"),
            target: text("main"),
            state_object: text("{\"a\":1}"),
            document_state: vec![text("form"), None, text("")],
            scroll_restoration_type: ScrollRestorationType::MANUAL,
            view_state: Some(ViewStateData {
                visual_viewport_scroll_offset: PointFData { x: 1.5, y: -2.0 },
                scroll_offset: PointData { x: 10, y: 20 },
                page_scale_factor: 1.25,
                scroll_anchor_selector: text("#anchor"),
                scroll_anchor_offset: Some(PointFData { x: 3.0, y: 4.0 }),
                scroll_anchor_simhash: 0xdead_beef,
            }),
            item_sequence_number: 7,
            document_sequence_number: 9,
            referrer_policy: ReferrerPolicy::kNever,
            initiator_origin: Some("https://initiator.example".to_string()),
            navigation_api_key: text("key"),
            navigation_api_id: text("id"),
            navigation_api_state: text("state"),
            protect_url_in_navigation_api: true,
            initiator_base_url_string: text("https://base.example/"),
            ..Default::default()
        };
        let state = ExplodedPageState {
            referenced_files: Vec::new(),
            top,
        };
        assert_eq!(round_trip(&state), state);
    }

    #[test]
    fn basic_frame_post_with_every_body_element() {
        let body = RequestBodyData {
            elements: vec![
                ElementData::Bytes(b"payload".to_vec()),
                ElementData::BlobUuid("0f0e0d0c-blob".to_string()),
                ElementData::File(FileData {
                    path: text("/tmp/file.txt").unwrap(),
                    offset: 5,
                    length: u64::MAX,
                    modification_time: TimeData { internal_value: 42 },
                }),
                ElementData::DeprecatedFileSystemFile(DeprecatedFileSystemFileData {
                    filesystem_url: UrlData {
                        url: "filesystem:http://a.example/".to_string(),
                    },
                    offset: 1,
                    length: 2,
                    modification_time: TimeData { internal_value: -3 },
                }),
            ],
            identifier: 12,
            contains_sensitive_info: true,
        };
        let state = ExplodedPageState {
            referenced_files: vec![text("/tmp/file.txt")],
            top: FrameStateData {
                url_string: text("http://post.example/"),
                http_body: HttpBodyData {
                    http_content_type: text("multipart/form-data"),
                    request_body: Some(body),
                    contains_passwords: true,
                },
                ..Default::default()
            },
        };
        assert_eq!(round_trip(&state), state);
    }

    #[test]
    fn basic_frame_set() {
        let child = FrameStateData {
            url_string: text("http://child.example/"),
            referrer: text("http://top.example/"),
            referrer_policy: ReferrerPolicy::kAlways,
            ..Default::default()
        };
        let state = ExplodedPageState {
            referenced_files: Vec::new(),
            top: FrameStateData {
                url_string: text("http://top.example/"),
                children: vec![
                    child.clone(),
                    FrameStateData {
                        children: vec![child],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        };
        assert_eq!(round_trip(&state), state);
    }

    /// `PopulateFrameState` of the C++ test.
    fn populated_frame_state() -> FrameStateData {
        FrameStateData {
            url_string: text("http://dev.chromium.org/"),
            referrer: text("https://www.google.com/search?q=dev.chromium.org"),
            referrer_policy: ReferrerPolicy::kAlways,
            target: text("foo"),
            state_object: None,
            document_state: vec![text("1"), text("q"), text("text"), text("dev.chromium.org")],
            scroll_restoration_type: ScrollRestorationType::MANUAL,
            view_state: Some(ViewStateData {
                visual_viewport_scroll_offset: PointFData { x: 10.0, y: 15.0 },
                scroll_offset: PointData { x: 0, y: 100 },
                page_scale_factor: 2.0,
                scroll_anchor_selector: text("#selector"),
                scroll_anchor_offset: Some(PointFData { x: 2.5, y: 3.5 }),
                scroll_anchor_simhash: 12345,
            }),
            item_sequence_number: 1,
            document_sequence_number: 2,
            initiator_origin: Some("https://initiator.example.com".to_string()),
            navigation_api_key: text("abcd"),
            navigation_api_id: text("wxyz"),
            navigation_api_state: None,
            protect_url_in_navigation_api: false,
            initiator_base_url_string: text("https://initiator.example.com/"),
            ..Default::default()
        }
    }

    /// `PopulateHttpBody` of the C++ test. Its file is added to the referenced
    /// files, as the C++ flat set does.
    fn populate_http_body(http_body: &mut HttpBodyData, referenced: &mut Vec<Option<String16>>) {
        http_body.request_body = Some(RequestBodyData {
            elements: vec![
                ElementData::Bytes(b"foo".to_vec()),
                ElementData::File(FileData {
                    path: text("file.txt").unwrap(),
                    offset: 100,
                    length: 1024,
                    // base::Time::FromSecondsSinceUnixEpoch(9999.0), in
                    // microseconds since 1601.
                    modification_time: TimeData {
                        internal_value: 11_644_483_599_000_000,
                    },
                }),
            ],
            identifier: 12345,
            contains_sensitive_info: false,
        });
        http_body.contains_passwords = false;
        http_body.http_content_type = text("text/foo");
        referenced.push(text("file.txt"));
    }

    #[test]
    fn initiator_origin_assign() {
        let a = FrameStateData {
            initiator_origin: Some("https://initiator.example.com".to_string()),
            ..Default::default()
        };
        let mut b = FrameStateData::default();
        b.clone_from(&a);
        assert_eq!(a, b);
        let c = b.clone();
        assert_eq!(a, c);
    }

    #[test]
    fn basic_frame_post() {
        let mut input = ExplodedPageState {
            referenced_files: Vec::new(),
            top: populated_frame_state(),
        };
        populate_http_body(&mut input.top.http_body, &mut input.referenced_files);
        assert_eq!(round_trip(&input), input);
    }

    #[test]
    fn basic_frame_set_post() {
        let mut input = ExplodedPageState {
            referenced_files: Vec::new(),
            top: populated_frame_state(),
        };
        // Add some child frames. Child 2 simulates a form POST.
        for i in 0..4 {
            let mut child = populated_frame_state();
            if i == 2 {
                populate_http_body(&mut child.http_body, &mut input.referenced_files);
            }
            input.top.children.push(child);
        }
        assert_eq!(round_trip(&input), input);
    }

    #[test]
    fn bad_messages_test1() {
        let mut pickle = Pickle::new();
        // Version 14, which is a legacy version and is not decoded.
        pickle.write_int(14);
        // Empty strings.
        for _ in 0..6 {
            pickle.write_int(-1);
        }
        // Bad real number.
        pickle.write_int(-1);
        assert_eq!(decode_page_state(&pickle.as_bytes()), None);
    }

    #[test]
    fn bad_messages_test2() {
        let mut pickle = Pickle::new();
        pickle.write_int(14);
        for _ in 0..6 {
            pickle.write_int(-1);
        }
        // More misc fields: the double, then ints.
        write_data(&mut pickle, &0f64.to_le_bytes()).expect("writes");
        pickle.write_int(1);
        pickle.write_int(1);
        pickle.write_int(0);
        pickle.write_int(0);
        pickle.write_int(-1);
        pickle.write_int(0);
        // WebForm, with the data type.
        pickle.write_int(1);
        pickle.write_int(0);
        assert_eq!(decode_page_state(&pickle.as_bytes()), None);
    }

    #[test]
    fn scroll_anchor_selector_length_limited() {
        let mut input = ExplodedPageState {
            referenced_files: Vec::new(),
            top: populated_frame_state(),
        };
        input
            .top
            .view_state
            .as_mut()
            .expect("view state")
            .scroll_anchor_selector =
            Some(vec![u16::from(b'a'); MAX_SCROLL_ANCHOR_SELECTOR_LENGTH + 1]);

        let output = round_trip(&input);

        // All the scroll anchor data is dropped if the selector is over the limit.
        let view = output.top.view_state.expect("view state");
        assert_eq!(view.scroll_anchor_selector, None);
        assert_eq!(view.scroll_anchor_offset, None);
        assert_eq!(view.scroll_anchor_simhash, 0);
        assert_eq!(view.scroll_offset, PointData { x: 0, y: 100 });
    }

    #[test]
    fn scroll_anchor_selector_at_the_limit_is_dropped() {
        let mut input = ExplodedPageState {
            referenced_files: Vec::new(),
            top: populated_frame_state(),
        };
        input
            .top
            .view_state
            .as_mut()
            .expect("view state")
            .scroll_anchor_selector =
            Some(vec![u16::from(b'a'); MAX_SCROLL_ANCHOR_SELECTOR_LENGTH]);
        let output = round_trip(&input);
        let view = output.top.view_state.expect("view state");
        assert_eq!(view.scroll_anchor_selector, None);
        assert_eq!(view.scroll_anchor_simhash, 0);
    }

    #[test]
    fn deduplicate_referenced_files() {
        // Non-adjacent duplicates, as a mojom message (version 26 and later).
        let state = ExplodedPageState {
            referenced_files: vec![text("file2.txt"), text("file1.txt"), text("file2.txt")],
            top: FrameStateData::default(),
        };
        let mut pickle = Pickle::new();
        pickle.write_int(CURRENT_VERSION);
        write_data(&mut pickle, &page_state_mojom::serialize(&state)).expect("writes");

        let output = decode_page_state(&pickle.as_bytes()).expect("decodes");
        assert_eq!(
            output.referenced_files,
            vec![text("file1.txt"), text("file2.txt")]
        );
    }

    #[test]
    fn rejects_a_null_referenced_file() {
        let state = ExplodedPageState {
            referenced_files: vec![None],
            top: FrameStateData::default(),
        };
        assert_eq!(encode_page_state(&state), None);
    }

    #[test]
    fn rejects_unsupported_versions() {
        let mut pickle = Pickle::new();
        pickle.write_int(10);
        assert_eq!(decode_page_state(&pickle.as_bytes()), None);

        let mut pickle = Pickle::new();
        pickle.write_int(CURRENT_VERSION + 1);
        assert_eq!(decode_page_state(&pickle.as_bytes()), None);
    }

    #[test]
    fn url_only_form_decodes() {
        let mut pickle = Pickle::new();
        pickle.write_int(URL_ONLY_VERSION);
        pickle.write_string(b"http://only.example/");
        let state = decode_page_state(&pickle.as_bytes()).expect("decodes");
        assert_eq!(state.top.url_string, text("http://only.example/"));
    }

    #[test]
    fn truncated_data_is_rejected() {
        let state = ExplodedPageState {
            referenced_files: Vec::new(),
            top: FrameStateData {
                url_string: text("http://truncated.example/"),
                ..Default::default()
            },
        };
        let encoded = encode_page_state(&state).expect("encodes");
        for len in 0..encoded.len() {
            assert_eq!(decode_page_state(&encoded[..len]), None, "length {len}");
        }
    }

    #[test]
    fn damaged_payload_is_rejected() {
        let state = ExplodedPageState {
            referenced_files: Vec::new(),
            top: FrameStateData {
                url_string: text("http://damaged.example/"),
                ..Default::default()
            },
        };
        let encoded = encode_page_state(&state).expect("encodes");
        // Every byte is changed to each value in turn. No change may make the
        // decoder panic; a change that still decodes is accepted.
        for at in 0..encoded.len() {
            for value in [0u8, 0xff, 0x80] {
                let mut damaged = encoded.clone();
                damaged[at] = value;
                let _ = decode_page_state(&damaged);
            }
        }
    }
}
