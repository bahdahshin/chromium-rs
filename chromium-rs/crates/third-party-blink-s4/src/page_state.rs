// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `third_party/blink/public/common/page_state/page_state.h` and
//! `third_party/blink/common/page_state/page_state.cc`.
//!
//! A [`PageState`] is the encoded form of a history entry's state, which the
//! browser stores and hands back to the renderer. The encoding is in
//! [`crate::page_state_serialization`]. The methods here decode it, change one
//! part of the exploded state, and encode it again.
//!
//! `WriteIntoTrace` writes the state into a dictionary of a trace. Perfetto is
//! not in this crate, so the dictionary is the trait [`TracedDictionary`].

use std::path::{Path, PathBuf};

use chromium_mojom::services::network::public::mojom::referrer_policy::ReferrerPolicy;
use url_parse_s1::GURL;

use crate::page_state_mojom::{
    ElementData, FileData, PointData, PointFData, RequestBodyData, TimeData,
};
use crate::page_state_serialization::{
    decode_page_state, encode_page_state, utf8_to_utf16, ExplodedFrameState, ExplodedPageState,
};

/// The dictionary of a `perfetto::TracedValue`, as far as
/// `PageState::WriteIntoTrace` uses it. The value of a key is a string of bytes.
pub trait TracedDictionary {
    /// `Add(name, value)` with a string value.
    fn add_string(&mut self, name: &str, value: &[u8]);
}

/// The encoded state of one history entry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageState {
    data: Vec<u8>,
}

impl PageState {
    /// `PageState::CreateFromEncodedData`.
    pub fn create_from_encoded_data(data: Vec<u8>) -> Self {
        Self { data }
    }

    /// `PageState::CreateFromURL`: a state with only the URL of the top frame.
    pub fn create_from_url(url: &GURL) -> Self {
        let mut state = ExplodedPageState::default();
        state.top.url_string = Some(utf8_to_utf16(url.possibly_invalid_spec()));
        Self::from_exploded(&state)
    }

    /// `PageState::CreateForTesting`.
    ///
    /// The body is either the bytes `optional_body_data`, or the file
    /// `optional_body_file_path`. When both are given, the file replaces the
    /// bytes, as in the C++ code.
    pub fn create_for_testing(
        url: &GURL,
        body_contains_password_data: bool,
        optional_body_data: Option<&[u8]>,
        optional_body_file_path: Option<&Path>,
    ) -> Self {
        let mut state = ExplodedPageState::default();
        state.top.url_string = Some(utf8_to_utf16(url.possibly_invalid_spec()));
        if optional_body_data.is_some() || optional_body_file_path.is_some() {
            let mut body = RequestBodyData::default();
            if let Some(bytes) = optional_body_data {
                // `AppendCopyOfBytes` adds nothing for an empty span.
                if !bytes.is_empty() {
                    body.elements.push(ElementData::Bytes(bytes.to_vec()));
                }
            }
            if let Some(path) = optional_body_file_path {
                body.elements = vec![ElementData::File(FileData {
                    path: path_to_utf16(path),
                    offset: 0,
                    length: u64::MAX,
                    modification_time: TimeData::default(),
                })];
                state.referenced_files.push(Some(path_to_utf16(path)));
            }
            state.top.http_body.request_body = Some(body);
            state.top.http_body.contains_passwords = body_contains_password_data;
        }
        Self::from_exploded(&state)
    }

    /// `PageState::CreateForTestingWithSequenceNumbers`. The URL is the full
    /// spec, not the possibly invalid one.
    pub fn create_for_testing_with_sequence_numbers(
        url: &GURL,
        item_sequence_number: i64,
        document_sequence_number: i64,
    ) -> Self {
        let mut state = ExplodedPageState::default();
        state.top.url_string = Some(utf8_to_utf16(url.spec()));
        state.top.item_sequence_number = item_sequence_number;
        state.top.document_sequence_number = document_sequence_number;
        Self::from_exploded(&state)
    }

    /// `PageState::IsValid`: a state with no data is not valid.
    pub fn is_valid(&self) -> bool {
        !self.data.is_empty()
    }

    /// `PageState::Equals`: the encoded data are the same.
    pub fn equals(&self, other: &PageState) -> bool {
        self.data == other.data
    }

    /// `PageState::ToEncodedData`.
    pub fn to_encoded_data(&self) -> &[u8] {
        &self.data
    }

    /// `PageState::WriteIntoTrace`: the encoded data, as the string value of
    /// the key `"data"` of the traced dictionary.
    pub fn write_into_trace(&self, dict: &mut impl TracedDictionary) {
        dict.add_string("data", &self.data);
    }

    /// `PageState::GetReferencedFiles`: the files of the state, in the order
    /// they are stored. A state that does not decode has no files.
    ///
    /// A path that is not valid UTF-16 is converted with replacement characters,
    /// where `FilePath::FromUTF16Unsafe` keeps the units as they are.
    pub fn get_referenced_files(&self) -> Vec<PathBuf> {
        let Some(state) = self.decode() else {
            return Vec::new();
        };
        state
            .referenced_files
            .iter()
            .map(|file| match file {
                Some(text) => PathBuf::from(String::from_utf16_lossy(text)),
                None => PathBuf::new(),
            })
            .collect()
    }

    /// `PageState::RemovePasswordData`: clears the body of the top frame if it
    /// contains passwords. A state that does not decode becomes an empty state.
    pub fn remove_password_data(&self) -> PageState {
        self.edit(|state| {
            if state.top.http_body.contains_passwords {
                state.top.http_body = Default::default();
            }
        })
    }

    /// `PageState::RemoveScrollOffset`: clears the scroll offsets of the top
    /// frame. A state that does not decode becomes an empty state.
    pub fn remove_scroll_offset(&self) -> PageState {
        self.edit(|state| {
            // The offsets are stored in the view state, which is absent when the
            // frame has none; the defaults of an absent view are not encoded.
            if let Some(view) = &mut state.top.view_state {
                view.scroll_offset = PointData::default();
                view.visual_viewport_scroll_offset = PointFData::default();
            }
        })
    }

    /// `PageState::RemoveReferrer`: clears the referrer of every frame. An empty
    /// state is returned as it is; a state that does not decode becomes empty.
    pub fn remove_referrer(&self) -> PageState {
        if self.data.is_empty() {
            return self.clone();
        }
        self.edit(|state| clear_referrer(&mut state.top))
    }

    /// Decodes the state, applies `change` and encodes it again.
    fn edit(&self, change: impl FnOnce(&mut ExplodedPageState)) -> PageState {
        let Some(mut state) = self.decode() else {
            return PageState::default();
        };
        change(&mut state);
        Self::from_exploded(&state)
    }

    fn decode(&self) -> Option<ExplodedPageState> {
        decode_page_state(&self.data)
    }

    /// `ToPageState`. An exploded state that cannot be encoded becomes an empty
    /// state, which is what the callers use for a state that failed to decode.
    fn from_exploded(state: &ExplodedPageState) -> PageState {
        match encode_page_state(state) {
            Some(data) => PageState::create_from_encoded_data(data),
            None => PageState::default(),
        }
    }
}

/// `RecursivelyRemoveReferrer`: the referrer and its policy, in this frame and
/// in its children.
fn clear_referrer(state: &mut ExplodedFrameState) {
    state.referrer = None;
    state.referrer_policy = ReferrerPolicy::kDefault;
    for child in &mut state.children {
        clear_referrer(child);
    }
}

/// `base::FilePath::AsUTF16Unsafe`, with replacement characters for any part of
/// the path that is not valid Unicode.
fn path_to_utf16(path: &Path) -> Vec<u16> {
    path.to_string_lossy().encode_utf16().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page_state_mojom::{FrameStateData, HttpBodyData, ViewStateData};
    use url_parse_s1::gurl;

    fn decode(state: &PageState) -> ExplodedPageState {
        decode_page_state(state.to_encoded_data()).expect("decodes")
    }

    #[test]
    fn default_is_not_valid() {
        let state = PageState::default();
        assert!(!state.is_valid());
        assert!(state.get_referenced_files().is_empty());
    }

    #[test]
    fn create_from_url_keeps_the_url() {
        let state = PageState::create_from_url(&gurl("http://www.example.com/path"));
        assert!(state.is_valid());
        assert_eq!(
            decode(&state).top.url_string,
            Some("http://www.example.com/path".encode_utf16().collect())
        );
    }

    #[test]
    fn create_for_testing_with_sequence_numbers() {
        let state =
            PageState::create_for_testing_with_sequence_numbers(&gurl("http://seq.example/"), 3, 5);
        let top = decode(&state).top;
        assert_eq!(top.item_sequence_number, 3);
        assert_eq!(top.document_sequence_number, 5);
    }

    #[test]
    fn body_bytes_and_password_removal() {
        let url = gurl("http://post.example/");
        let state = PageState::create_for_testing(&url, true, Some(b"body"), None);
        let top = decode(&state).top;
        assert!(top.http_body.contains_passwords);
        assert!(top.http_body.request_body.is_some());

        let removed = state.remove_password_data();
        assert_eq!(decode(&removed).top.http_body, HttpBodyData::default());
    }

    #[test]
    fn body_file_is_a_referenced_file() {
        let state = PageState::create_for_testing(
            &gurl("http://file.example/"),
            false,
            Some(b"ignored because the file replaces it"),
            Some(Path::new("/tmp/upload.bin")),
        );
        assert_eq!(
            state.get_referenced_files(),
            vec![PathBuf::from("/tmp/upload.bin")]
        );
        let body = decode(&state).top.http_body.request_body.expect("has body");
        assert_eq!(body.elements.len(), 1);
    }

    #[test]
    fn remove_scroll_offset_clears_the_top_frame() {
        let exploded = ExplodedPageState {
            referenced_files: Vec::new(),
            top: FrameStateData {
                url_string: Some("http://scroll.example/".encode_utf16().collect()),
                view_state: Some(ViewStateData {
                    scroll_offset: crate::page_state_mojom::PointData { x: 4, y: 5 },
                    visual_viewport_scroll_offset: crate::page_state_mojom::PointFData {
                        x: 1.0,
                        y: 2.0,
                    },
                    page_scale_factor: 2.0,
                    ..Default::default()
                }),
                ..Default::default()
            },
        };
        let state = PageState::from_exploded(&exploded);
        let view = decode(&state.remove_scroll_offset())
            .top
            .view_state
            .expect("view state is kept");
        assert_eq!(
            view.scroll_offset,
            crate::page_state_mojom::PointData::default()
        );
        assert_eq!(
            view.visual_viewport_scroll_offset,
            crate::page_state_mojom::PointFData::default()
        );
        assert_eq!(view.page_scale_factor, 2.0);
    }

    #[test]
    fn remove_referrer_clears_every_frame() {
        let child = FrameStateData {
            referrer: Some("http://a.example/".encode_utf16().collect()),
            referrer_policy: ReferrerPolicy::kAlways,
            ..Default::default()
        };
        let exploded = ExplodedPageState {
            referenced_files: Vec::new(),
            top: FrameStateData {
                referrer: Some("http://top.example/".encode_utf16().collect()),
                referrer_policy: ReferrerPolicy::kAlways,
                children: vec![child],
                ..Default::default()
            },
        };
        let removed = decode(&PageState::from_exploded(&exploded).remove_referrer()).top;
        assert_eq!(removed.referrer, None);
        assert_eq!(removed.referrer_policy, ReferrerPolicy::kDefault);
        assert_eq!(removed.children[0].referrer, None);
        assert_eq!(
            removed.children[0].referrer_policy,
            ReferrerPolicy::kDefault
        );
    }

    #[test]
    fn invalid_data_gives_empty_results() {
        let garbage = PageState::create_from_encoded_data(vec![1, 2, 3]);
        assert!(garbage.is_valid());
        assert!(garbage.get_referenced_files().is_empty());
        assert_eq!(garbage.remove_password_data(), PageState::default());
        assert_eq!(garbage.remove_scroll_offset(), PageState::default());
        assert_eq!(garbage.remove_referrer(), PageState::default());
    }

    #[test]
    fn remove_referrer_on_empty_state_is_empty() {
        assert_eq!(PageState::default().remove_referrer(), PageState::default());
    }

    #[test]
    fn equals_compares_the_encoding() {
        let a = PageState::create_from_url(&gurl("http://same.example/"));
        let b = PageState::create_from_url(&gurl("http://same.example/"));
        let c = PageState::create_from_url(&gurl("http://other.example/"));
        assert!(a.equals(&b));
        assert!(!a.equals(&c));
    }

    /// A dictionary that records the strings that it is given.
    #[derive(Default)]
    struct Recorded(Vec<(String, Vec<u8>)>);

    impl TracedDictionary for Recorded {
        fn add_string(&mut self, name: &str, value: &[u8]) {
            self.0.push((name.to_string(), value.to_vec()));
        }
    }

    #[test]
    fn write_into_trace_adds_the_encoded_data() {
        let state = PageState::create_from_url(&gurl("http://trace.example/"));
        let mut dict = Recorded::default();
        state.write_into_trace(&mut dict);
        assert_eq!(
            dict.0,
            vec![("data".to_string(), state.to_encoded_data().to_vec())]
        );
    }
}
