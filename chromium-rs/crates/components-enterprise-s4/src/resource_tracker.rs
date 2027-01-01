// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_load_metrics/browser/resource_tracker.h` and `.cc`.
//!
//! The tracker keeps the resource loads that are still in progress, and the
//! previous update of each load that received one in the last round.
//!
//! `page_load_metrics::mojom::ResourceDataUpdate` is in a `.mojom` file with no
//! Rust crate, so its struct and `CacheType` are ported here, with every field.

use std::collections::BTreeMap;

use chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize;
use chromium_mojom::services::network::public::mojom::originating_process_id::{
    BrowserProcessId, OriginatingProcessId as MojomOriginatingProcessId, RendererProcessId,
};
use content_public_s2::global_request_id::GlobalRequestID;
use services_network_s3::originating_process_id::OriginatingProcessId;

/// `page_load_metrics::mojom::CacheType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CacheType {
    /// The resource came from the network.
    #[default]
    NotCached = 0,
    /// The resource was served by the HTTP cache.
    Http = 1,
    /// The resource was served by the renderer's memory cache.
    Memory = 2,
}

/// `page_load_metrics::mojom::ResourceDataUpdate`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResourceDataUpdate {
    /// The id for the resource request.
    pub request_id: i32,
    /// Network bytes received since the last timing update.
    pub delta_bytes: ByteSize,
    /// Total network bytes received across timing updates.
    pub received_data_length: ByteSize,
    /// The length of the response body before removing any content encodings.
    /// Only set for complete resources.
    pub encoded_body_length: ByteSize,
    /// The length of the response body after decoding. Only set for complete
    /// resources.
    pub decoded_body_length: ByteSize,
    /// Whether this resource load has completed.
    pub is_complete: bool,
    /// Whether this resource was tagged as an ad in the renderer.
    pub reported_as_ad_resource: bool,
    /// Whether this resource was loaded in the top-level frame.
    pub is_main_frame_resource: bool,
    /// Which cache this resource originated from, if any.
    pub cache_type: CacheType,
    /// Whether this resource is the primary resource for a frame.
    pub is_primary_frame_resource: bool,
    /// The MIME type from the network response header.
    pub mime_type: String,
    /// Whether the scheme of this resource indicates a secure connection.
    pub is_secure_scheme: bool,
    /// Whether a proxy was used for this resource.
    pub proxy_used: bool,
}

/// `ResourceTracker::ResourceMap`.
pub type ResourceMap = BTreeMap<GlobalRequestID, ResourceDataUpdate>;

/// `page_load_metrics::ResourceTracker`.
#[derive(Debug, Default)]
pub struct ResourceTracker {
    /// Loads that have started but not completed.
    unfinished_resources: ResourceMap,
    /// The previous update of each load that received one in the last call
    /// to `update_resource_data_use`, and is still loading or just completed.
    previous_resource_updates: ResourceMap,
}

/// Converts the `services_network` wrapper to the mojom type that
/// `GlobalRequestID` takes, as `GlobalRequestID` takes the mojom type in C++.
fn to_mojom_process_id(process: &OriginatingProcessId) -> MojomOriginatingProcessId {
    if process.is_browser() {
        MojomOriginatingProcessId::BrowserProcessId(BrowserProcessId::default())
    } else {
        MojomOriginatingProcessId::RendererProcessId(RendererProcessId {
            process_id: process.get_unsafe_value(),
        })
    }
}

impl ResourceTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Updates the map of ongoing loads with the updates of one renderer.
    /// `process_id` is the renderer process that sent them.
    pub fn update_resource_data_use(&mut self, process_id: i32, resources: &[ResourceDataUpdate]) {
        // Previous updates are kept only for the loads of this round, so that
        // completed loads do not stay in the map.
        self.previous_resource_updates.clear();
        for resource in resources {
            self.process_resource_update(process_id, resource);
        }
    }

    pub fn unfinished_resources(&self) -> &ResourceMap {
        &self.unfinished_resources
    }

    pub fn has_previous_update_for_resource(&self, request_id: &GlobalRequestID) -> bool {
        self.previous_resource_updates.contains_key(request_id)
    }

    /// `GetPreviousUpdateForResource`. The C++ call needs
    /// `HasPreviousUpdateForResource` to be true first. Here the result is
    /// `None` when there is no such update.
    pub fn get_previous_update_for_resource(
        &self,
        request_id: &GlobalRequestID,
    ) -> Option<&ResourceDataUpdate> {
        self.previous_resource_updates.get(request_id)
    }

    fn process_resource_update(&mut self, process_id: i32, resource: &ResourceDataUpdate) {
        // Resources from the memory cache are not stored, because the same
        // load can arrive again from another document.
        if resource.cache_type == CacheType::Memory {
            return;
        }

        let global_id = GlobalRequestID::new(
            to_mojom_process_id(&OriginatingProcessId::from_unsafe_value(process_id)),
            resource.request_id,
        );

        // The first update of a resource.
        let Some(existing) = self.unfinished_resources.get(&global_id).cloned() else {
            if !resource.is_complete {
                self.unfinished_resources
                    .insert(global_id, resource.clone());
            }
            return;
        };

        // A new update of a tracked resource: keep the previous one.
        self.previous_resource_updates
            .insert(global_id.clone(), existing);

        // A completed resource leaves the unfinished map. The previous update is
        // kept until the next call.
        if resource.is_complete {
            self.unfinished_resources.remove(&global_id);
        } else {
            self.unfinished_resources
                .insert(global_id, resource.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROCESS_ID: i32 = 0;

    fn request_id(resource_id: i32) -> GlobalRequestID {
        GlobalRequestID::new(
            to_mojom_process_id(&OriginatingProcessId::browser()),
            resource_id,
        )
    }

    fn bytes(size: u64) -> ByteSize {
        ByteSize { size }
    }

    struct Fixture {
        tracker: ResourceTracker,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                tracker: ResourceTracker::new(),
            }
        }

        fn start_resource_load(&mut self, resource_id: i32, is_complete: bool) {
            self.create_resource_update(resource_id, bytes(0), is_complete);
        }

        fn advance_resource_load(&mut self, resource_id: i32, bytes_received: ByteSize) {
            self.create_resource_update(resource_id, bytes_received, false);
        }

        fn complete_resource_load(&mut self, resource_id: i32) {
            self.create_resource_update(resource_id, bytes(0), true);
        }

        fn has_unfinished_resource(&self, resource_id: i32) -> bool {
            self.tracker
                .unfinished_resources()
                .contains_key(&request_id(resource_id))
        }

        fn get_unfinished_resource_bytes(&self, resource_id: i32) -> ByteSize {
            self.tracker.unfinished_resources()[&request_id(resource_id)]
                .delta_bytes
                .clone()
        }

        fn has_previous_update_for_resource(&self, resource_id: i32) -> bool {
            self.tracker
                .has_previous_update_for_resource(&request_id(resource_id))
        }

        fn get_previous_resource_update_delta(&self, resource_id: i32) -> ByteSize {
            self.tracker
                .get_previous_update_for_resource(&request_id(resource_id))
                .map(|update| update.delta_bytes.clone())
                .unwrap_or_default()
        }

        fn create_resource_update(
            &mut self,
            request_id: i32,
            delta_bytes: ByteSize,
            is_complete: bool,
        ) {
            let update = ResourceDataUpdate {
                request_id,
                delta_bytes,
                is_complete,
                ..ResourceDataUpdate::default()
            };
            self.tracker
                .update_resource_data_use(PROCESS_ID, std::slice::from_ref(&update));
        }
    }

    /// Resources are added to, and removed from, the map of ongoing loads.
    #[test]
    fn unfinished_resource_map() {
        let mut fx = Fixture::new();
        fx.start_resource_load(0, false);
        fx.start_resource_load(1, false);
        fx.start_resource_load(2, false);

        // Completed resources are not stored in the unfinished map.
        assert!(fx.has_unfinished_resource(0));
        fx.complete_resource_load(0);
        assert!(!fx.has_unfinished_resource(0));

        // A resource with several updates stays in the map until it completes.
        fx.advance_resource_load(1, bytes(10));
        fx.advance_resource_load(1, bytes(20));
        assert!(fx.has_unfinished_resource(1));
        fx.complete_resource_load(1);
        assert!(!fx.has_unfinished_resource(1));

        // The unfinished map keeps the most recent update.
        assert_eq!(bytes(0), fx.get_unfinished_resource_bytes(2));
        fx.advance_resource_load(2, bytes(10));
        assert_eq!(bytes(10), fx.get_unfinished_resource_bytes(2));
        fx.advance_resource_load(2, bytes(20));
        fx.advance_resource_load(2, bytes(30));
        assert_eq!(bytes(30), fx.get_unfinished_resource_bytes(2));
    }

    /// Previous updates are kept only as long as the rules of the tracker say.
    #[test]
    fn previous_update_resource_map() {
        let mut fx = Fixture::new();
        fx.start_resource_load(0, false);
        fx.start_resource_load(1, false);
        assert!(!fx.has_previous_update_for_resource(0));
        assert!(!fx.has_previous_update_for_resource(1));

        fx.advance_resource_load(1, bytes(10));
        assert!(fx.has_previous_update_for_resource(1));

        // The previous update is only kept for resources that got an update in
        // the previous call. Resource 1 got none in this call.
        fx.advance_resource_load(0, bytes(0));
        assert!(!fx.has_previous_update_for_resource(1));

        // The load of resource 1 is still running, so the update of 10 bytes is
        // kept.
        fx.advance_resource_load(1, bytes(20));
        assert!(fx.has_previous_update_for_resource(1));
        assert_eq!(bytes(10), fx.get_previous_resource_update_delta(1));

        // A newly completed resource keeps its previous update.
        fx.complete_resource_load(1);
        assert!(fx.has_previous_update_for_resource(1));
        assert_eq!(bytes(20), fx.get_previous_resource_update_delta(1));

        // That update is removed once other resources are loaded.
        fx.complete_resource_load(0);
        assert!(!fx.has_previous_update_for_resource(1));
    }

    /// A resource that gets one update, and completes, is never stored.
    #[test]
    fn single_update_resource_not_stored() {
        let mut fx = Fixture::new();
        fx.start_resource_load(0, true);
        assert!(!fx.has_unfinished_resource(0));
        assert!(!fx.has_previous_update_for_resource(0));

        // A new resource does not give the completed one a previous update.
        fx.start_resource_load(1, true);
        assert!(!fx.has_unfinished_resource(0));
        assert!(!fx.has_previous_update_for_resource(0));
    }
}
