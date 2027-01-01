// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/video/chromeos/vendor_tag_ops_delegate.{h,cc}`.
//!
//! The delegate reads the vendor tags through the `VendorTagOps` interface
//! on the IPC task queue, and keeps the results for lookup by name. The C++
//! waits on a `WaitableEvent` when another thread asks before the
//! initialization is done. This port runs on one thread, so it returns no
//! entry in that case instead of waiting.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingReceiver, Remote};
use chromium_mojom::media::capture::video::chromeos::mojom::camera_common::VendorTagOps;
use chromium_mojom::media::capture::video::chromeos::mojom::camera_metadata::EntryType;
use chromium_mojom::media::capture::video::chromeos::mojom::camera_metadata_tags::CameraMetadataTag;

/// `media::VendorTagInfo`: one vendor tag.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VendorTagInfo {
    /// The tag. None if the number of the tag is not a `CameraMetadataTag`
    /// of the generated enum.
    pub tag: Option<CameraMetadataTag>,
    /// The name of the section of the tag.
    pub section_name: String,
    /// The name of the tag within its section.
    pub tag_name: String,
    /// The entry type of the tag. None if the number is not an `EntryType`.
    pub r#type: Option<EntryType>,
}

type Ops = Rc<RefCell<Option<Remote<dyn VendorTagOps>>>>;
type OpsRef = Weak<RefCell<Option<Remote<dyn VendorTagOps>>>>;
type SharedState = Rc<RefCell<State>>;

/// The state that the C++ keeps under `lock_`, and the maps.
#[derive(Default)]
struct State {
    /// The partly initialized tags, by number.
    pending_info: BTreeMap<u32, VendorTagInfo>,
    /// The tags by full name, `section.name`.
    name_map: BTreeMap<String, VendorTagInfo>,
    /// The tags by tag. Never filled, as in the C++.
    tag_map: BTreeMap<CameraMetadataTag, VendorTagInfo>,
    /// Whether `initialized_` is signaled.
    initialized: bool,
    /// Whether the initialization is running.
    is_initializing: bool,
}

/// `VendorTagOpsDelegate`: reads the vendor tags of the camera.
pub struct VendorTagOpsDelegate {
    ipc_task_runner: TaskQueue,
    vendor_tag_ops: Ops,
    state: SharedState,
}

/// Calls `call` on the interface, if there is one.
fn call_remote(ops: &Ops, call: impl FnOnce(&(dyn VendorTagOps + 'static)) + 'static) {
    if let Some(remote) = ops.borrow().as_ref() {
        remote.call(call);
    }
}

/// Like [`call_remote`], for a reference that may have been dropped.
fn call_remote_weak(ops: &OpsRef, call: impl FnOnce(&(dyn VendorTagOps + 'static)) + 'static) {
    if let Some(ops) = ops.upgrade() {
        call_remote(&ops, call);
    }
}

/// `StopInitialization`.
fn stop_initialization(state: &SharedState) {
    let mut state = state.borrow_mut();
    state.initialized = true;
    state.is_initializing = false;
}

/// `RemovePending`: removes a tag whose reading has failed or finished, and
/// ends the initialization when none is left.
fn remove_pending(state: &SharedState, tag: u32) {
    let removed = state.borrow_mut().pending_info.remove(&tag).is_some();
    debug_assert!(removed, "RemovePending of a tag that is not pending");
    let empty = state.borrow().pending_info.is_empty();
    if empty {
        stop_initialization(state);
    }
}

/// `OnGotTagCount`.
fn on_got_tag_count(state: &SharedState, ops: &OpsRef, tag_count: i32) {
    // -1 is an error, and 0 means that there is no vendor tag.
    if tag_count == -1 || tag_count == 0 {
        stop_initialization(state);
        return;
    }
    let expected = tag_count as usize;
    let state = Rc::clone(state);
    let ops_for_callback = ops.clone();
    call_remote_weak(ops, move |vendor_tag_ops| {
        vendor_tag_ops.get_all_tags(Box::new(move |tags| {
            on_got_all_tags(&state, &ops_for_callback, expected, &tags);
        }));
    });
}

/// `OnGotAllTags`.
fn on_got_all_tags(state: &SharedState, ops: &OpsRef, tag_count: usize, tags: &[u32]) {
    debug_assert_eq!(tags.len(), tag_count);
    for &tag in tags {
        state.borrow_mut().pending_info.entry(tag).or_default().tag =
            CameraMetadataTag::from_i32(tag as i32);
        let state = Rc::clone(state);
        let ops_for_callback = ops.clone();
        call_remote_weak(ops, move |vendor_tag_ops| {
            vendor_tag_ops.get_section_name(
                tag,
                Box::new(move |section_name| {
                    on_got_section_name(&state, &ops_for_callback, tag, section_name);
                }),
            );
        });
    }
}

/// `OnGotSectionName`.
fn on_got_section_name(state: &SharedState, ops: &OpsRef, tag: u32, section_name: Option<String>) {
    let Some(section_name) = section_name else {
        remove_pending(state, tag);
        return;
    };
    state
        .borrow_mut()
        .pending_info
        .entry(tag)
        .or_default()
        .section_name = section_name;
    let state = Rc::clone(state);
    let ops_for_callback = ops.clone();
    call_remote_weak(ops, move |vendor_tag_ops| {
        vendor_tag_ops.get_tag_name(
            tag,
            Box::new(move |tag_name| {
                on_got_tag_name(&state, &ops_for_callback, tag, tag_name);
            }),
        );
    });
}

/// `OnGotTagName`.
fn on_got_tag_name(state: &SharedState, ops: &OpsRef, tag: u32, tag_name: Option<String>) {
    let Some(tag_name) = tag_name else {
        remove_pending(state, tag);
        return;
    };
    state
        .borrow_mut()
        .pending_info
        .entry(tag)
        .or_default()
        .tag_name = tag_name;
    let state = Rc::clone(state);
    call_remote_weak(ops, move |vendor_tag_ops| {
        vendor_tag_ops.get_tag_type(
            tag,
            Box::new(move |type_number| {
                on_got_tag_type(&state, tag, type_number);
            }),
        );
    });
}

/// `OnGotTagType`.
fn on_got_tag_type(state: &SharedState, tag: u32, type_number: i32) {
    // -1 is an error.
    if type_number == -1 {
        remove_pending(state, tag);
        return;
    }
    let info = {
        let mut state = state.borrow_mut();
        let info = state.pending_info.entry(tag).or_default();
        info.r#type = EntryType::from_i32(type_number);
        info.clone()
    };
    let full_name = format!("{}.{}", info.section_name, info.tag_name);
    state.borrow_mut().name_map.insert(full_name, info);
    remove_pending(state, tag);
}

/// `Reset`: drops the interface and clears all the state.
fn reset(state: &SharedState, ops: &Ops) {
    let remote = ops.borrow_mut().take();
    drop(remote);
    let mut state = state.borrow_mut();
    state.pending_info.clear();
    state.name_map.clear();
    state.tag_map.clear();
    state.initialized = false;
    state.is_initializing = false;
}

impl VendorTagOpsDelegate {
    /// `VendorTagOpsDelegate(ipc_task_runner)`. The methods are called on
    /// `ipc_task_runner`.
    pub fn new(ipc_task_runner: TaskQueue) -> Self {
        Self {
            ipc_task_runner,
            vendor_tag_ops: Rc::new(RefCell::new(None)),
            state: Rc::new(RefCell::new(State::default())),
        }
    }

    /// `MakeReceiver`: creates a new pipe. The returned receiver is for the
    /// side that implements `VendorTagOps`. The delegate keeps the other end,
    /// and resets itself when that end is dropped.
    pub fn make_receiver(&self) -> PendingReceiver<dyn VendorTagOps> {
        let (pending_remote, receiver) = pipe::<dyn VendorTagOps>(&self.ipc_task_runner);
        let remote = pending_remote.bind();
        let state = Rc::clone(&self.state);
        // The remote is owned by `vendor_tag_ops`, so the handler holds it
        // only weakly.
        let ops = Rc::downgrade(&self.vendor_tag_ops);
        remote.set_disconnect_handler(move || {
            if let Some(ops) = ops.upgrade() {
                reset(&state, &ops);
            }
        });
        *self.vendor_tag_ops.borrow_mut() = Some(remote);
        receiver
    }

    /// `Initialize`: reads the tag count, and then the tags.
    pub fn initialize(&self) {
        self.state.borrow_mut().is_initializing = true;
        let state = Rc::clone(&self.state);
        let ops = Rc::downgrade(&self.vendor_tag_ops);
        call_remote(&self.vendor_tag_ops, move |vendor_tag_ops| {
            vendor_tag_ops.get_tag_count(Box::new(move |tag_count| {
                on_got_tag_count(&state, &ops, tag_count);
            }));
        });
    }

    /// `Reset`.
    pub fn reset(&self) {
        reset(&self.state, &self.vendor_tag_ops);
    }

    /// `GetInfoByName`: the tag with the full name `section.name`, if it is
    /// known once the initialization is done. Returns no entry while the
    /// initialization has not finished, where the C++ waits for it.
    pub fn get_info_by_name(&self, full_name: &str) -> Option<VendorTagInfo> {
        let state = self.state.borrow();
        if !state.initialized {
            return None;
        }
        state.name_map.get(full_name).cloned()
    }

    /// `GetInfoByTag`. The tag map is never filled, so this finds nothing.
    /// Returns no entry while the initialization has not finished.
    pub fn get_info_by_tag(&self, tag: CameraMetadataTag) -> Option<VendorTagInfo> {
        let state = self.state.borrow();
        if !state.initialized {
            return None;
        }
        state.tag_map.get(&tag).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::bindings::Receiver;
    use std::collections::HashMap;

    const SCALER_FORMATS: u32 = 851_969;
    const SYNC_MAX_LATENCY: u32 = 1_507_329;

    /// A `VendorTagOps` that answers from fixed data.
    struct FakeVendorTagOps {
        count: i32,
        tags: Vec<u32>,
        sections: HashMap<u32, Option<String>>,
        names: HashMap<u32, Option<String>>,
        types: HashMap<u32, i32>,
    }

    impl VendorTagOps for FakeVendorTagOps {
        fn get_tag_count(&self, callback: Box<dyn FnOnce(i32)>) {
            callback(self.count);
        }

        fn get_all_tags(&self, callback: Box<dyn FnOnce(Vec<u32>)>) {
            callback(self.tags.clone());
        }

        fn get_section_name(&self, tag: u32, callback: Box<dyn FnOnce(Option<String>)>) {
            callback(self.sections.get(&tag).cloned().flatten());
        }

        fn get_tag_name(&self, tag: u32, callback: Box<dyn FnOnce(Option<String>)>) {
            callback(self.names.get(&tag).cloned().flatten());
        }

        fn get_tag_type(&self, tag: u32, callback: Box<dyn FnOnce(i32)>) {
            callback(self.types.get(&tag).copied().unwrap_or(-1));
        }
    }

    fn fake(count: i32, tags: &[u32]) -> FakeVendorTagOps {
        FakeVendorTagOps {
            count,
            tags: tags.to_vec(),
            sections: HashMap::from([
                (SCALER_FORMATS, Some("android.scaler".to_string())),
                (SYNC_MAX_LATENCY, Some("android.sync".to_string())),
            ]),
            names: HashMap::from([
                (SCALER_FORMATS, Some("availableFormats".to_string())),
                (SYNC_MAX_LATENCY, Some("maxLatency".to_string())),
            ]),
            types: HashMap::from([(SCALER_FORMATS, 1), (SYNC_MAX_LATENCY, 0)]),
        }
    }

    /// Connects a delegate to a fake, and runs the queue until it is idle.
    fn run_initialization(
        fake: FakeVendorTagOps,
    ) -> (TaskQueue, VendorTagOpsDelegate, Receiver<dyn VendorTagOps>) {
        let queue = TaskQueue::default();
        let delegate = VendorTagOpsDelegate::new(queue.clone());
        let receiver_end = delegate.make_receiver();
        let target: Rc<dyn VendorTagOps> = Rc::new(fake);
        let receiver = receiver_end.bind(target);
        delegate.initialize();
        queue.run_until_idle();
        (queue, delegate, receiver)
    }

    #[test]
    fn reads_tags_and_finds_them_by_name() {
        let (_queue, delegate, _receiver) =
            run_initialization(fake(2, &[SCALER_FORMATS, SYNC_MAX_LATENCY]));
        let info = delegate.get_info_by_name("android.scaler.availableFormats");
        assert_eq!(
            info,
            Some(VendorTagInfo {
                tag: CameraMetadataTag::from_i32(SCALER_FORMATS as i32),
                section_name: "android.scaler".to_string(),
                tag_name: "availableFormats".to_string(),
                r#type: Some(EntryType::TYPE_INT32),
            })
        );
        assert!(delegate
            .get_info_by_name("android.sync.maxLatency")
            .is_some());
        assert!(delegate.get_info_by_name("android.sync").is_none());
        assert!(delegate
            .get_info_by_tag(CameraMetadataTag::ANDROID_SCALER_AVAILABLE_FORMATS)
            .is_none());
    }

    #[test]
    fn no_tags_finishes_at_once() {
        let (_queue, delegate, _receiver) = run_initialization(fake(0, &[]));
        assert!(delegate.state.borrow().initialized);
        assert!(!delegate.state.borrow().is_initializing);
        assert!(delegate
            .get_info_by_name("android.scaler.availableFormats")
            .is_none());
    }

    #[test]
    fn failed_tag_count_finishes_without_tags() {
        let (_queue, delegate, _receiver) = run_initialization(fake(-1, &[SCALER_FORMATS]));
        assert!(delegate.state.borrow().initialized);
        assert!(delegate
            .get_info_by_name("android.scaler.availableFormats")
            .is_none());
    }

    #[test]
    fn failed_section_name_drops_only_that_tag() {
        let mut ops = fake(2, &[SCALER_FORMATS, SYNC_MAX_LATENCY]);
        ops.sections.insert(SYNC_MAX_LATENCY, None);
        let (_queue, delegate, _receiver) = run_initialization(ops);
        assert!(delegate
            .get_info_by_name("android.scaler.availableFormats")
            .is_some());
        assert!(delegate
            .get_info_by_name("android.sync.maxLatency")
            .is_none());
        assert!(delegate.state.borrow().pending_info.is_empty());
    }

    #[test]
    fn unknown_tag_number_has_no_tag() {
        let vendor_tag = 0x8000_0001_u32;
        let mut ops = fake(1, &[vendor_tag]);
        ops.sections.insert(vendor_tag, Some("vendor".to_string()));
        ops.names.insert(vendor_tag, Some("flag".to_string()));
        ops.types.insert(vendor_tag, 99);
        let (_queue, delegate, _receiver) = run_initialization(ops);
        let info = delegate.get_info_by_name("vendor.flag");
        assert_eq!(info.map(|i| (i.tag, i.r#type)), Some((None, None)));
    }

    #[test]
    fn lookup_before_initialize_finds_nothing() {
        let queue = TaskQueue::default();
        let delegate = VendorTagOpsDelegate::new(queue);
        assert!(delegate
            .get_info_by_name("android.scaler.availableFormats")
            .is_none());
    }

    #[test]
    fn reset_clears_the_results() {
        let (_queue, delegate, _receiver) = run_initialization(fake(1, &[SYNC_MAX_LATENCY]));
        assert!(delegate
            .get_info_by_name("android.sync.maxLatency")
            .is_some());
        delegate.reset();
        assert!(delegate
            .get_info_by_name("android.sync.maxLatency")
            .is_none());
        assert!(!delegate.state.borrow().initialized);
    }
}
