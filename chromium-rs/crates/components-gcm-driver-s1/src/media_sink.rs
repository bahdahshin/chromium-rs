// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/media_router/common/media_sink.h` and `.cc`.

use std::cmp::Ordering;

use components_download_s1::media_route_provider_helper::MediaRouteProviderId;

/// `icu::Collator`: the locale-based comparison of two strings. No crate has
/// an ICU collator yet, so the comparison is a trait that the caller supplies.
pub trait Collator {
    /// `CompareString16WithCollator()` of the two strings.
    fn compare(&self, a: &str, b: &str) -> Ordering;
}

/// `SinkIconType`. The values are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SinkIconType {
    Cast = 0,
    CastAudioGroup = 1,
    CastAudio = 2,
    WiredDisplay = 6,
    Generic = 7,
    TotalCount = 8,
}

/// `MediaSink`: a device that can show a media route.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaSink {
    /// Unique identifier for the MediaSink.
    sink_id: String,
    /// Descriptive name of the MediaSink.
    name: String,
    /// The type of icon that corresponds with the MediaSink.
    icon_type: SinkIconType,
    /// The ID of the MediaRouteProvider that the MediaSink belongs to.
    provider_id: MediaRouteProviderId,
}

impl MediaSink {
    /// `MediaSink(sink_id, name, icon_type, provider_id)`.
    pub fn new(
        sink_id: &str,
        name: &str,
        icon_type: SinkIconType,
        provider_id: MediaRouteProviderId,
    ) -> Self {
        Self {
            sink_id: sink_id.to_owned(),
            name: name.to_owned(),
            icon_type,
            provider_id,
        }
    }

    /// `MediaSink::id()`.
    pub fn id(&self) -> &str {
        &self.sink_id
    }

    /// `MediaSink::set_sink_id()`.
    pub fn set_sink_id(&mut self, sink_id: &str) {
        self.sink_id = sink_id.to_owned();
    }

    /// `MediaSink::name()`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// `MediaSink::set_name()`.
    pub fn set_name(&mut self, name: &str) {
        self.name = name.to_owned();
    }

    /// `MediaSink::icon_type()`.
    pub fn icon_type(&self) -> SinkIconType {
        self.icon_type
    }

    /// `MediaSink::set_icon_type()`.
    pub fn set_icon_type(&mut self, icon_type: SinkIconType) {
        self.icon_type = icon_type;
    }

    /// `MediaSink::provider_id()`.
    pub fn provider_id(&self) -> MediaRouteProviderId {
        self.provider_id
    }

    /// `MediaSink::set_provider_id()`.
    pub fn set_provider_id(&mut self, provider_id: MediaRouteProviderId) {
        self.provider_id = provider_id;
    }

    /// `MediaSink::CompareUsingCollator()`. Compares first by icon type, then
    /// by name using `collator` (or by bytes when there is none), and finally
    /// by ID.
    pub fn compare_using_collator(
        &self,
        other: &MediaSink,
        collator: Option<&dyn Collator>,
    ) -> bool {
        if self.icon_type != other.icon_type {
            return self.icon_type < other.icon_type;
        }

        if let Some(collator) = collator {
            let result = collator.compare(&self.name, &other.name);
            if result != Ordering::Equal {
                return result == Ordering::Less;
            }
        } else {
            // Falls back to a plain comparison when there is no collator.
            let value = self.name.as_bytes().cmp(other.name.as_bytes());
            if value != Ordering::Equal {
                return value == Ordering::Less;
            }
        }

        self.sink_id.as_bytes() < other.sink_id.as_bytes()
    }
}

impl Default for MediaSink {
    /// `MediaSink()`: an empty sink with the generic icon. The C++ leaves the
    /// provider ID unset; here it is the zero value of the enum.
    fn default() -> Self {
        Self {
            sink_id: String::new(),
            name: String::new(),
            icon_type: SinkIconType::Generic,
            provider_id: MediaRouteProviderId::WiredDisplay,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A collator that compares the ASCII letters without case.
    struct CaseInsensitiveCollator;

    impl Collator for CaseInsensitiveCollator {
        fn compare(&self, a: &str, b: &str) -> Ordering {
            a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase())
        }
    }

    fn sink(id: &str, name: &str, icon: SinkIconType) -> MediaSink {
        MediaSink::new(id, name, icon, MediaRouteProviderId::Cast)
    }

    #[test]
    fn default_is_empty_generic_sink() {
        let sink = MediaSink::default();
        assert_eq!(sink.id(), "");
        assert_eq!(sink.name(), "");
        assert_eq!(sink.icon_type(), SinkIconType::Generic);
    }

    #[test]
    fn accessors_and_setters() {
        let mut sink = sink("id1", "Living room", SinkIconType::Cast);
        assert_eq!(sink.id(), "id1");
        assert_eq!(sink.name(), "Living room");
        assert_eq!(sink.icon_type(), SinkIconType::Cast);
        assert_eq!(sink.provider_id(), MediaRouteProviderId::Cast);
        sink.set_sink_id("id2");
        sink.set_name("Kitchen");
        sink.set_icon_type(SinkIconType::WiredDisplay);
        sink.set_provider_id(MediaRouteProviderId::Dial);
        assert_eq!(sink.id(), "id2");
        assert_eq!(sink.name(), "Kitchen");
        assert_eq!(sink.icon_type(), SinkIconType::WiredDisplay);
        assert_eq!(sink.provider_id(), MediaRouteProviderId::Dial);
    }

    #[test]
    fn icon_type_decides_first() {
        let cast = sink("b", "Zebra", SinkIconType::Cast);
        let generic = sink("a", "Apple", SinkIconType::Generic);
        assert!(cast.compare_using_collator(&generic, None));
        assert!(!generic.compare_using_collator(&cast, None));
    }

    #[test]
    fn name_without_collator_is_bytewise() {
        let upper = sink("x", "B", SinkIconType::Cast);
        let lower = sink("x", "a", SinkIconType::Cast);
        // 'B' (0x42) sorts before 'a' (0x61) by bytes.
        assert!(upper.compare_using_collator(&lower, None));
        assert!(!lower.compare_using_collator(&upper, None));
    }

    #[test]
    fn name_with_collator() {
        let a = sink("x", "apple", SinkIconType::Cast);
        let b = sink("x", "BANANA", SinkIconType::Cast);
        let collator = CaseInsensitiveCollator;
        assert!(a.compare_using_collator(&b, Some(&collator)));
        assert!(!a.compare_using_collator(&b, None));
    }

    #[test]
    fn equal_names_compare_by_id() {
        let a = sink("a", "Same", SinkIconType::Cast);
        let b = sink("b", "Same", SinkIconType::Cast);
        assert!(a.compare_using_collator(&b, None));
        assert!(!b.compare_using_collator(&a, None));
        let collator = CaseInsensitiveCollator;
        assert!(a.compare_using_collator(&b, Some(&collator)));
        assert!(!a.compare_using_collator(&a, Some(&collator)));
    }

    #[test]
    fn test_equals() {
        let sink1 = sink("sinkId", "Sink", SinkIconType::Cast);
        let sink1_copy = sink1.clone();
        assert_eq!(sink1, sink1_copy);
        // No name.
        assert_ne!(sink1, sink("sinkId", "", SinkIconType::Cast));
        // Sink name is different from sink1's.
        assert_ne!(sink1, sink("sinkId", "Other Sink", SinkIconType::Cast));
        // Sink ID is different from sink1's.
        assert_ne!(sink1, sink("otherSinkId", "Sink", SinkIconType::Cast));
        // Sink icon type is different from sink1's.
        assert_ne!(sink1, sink("otherSinkId", "Sink", SinkIconType::Generic));
    }

    #[test]
    fn icon_type_values() {
        assert_eq!(SinkIconType::Cast as i32, 0);
        assert_eq!(SinkIconType::CastAudioGroup as i32, 1);
        assert_eq!(SinkIconType::CastAudio as i32, 2);
        assert_eq!(SinkIconType::WiredDisplay as i32, 6);
        assert_eq!(SinkIconType::Generic as i32, 7);
        assert_eq!(SinkIconType::TotalCount as i32, 8);
    }
}
