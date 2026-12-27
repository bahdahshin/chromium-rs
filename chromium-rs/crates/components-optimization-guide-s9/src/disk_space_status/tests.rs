// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::observers::{CallbackList, Subscription};
use chromium_base::time::{TestClock, TimeDelta};

use super::*;
use crate::byte_size::{gib, mib, ByteSize};
use crate::manifest_asset_manager_delegate::{
    DiskSpaceCheckPriorityReasons, FreeDiskSpaceCallback, ManifestMonitorDelegate,
};
use crate::manifest_provider::{ManifestProvider, ReadyCallback};

/// `FakeManifestMonitorDelegate`: holds the free-space callbacks until the
/// test resolves them.
#[derive(Default)]
struct FakeManifestMonitorDelegate {
    pending_callbacks: RefCell<Vec<FreeDiskSpaceCallback>>,
    priority: DiskSpaceCheckPriorityReasons,
}

impl FakeManifestMonitorDelegate {
    fn pending_count(&self) -> usize {
        self.pending_callbacks.borrow().len()
    }

    fn resolve_next(&self, free_space: Option<ByteSize>) {
        let callback = self.pending_callbacks.borrow_mut().remove(0);
        callback(free_space);
    }
}

impl ManifestProvider for FakeManifestMonitorDelegate {
    fn listen_for_manifest_ready(&self, _on_ready: ReadyCallback) -> Subscription {
        CallbackList::<()>::default().add(|_| {})
    }
}

impl ManifestMonitorDelegate for FakeManifestMonitorDelegate {
    fn get_free_disk_space(&self, callback: FreeDiskSpaceCallback) {
        self.pending_callbacks.borrow_mut().push(callback);
    }

    fn get_staging_free_disk_space(&self, callback: FreeDiskSpaceCallback) {
        callback(None);
    }

    fn disk_space_priority_reasons(&self) -> &DiskSpaceCheckPriorityReasons {
        &self.priority
    }
}

#[test]
fn evaluates_deduplicates_and_expires_after_ttl() {
    let clock = TestClock::default();
    let delegate = FakeManifestMonitorDelegate::default();
    let events: Rc<RefCell<Vec<String>>> = Rc::default();
    let refreshed_events = Rc::clone(&events);
    let status = DiskSpaceStatus::new(
        &delegate,
        Some(Rc::new(move || {
            refreshed_events.borrow_mut().push("refreshed".to_owned());
        })),
        Rc::new(clock.clone()),
    );
    assert!(!status.is_fresh());
    assert!(!status.is_evaluation_pending());
    assert!(!status.is_sufficient_for_on_demand_install());
    assert_eq!(status.free_space(), None);
    {
        let snapshot = status.get_snapshot();
        assert!(!snapshot.is_fresh);
        assert_eq!(snapshot.free_space, None);
        assert!(!snapshot.has_at_least(DISK_SPACE_REQUIRED_FOR_ON_DEVICE_MODEL_INSTALL));
    }

    let cb1_events = Rc::clone(&events);
    status.ensure_evaluated(Some(Box::new(move || {
        cb1_events.borrow_mut().push("cb1".to_owned());
    })));
    assert!(status.is_evaluation_pending());
    let cb2_events = Rc::clone(&events);
    status.ensure_evaluated(Some(Box::new(move || {
        cb2_events.borrow_mut().push("cb2".to_owned());
    })));
    // Concurrent ensure_evaluated() calls are deduplicated into one delegate call.
    assert_eq!(delegate.pending_count(), 1);
    assert!(events.borrow().is_empty());

    delegate.resolve_next(Some(gib(25)));
    assert!(status.is_fresh());
    assert!(!status.is_evaluation_pending());
    assert!(status.is_sufficient_for_on_demand_install());
    assert_eq!(status.free_space(), Some(gib(25)));
    {
        let snapshot = status.get_snapshot();
        assert!(snapshot.is_fresh);
        assert_eq!(snapshot.free_space, Some(gib(25)));
        assert!(snapshot.has_at_least(DISK_SPACE_REQUIRED_FOR_ON_DEVICE_MODEL_INSTALL));
        assert!(snapshot.has_at_least(gib(25)));
        assert!(!snapshot.has_at_least(gib(25) + ByteSize::new(1)));
    }
    assert_eq!(
        *events.borrow(),
        vec!["refreshed".to_owned(), "cb1".to_owned(), "cb2".to_owned()]
    );

    // While fresh (< 10s), ensure_evaluated() runs immediately without
    // querying the delegate.
    events.borrow_mut().clear();
    let immediate_ran = Rc::new(Cell::new(false));
    let immediate_flag = Rc::clone(&immediate_ran);
    status.ensure_evaluated(Some(Box::new(move || immediate_flag.set(true))));
    assert!(immediate_ran.get());
    assert_eq!(delegate.pending_count(), 0);

    // After the 10s freshness TTL expires, ensure_evaluated() queries again;
    // even a `None` result is treated as fresh for the next 10s window.
    clock.advance(TimeDelta::from_secs(11));
    assert!(!status.is_fresh());
    {
        let snapshot = status.get_snapshot();
        assert!(!snapshot.is_fresh);
        assert_eq!(snapshot.free_space, Some(gib(25)));
        assert!(snapshot.has_at_least(DISK_SPACE_REQUIRED_FOR_ON_DEVICE_MODEL_INSTALL));
    }

    let nullopt_ran = Rc::new(Cell::new(false));
    let nullopt_flag = Rc::clone(&nullopt_ran);
    status.ensure_evaluated(Some(Box::new(move || nullopt_flag.set(true))));
    assert_eq!(delegate.pending_count(), 1);
    delegate.resolve_next(None);
    assert!(nullopt_ran.get());
    assert!(status.is_fresh());
    assert!(!status.is_sufficient_for_on_demand_install());
    assert_eq!(status.free_space(), None);
    {
        let snapshot = status.get_snapshot();
        assert!(snapshot.is_fresh);
        assert_eq!(snapshot.free_space, None);
        assert!(!snapshot.has_at_least(ByteSize::new(0)));
    }
}

#[test]
fn caches_build_disk_space_check_disabled() {
    let mut features = FeatureList::default();
    features.set_enabled(&ON_DEVICE_MODEL_CACHES_DISK_SPACE_CHECK, false);
    assert!(
        !is_free_disk_space_too_low_for_on_device_model_caches_build(&features, ByteSize::new(0))
    );
}

#[test]
fn caches_build_disk_space_check_custom_param() {
    let mut features = FeatureList::default();
    features.set_enabled(&ON_DEVICE_MODEL_CACHES_DISK_SPACE_CHECK, true);
    features.set_param(
        &ON_DEVICE_MODEL_CACHES_DISK_SPACE_CHECK,
        "free_space_mb_required_to_build_caches",
        "2048",
    );
    assert!(is_free_disk_space_too_low_for_on_device_model_caches_build(
        &features,
        mib(2048)
    ));
    assert!(
        !is_free_disk_space_too_low_for_on_device_model_caches_build(
            &features,
            mib(2048) + ByteSize::new(1)
        )
    );
}

#[test]
fn caches_build_disk_space_check_default_is_ten_gib() {
    let features = FeatureList::default();
    assert!(is_free_disk_space_too_low_for_on_device_model_caches_build(
        &features,
        gib(10)
    ));
    assert!(
        !is_free_disk_space_too_low_for_on_device_model_caches_build(
            &features,
            gib(10) + ByteSize::new(1)
        )
    );
}

#[test]
fn snapshot_equality() {
    let a = Snapshot {
        is_fresh: true,
        free_space: Some(gib(20)),
    };
    let b = Snapshot {
        is_fresh: true,
        free_space: Some(gib(20)),
    };
    let c = Snapshot {
        is_fresh: false,
        free_space: Some(gib(20)),
    };
    let d = Snapshot {
        is_fresh: true,
        free_space: Some(gib(10)),
    };
    let e = Snapshot {
        is_fresh: true,
        free_space: None,
    };
    assert_eq!(a, b);
    assert_ne!(a, c);
    assert_ne!(a, d);
    assert_ne!(a, e);
}

/// `SyncDelegate`: runs the callback before `get_free_disk_space` returns.
struct SyncDelegate {
    priority: DiskSpaceCheckPriorityReasons,
}

impl ManifestProvider for SyncDelegate {
    fn listen_for_manifest_ready(&self, _on_ready: ReadyCallback) -> Subscription {
        CallbackList::<()>::default().add(|_| {})
    }
}

impl ManifestMonitorDelegate for SyncDelegate {
    fn get_free_disk_space(&self, callback: FreeDiskSpaceCallback) {
        callback(Some(gib(25)));
    }

    fn get_staging_free_disk_space(&self, callback: FreeDiskSpaceCallback) {
        callback(None);
    }

    fn disk_space_priority_reasons(&self) -> &DiskSpaceCheckPriorityReasons {
        &self.priority
    }
}

#[test]
#[should_panic(expected = "must invoke its callback asynchronously")]
fn synchronous_delegate_crashes() {
    let delegate = SyncDelegate {
        priority: DiskSpaceCheckPriorityReasons::default(),
    };
    let status = DiskSpaceStatus::new(&delegate, None, Rc::new(TestClock::default()));
    status.ensure_evaluated(None);
}
