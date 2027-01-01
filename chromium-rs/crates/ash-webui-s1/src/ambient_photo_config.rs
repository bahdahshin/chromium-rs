// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/ambient/model/ambient_photo_config.{h,cc}`.
//!
//! `base::EnumSet<Marker>` is a `BTreeSet<Marker>` here.

use std::collections::BTreeSet;
use std::fmt;

/// `ash::AmbientPhotoConfig`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AmbientPhotoConfig {
    /// If true, topics from the IMAX server containing a primary and related
    /// image are always split into two topics, where the second topic's primary
    /// image is set to the "related" image from the original paired topic.
    ///
    /// If false, topics may contain a pair of primary and related photos.
    pub should_split_topics: bool,
    /// How many sets of decoded topics to keep buffered at any given time while
    /// rendering, where the size of each set is `topic_set_size`.
    pub num_topic_sets_to_buffer: usize,
    /// The maximum number of topics that the UI will display at any given time.
    pub topic_set_size: usize,
    /// The minimum number of topics required for the UI to launch and be
    /// functional. Must be <= `get_num_decoded_topics_to_buffer()`.
    pub min_total_topics_required: usize,
    /// Markers at which a new set of topics should be decoded and written to
    /// the model.
    pub refresh_topic_markers: BTreeSet<Marker>,
}

/// `AmbientPhotoConfig::Marker`: a point of interest in the cyclic UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Marker {
    /// A one-time event when the UI first starts rendering (the start of the
    /// very first cycle).
    UiStartRendering = 0,
    /// Marks the end of one UI cycle, and by extension, the start of another
    /// cycle.
    UiCycleEnded = 1,
}

impl fmt::Display for Marker {
    /// `operator<<(std::ostream&, Marker)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Marker::UiStartRendering => f.write_str("UI_START_RENDERING"),
            Marker::UiCycleEnded => f.write_str("UI_CYCLE_ENDED"),
        }
    }
}

impl AmbientPhotoConfig {
    /// `GetNumDecodedTopicsToBuffer`: the number of topics to keep decoded.
    /// Wraps on overflow, as the C++ `size_t` multiplication does.
    pub fn get_num_decoded_topics_to_buffer(&self) -> usize {
        self.num_topic_sets_to_buffer
            .wrapping_mul(self.topic_set_size)
    }

    /// `IsEmpty`: true if no topics are buffered.
    pub fn is_empty(&self) -> bool {
        self.get_num_decoded_topics_to_buffer() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_empty() {
        let config = AmbientPhotoConfig::default();
        assert!(!config.should_split_topics);
        assert_eq!(0, config.get_num_decoded_topics_to_buffer());
        assert!(config.is_empty());
        assert!(config.refresh_topic_markers.is_empty());
    }

    #[test]
    fn decoded_topics_are_sets_times_size() {
        let config = AmbientPhotoConfig {
            num_topic_sets_to_buffer: 3,
            topic_set_size: 4,
            ..AmbientPhotoConfig::default()
        };
        assert_eq!(12, config.get_num_decoded_topics_to_buffer());
        assert!(!config.is_empty());
    }

    #[test]
    fn a_zero_set_size_makes_the_config_empty() {
        let config = AmbientPhotoConfig {
            num_topic_sets_to_buffer: 3,
            ..AmbientPhotoConfig::default()
        };
        assert!(config.is_empty());
    }

    #[test]
    fn markers_print_their_names() {
        assert_eq!("UI_START_RENDERING", Marker::UiStartRendering.to_string());
        assert_eq!("UI_CYCLE_ENDED", Marker::UiCycleEnded.to_string());
    }

    #[test]
    fn marker_set_keeps_markers_in_order() {
        let config = AmbientPhotoConfig {
            refresh_topic_markers: BTreeSet::from([Marker::UiCycleEnded, Marker::UiStartRendering]),
            ..AmbientPhotoConfig::default()
        };
        assert!(config
            .refresh_topic_markers
            .contains(&Marker::UiStartRendering));
        assert_eq!(
            vec![Marker::UiStartRendering, Marker::UiCycleEnded],
            config.refresh_topic_markers.into_iter().collect::<Vec<_>>()
        );
    }
}
