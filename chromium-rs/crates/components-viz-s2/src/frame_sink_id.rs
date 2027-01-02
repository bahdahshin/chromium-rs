// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/viz/common/surfaces/frame_sink_id.{h,cc}`.

use chromium_base::hash::hash_ints32;
use std::fmt;

/// `viz::FrameSinkId`: identifies a frame sink by its client and sink ids.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FrameSinkId {
    client_id: u32,
    sink_id: u32,
}

impl FrameSinkId {
    pub const fn new(client_id: u32, sink_id: u32) -> Self {
        Self { client_id, sink_id }
    }

    /// `is_valid()`: either id is non-zero.
    pub const fn is_valid(&self) -> bool {
        self.client_id != 0 || self.sink_id != 0
    }

    pub const fn client_id(&self) -> u32 {
        self.client_id
    }

    pub const fn sink_id(&self) -> u32 {
        self.sink_id
    }

    /// `hash()`: `base::HashInts` of the two ids.
    pub fn hash_value(&self) -> u64 {
        hash_ints32(self.client_id, self.sink_id)
    }

    /// `ToString()`: `FrameSinkId(client, sink)`.
    pub fn to_string_plain(&self) -> String {
        format!("FrameSinkId({}, {})", self.client_id, self.sink_id)
    }

    /// `ToString(debug_label)`: `FrameSinkId[label](client, sink)`.
    pub fn to_string_with_label(&self, debug_label: &str) -> String {
        format!(
            "FrameSinkId[{}]({}, {})",
            debug_label, self.client_id, self.sink_id
        )
    }

    /// `WriteIntoTrace`: writes the two ids into the trace protocol buffer.
    pub fn write_into_trace(&self, proto: &mut dyn FrameSinkIdTraceWriter) {
        proto.set_frame_sink_client_id(self.client_id);
        proto.set_frame_sink_id(self.sink_id);
    }
}

/// The setters of `perfetto::protos::pbzero::FrameSinkId` that
/// `WriteIntoTrace` calls. Perfetto is in no crate, so the trace writer
/// implements this trait.
pub trait FrameSinkIdTraceWriter {
    fn set_frame_sink_client_id(&mut self, value: u32);
    fn set_frame_sink_id(&mut self, value: u32);
}

/// `operator<<`.
impl fmt::Display for FrameSinkId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_string_plain())
    }
}

/// `FrameSinkIdHash`.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameSinkIdHash;

impl FrameSinkIdHash {
    pub fn hash(&self, key: &FrameSinkId) -> u64 {
        key.hash_value()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_invalid() {
        let id = FrameSinkId::default();
        assert!(!id.is_valid());
        assert_eq!(0, id.client_id());
        assert_eq!(0, id.sink_id());
    }

    #[test]
    fn valid_if_either_id_is_set() {
        assert!(FrameSinkId::new(1, 0).is_valid());
        assert!(FrameSinkId::new(0, 1).is_valid());
        assert!(!FrameSinkId::new(0, 0).is_valid());
    }

    #[test]
    fn ordering_is_by_client_then_sink() {
        assert!(FrameSinkId::new(1, 9) < FrameSinkId::new(2, 0));
        assert!(FrameSinkId::new(2, 1) < FrameSinkId::new(2, 2));
        assert_eq!(FrameSinkId::new(3, 4), FrameSinkId::new(3, 4));
    }

    #[test]
    fn to_string_forms() {
        let id = FrameSinkId::new(4294967295, 7);
        assert_eq!("FrameSinkId(4294967295, 7)", id.to_string_plain());
        assert_eq!("FrameSinkId(4294967295, 7)", id.to_string());
        assert_eq!(
            "FrameSinkId[label](1, 2)",
            FrameSinkId::new(1, 2).to_string_with_label("label")
        );
    }

    #[test]
    fn write_into_trace_sets_both_ids() {
        #[derive(Default)]
        struct Recorder {
            calls: Vec<(&'static str, u32)>,
        }
        impl FrameSinkIdTraceWriter for Recorder {
            fn set_frame_sink_client_id(&mut self, value: u32) {
                self.calls.push(("client_id", value));
            }
            fn set_frame_sink_id(&mut self, value: u32) {
                self.calls.push(("sink_id", value));
            }
        }
        let mut recorder = Recorder::default();
        FrameSinkId::new(5, 6).write_into_trace(&mut recorder);
        assert_eq!(vec![("client_id", 5), ("sink_id", 6)], recorder.calls);
    }

    #[test]
    fn hash_matches_hash_ints() {
        let id = FrameSinkId::new(5, 6);
        assert_eq!(hash_ints32(5, 6), id.hash_value());
        assert_eq!(hash_ints32(5, 6), FrameSinkIdHash.hash(&id));
    }
}
