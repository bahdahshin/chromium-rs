// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/tracing/public/mojom/data_source_descriptor_mojom_traits.{h,cc}.
//!
//! The C++ getters are the fields of [`DataSourceDescriptor`]. The C++ `Read`
//! is [`DataSourceDescriptor::from_mojom`].

use chromium_mojom::services::tracing::public::mojom::perfetto_service as wire;

use crate::perfetto::DataSourceDescriptor;

impl DataSourceDescriptor {
    /// The mojom form, built from the fields that the C++ getters return.
    pub fn to_mojom(&self) -> wire::DataSourceRegistration {
        wire::DataSourceRegistration {
            name: self.name.clone(),
            id: self.id,
            will_notify_on_start: self.will_notify_on_start,
            will_notify_on_stop: self.will_notify_on_stop,
            handles_incremental_state_clear: self.handles_incremental_state_clear,
            track_event_descriptor_raw: self.track_event_descriptor_raw.clone(),
        }
    }

    /// `StructTraits::Read`. Reading cannot fail: the fields are already typed.
    pub fn from_mojom(data: wire::DataSourceRegistration) -> DataSourceDescriptor {
        DataSourceDescriptor {
            name: data.name,
            id: data.id,
            will_notify_on_start: data.will_notify_on_start,
            will_notify_on_stop: data.will_notify_on_stop,
            handles_incremental_state_clear: data.handles_incremental_state_clear,
            track_event_descriptor_raw: data.track_event_descriptor_raw,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_fields() {
        let descriptor = DataSourceDescriptor {
            name: "track_event".to_owned(),
            id: 7,
            will_notify_on_start: true,
            will_notify_on_stop: false,
            handles_incremental_state_clear: true,
            track_event_descriptor_raw: vec![0xff, 0x00],
        };
        assert_eq!(
            descriptor.clone(),
            DataSourceDescriptor::from_mojom(descriptor.to_mojom())
        );
    }
}
