// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/guest_view/web_view/web_view_renderer_state.{h,cc}`:
//! the state of the WebView guest renderer processes.
//!
//! The C++ class is a process-wide singleton whose maps are guarded by two
//! locks. The Rust version keeps the same lock order: the info map is locked
//! before the partition map. The C++ `base::Lock` does not poison, so a
//! poisoned `Mutex` is read through `PoisonError::into_inner`.
//!
//! The C++ out-parameters become return values: a `bool` plus an out-parameter
//! becomes an `Option`. `GetOwnerInfo` returns both outputs together, because
//! its C++ callers may pass null for either one.
//!
//! The counters of frames per guest process saturate instead of overflowing.
//! The `WebViewInfo` default value sets the integers to 0, where C++ leaves
//! them unset.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use content_public_s1::child_process_id::ChildProcessId;
use content_public_s1::global_routing_id::GlobalRenderFrameHostId;

/// Information about one WebView embedder and guest frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebViewInfo {
    pub embedder_process_id: ChildProcessId,
    pub instance_id: i32,
    pub rules_registry_id: i32,
    pub partition_id: String,
    pub owner_host: String,
    pub content_script_ids: BTreeSet<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct WebViewPartitionInfo {
    web_view_frame_count: i32,
    partition_id: String,
}

impl WebViewPartitionInfo {
    fn new(count: i32, partition: &str) -> Self {
        WebViewPartitionInfo {
            web_view_frame_count: count,
            partition_id: partition.to_string(),
        }
    }
}

type WebViewInfoMap = BTreeMap<GlobalRenderFrameHostId, WebViewInfo>;
type WebViewPartitionIdMap = BTreeMap<i32, WebViewPartitionInfo>;

/// Manages state data for WebView guest renderer processes.
#[derive(Debug)]
pub struct WebViewRendererState {
    // Maps WebView guest frames (identified by process ID and RenderFrameHost
    // routing ID pairs) to WebViewInfo.
    web_view_info_map: Mutex<WebViewInfoMap>,
    // Maps each WebView guest renderer process ID to its partition ID.
    web_view_partition_id_map: Mutex<WebViewPartitionIdMap>,
}

static INSTANCE: OnceLock<WebViewRendererState> = OnceLock::new();

/// Locks a map. A poisoned lock is used as it is, as `base::Lock` does.
fn lock<T>(map: &Mutex<T>) -> MutexGuard<'_, T> {
    map.lock().unwrap_or_else(PoisonError::into_inner)
}

impl WebViewRendererState {
    fn new() -> Self {
        WebViewRendererState {
            web_view_info_map: Mutex::new(BTreeMap::new()),
            web_view_partition_id_map: Mutex::new(BTreeMap::new()),
        }
    }

    /// Returns the process-wide instance.
    pub fn get_instance() -> &'static WebViewRendererState {
        INSTANCE.get_or_init(WebViewRendererState::new)
    }

    /// Looks up the information for the embedder WebView for a
    /// RenderViewHost, given its process and view ID.
    pub fn get_info(&self, guest_process_id: i32, guest_routing_id: i32) -> Option<WebViewInfo> {
        let info_map = lock(&self.web_view_info_map);
        let global_routing_id =
            GlobalRenderFrameHostId::from_unsafe_values(guest_process_id, guest_routing_id);
        info_map.get(&global_routing_id).cloned()
    }

    /// Looks up the owner of a WebView guest process, given its process ID.
    /// Returns the owner's process ID and host if found.
    pub fn get_owner_info(&self, guest_process_id: i32) -> Option<(i32, String)> {
        let info_map = lock(&self.web_view_info_map);
        // The first entry of the process in key order decides the result.
        info_map
            .iter()
            .find(|(id, _)| id.child_id.get_unsafe_value() == guest_process_id)
            .map(|(_, info)| (info.embedder_process_id.value(), info.owner_host.clone()))
    }

    /// Looks up the partition ID for a WebView guest process.
    pub fn get_partition_id(&self, guest_process_id: i32) -> Option<String> {
        let partition_map = lock(&self.web_view_partition_id_map);
        partition_map
            .get(&guest_process_id)
            .map(|info| info.partition_id.clone())
    }

    /// Returns the content script IDs of the given guest process, or `None` if
    /// no frame of the process is known.
    pub fn get_content_script_ids_for_process(
        &self,
        guest_process_id: ChildProcessId,
    ) -> Option<BTreeSet<String>> {
        let info_map = lock(&self.web_view_info_map);
        let mut script_ids: Option<BTreeSet<String>> = None;
        for (id, info) in info_map.iter() {
            if id.child_id == guest_process_id {
                script_ids
                    .get_or_insert_with(BTreeSet::new)
                    .extend(info.content_script_ids.iter().cloned());
            }
        }
        script_ids
    }

    /// Returns true if the renderer with process ID `render_process_id` is a
    /// WebView guest process.
    pub fn is_guest(&self, render_process_id: i32) -> bool {
        let partition_map = lock(&self.web_view_partition_id_map);
        partition_map.contains_key(&render_process_id)
    }

    /// Adds the script IDs to every frame of the WebView instance.
    pub fn add_content_script_ids(
        &self,
        embedder_process_id: i32,
        view_instance_id: i32,
        script_ids: &BTreeSet<String>,
    ) {
        let mut info_map = lock(&self.web_view_info_map);
        // Every entry is visited, since one <webview> may have several frames.
        for info in info_map.values_mut() {
            if info.embedder_process_id.value() == embedder_process_id
                && info.instance_id == view_instance_id
            {
                info.content_script_ids.extend(script_ids.iter().cloned());
            }
        }
    }

    /// Removes the script IDs from every frame of the WebView instance.
    pub fn remove_content_script_ids(
        &self,
        embedder_process_id: i32,
        view_instance_id: i32,
        script_ids: &BTreeSet<String>,
    ) {
        let mut info_map = lock(&self.web_view_info_map);
        // Every entry is visited, since one <webview> may have several frames.
        for info in info_map.values_mut() {
            if info.embedder_process_id.value() == embedder_process_id
                && info.instance_id == view_instance_id
            {
                for id in script_ids {
                    info.content_script_ids.remove(id);
                }
            }
        }
    }

    /// Returns the number of WebView guest instances tracked by this object.
    pub fn guest_count_for_testing(&self) -> usize {
        lock(&self.web_view_info_map).len()
    }

    /// Adds a guest frame, as a test does.
    pub fn add_guest_for_testing(
        &self,
        guest_process_id: i32,
        guest_routing_id: i32,
        web_view_info: &WebViewInfo,
    ) {
        self.add_guest(guest_process_id, guest_routing_id, web_view_info);
    }

    /// Removes a guest frame, as a test does.
    pub fn remove_guest_for_testing(&self, guest_process_id: i32, guest_routing_id: i32) {
        self.remove_guest(guest_process_id, guest_routing_id);
    }

    // Adds a WebView guest frame. Both locks are held, the info map first.
    pub(crate) fn add_guest(
        &self,
        guest_process_id: i32,
        guest_routing_id: i32,
        web_view_info: &WebViewInfo,
    ) {
        let mut info_map = lock(&self.web_view_info_map);
        let mut partition_map = lock(&self.web_view_partition_id_map);

        let global_routing_id =
            GlobalRenderFrameHostId::from_unsafe_values(guest_process_id, guest_routing_id);
        let updating = info_map.contains_key(&global_routing_id);
        info_map.insert(global_routing_id, web_view_info.clone());
        if updating {
            return;
        }

        if let Some(info) = partition_map.get_mut(&guest_process_id) {
            info.web_view_frame_count = info.web_view_frame_count.saturating_add(1);
            return;
        }
        partition_map.insert(
            guest_process_id,
            WebViewPartitionInfo::new(1, &web_view_info.partition_id),
        );
    }

    // Removes a WebView guest frame. Both locks are held, the info map first.
    pub(crate) fn remove_guest(&self, guest_process_id: i32, guest_routing_id: i32) {
        let mut info_map = lock(&self.web_view_info_map);
        let mut partition_map = lock(&self.web_view_partition_id_map);

        let global_routing_id =
            GlobalRenderFrameHostId::from_unsafe_values(guest_process_id, guest_routing_id);
        // The frame may have been removed already, for example when the
        // <webview> process was terminated and then reloaded. The count must
        // not be decremented twice in that case.
        if info_map.remove(&global_routing_id).is_none() {
            return;
        }

        if let Some(info) = partition_map.get_mut(&guest_process_id) {
            if info.web_view_frame_count > 1 {
                info.web_view_frame_count -= 1;
                return;
            }
        }
        partition_map.remove(&guest_process_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn child(id: i32) -> ChildProcessId {
        ChildProcessId::from_unsafe_value(id)
    }

    fn info(embedder: i32, instance: i32, partition: &str, owner: &str) -> WebViewInfo {
        WebViewInfo {
            embedder_process_id: child(embedder),
            instance_id: instance,
            rules_registry_id: 7,
            partition_id: partition.to_string(),
            owner_host: owner.to_string(),
            content_script_ids: BTreeSet::new(),
        }
    }

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn default_info_has_invalid_process_and_empty_fields() {
        let default = WebViewInfo::default();
        assert!(!default.embedder_process_id.is_valid());
        assert_eq!(0, default.instance_id);
        assert_eq!(0, default.rules_registry_id);
        assert!(default.partition_id.is_empty());
        assert!(default.owner_host.is_empty());
        assert!(default.content_script_ids.is_empty());
    }

    #[test]
    fn add_and_remove_guest_counts_frames_per_process() {
        let state = WebViewRendererState::new();
        assert!(!state.is_guest(10));

        state.add_guest_for_testing(10, 1, &info(1, 2, "persist:a", "example.com"));
        assert!(state.is_guest(10));
        assert_eq!(Some("persist:a".to_string()), state.get_partition_id(10));
        assert_eq!(1, state.guest_count_for_testing());

        // A second frame of the same process keeps the partition.
        state.add_guest_for_testing(10, 2, &info(1, 2, "persist:other", "example.com"));
        assert_eq!(2, state.guest_count_for_testing());
        assert_eq!(Some("persist:a".to_string()), state.get_partition_id(10));

        // The first frame goes; the process is still a guest.
        state.remove_guest_for_testing(10, 1);
        assert!(state.is_guest(10));
        assert_eq!(1, state.guest_count_for_testing());

        // The last frame goes; the process is no longer a guest.
        state.remove_guest_for_testing(10, 2);
        assert!(!state.is_guest(10));
        assert_eq!(None, state.get_partition_id(10));
        assert_eq!(0, state.guest_count_for_testing());
    }

    #[test]
    fn removing_an_unknown_frame_does_not_change_the_count() {
        let state = WebViewRendererState::new();
        state.add_guest_for_testing(10, 1, &info(1, 2, "persist:a", "example.com"));
        state.add_guest_for_testing(10, 2, &info(1, 2, "persist:a", "example.com"));

        state.remove_guest_for_testing(10, 3);
        state.remove_guest_for_testing(10, 1);
        state.remove_guest_for_testing(10, 1);
        // The count was 2 before the first removal, so one frame remains, and
        // the second removal of frame 1 must not take it away.
        assert!(state.is_guest(10));
        assert_eq!(1, state.guest_count_for_testing());
    }

    #[test]
    fn updating_a_frame_does_not_count_it_twice() {
        let state = WebViewRendererState::new();
        state.add_guest_for_testing(10, 1, &info(1, 2, "persist:a", "a.example"));
        state.add_guest_for_testing(10, 1, &info(1, 3, "persist:a", "b.example"));
        assert_eq!(1, state.guest_count_for_testing());

        // One removal ends the process, since the count is 1.
        state.remove_guest_for_testing(10, 1);
        assert!(!state.is_guest(10));
        assert_eq!(0, state.guest_count_for_testing());
    }

    #[test]
    fn get_info_returns_the_stored_frame() {
        let state = WebViewRendererState::new();
        let stored = info(1, 2, "persist:a", "example.com");
        state.add_guest_for_testing(10, 1, &stored);

        assert_eq!(Some(stored), state.get_info(10, 1));
        assert_eq!(None, state.get_info(10, 2));
        assert_eq!(None, state.get_info(11, 1));
    }

    #[test]
    fn get_owner_info_finds_the_process() {
        let state = WebViewRendererState::new();
        state.add_guest_for_testing(10, 1, &info(4, 2, "persist:a", "owner.example"));
        assert_eq!(
            Some((4, "owner.example".to_string())),
            state.get_owner_info(10)
        );
        assert_eq!(None, state.get_owner_info(11));
    }

    #[test]
    fn content_script_ids_are_added_and_removed_per_instance() {
        let state = WebViewRendererState::new();
        state.add_guest_for_testing(10, 1, &info(1, 2, "persist:a", "example.com"));
        state.add_guest_for_testing(11, 1, &info(1, 2, "persist:a", "example.com"));
        state.add_guest_for_testing(12, 1, &info(1, 9, "persist:a", "example.com"));

        state.add_content_script_ids(1, 2, &set(&["s1", "s2"]));
        // Both frames of the instance 2 get the ids; instance 9 does not.
        assert_eq!(
            Some(set(&["s1", "s2"])),
            state.get_content_script_ids_for_process(child(10))
        );
        assert_eq!(
            Some(set(&["s1", "s2"])),
            state.get_content_script_ids_for_process(child(11))
        );
        assert_eq!(
            Some(set(&[])),
            state.get_content_script_ids_for_process(child(12))
        );

        state.remove_content_script_ids(1, 2, &set(&["s1", "missing"]));
        assert_eq!(
            Some(set(&["s2"])),
            state.get_content_script_ids_for_process(child(10))
        );
        assert_eq!(
            Some(set(&["s2"])),
            state.get_content_script_ids_for_process(child(11))
        );
    }

    #[test]
    fn content_script_ids_of_unknown_process_are_none() {
        let state = WebViewRendererState::new();
        assert_eq!(None, state.get_content_script_ids_for_process(child(5)));
        // A process with a known frame but no ids returns an empty set.
        state.add_guest_for_testing(5, 1, &info(1, 2, "persist:a", "example.com"));
        assert_eq!(
            Some(BTreeSet::new()),
            state.get_content_script_ids_for_process(child(5))
        );
    }

    #[test]
    fn other_embedder_instances_are_not_changed() {
        let state = WebViewRendererState::new();
        state.add_guest_for_testing(10, 1, &info(1, 2, "persist:a", "example.com"));
        state.add_content_script_ids(3, 2, &set(&["s1"]));
        assert_eq!(
            Some(BTreeSet::new()),
            state.get_content_script_ids_for_process(child(10))
        );
    }

    #[test]
    fn get_instance_returns_the_same_object() {
        let first = WebViewRendererState::get_instance();
        let second = WebViewRendererState::get_instance();
        assert!(std::ptr::eq(first, second));
    }
}
