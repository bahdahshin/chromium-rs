// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/call_stacks/call_stack_profile_collector.{h,cc}`.
//!
//! The C++ class is bound to a Mojo receiver by `Create()`. This tree has no
//! Mojo runtime, so [`CallStackProfileCollector`] is the `Collect()` side only.
//! The caller owns the receiver binding.

use crate::call_stacks::call_stack_profile_metrics_provider::ProfileStore;
use crate::self_owned::make_self_owned;
use chromium_base::time::TimeTicks;
use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::components::metrics::public::mojom::call_stack_profile_collector::{
    CallStackProfileCollector as CallStackProfileCollectorMojom, SampledProfile,
};
use chromium_mojom::components::metrics::public::mojom::profile_params::TriggerEvent;
use std::rc::Rc;
use std::sync::Arc;

/// Receives serialized profiles from a child process and passes them to the
/// metrics provider.
pub struct CallStackProfileCollector {
    store: Arc<ProfileStore>,
}

impl CallStackProfileCollector {
    /// `CallStackProfileCollector::Create`: serves a collector on `receiver`
    /// until the child end is dropped. The profiles go to `store`.
    pub fn create(
        receiver: PendingReceiver<dyn CallStackProfileCollectorMojom>,
        store: Arc<ProfileStore>,
    ) {
        let target: Rc<dyn CallStackProfileCollectorMojom> = Rc::new(Self::new(store));
        make_self_owned(receiver, target);
    }

    /// `CallStackProfileCollector::CallStackProfileCollector()`. The profiles
    /// are stored in `store`, which is the C++ `CallStackProfileMetricsProvider`
    /// state.
    pub fn new(store: Arc<ProfileStore>) -> Self {
        Self { store }
    }
}

impl CallStackProfileCollectorMojom for CallStackProfileCollector {
    /// `CallStackProfileCollector::Collect`. The profile comes from an untrusted
    /// child process. The heap and refset trigger events mark the profile as a
    /// heap profile.
    fn collect(
        &self,
        start_timestamp: TimeTicks,
        trigger_event: TriggerEvent,
        profile: SampledProfile,
    ) {
        let is_heap_profile = matches!(
            trigger_event,
            TriggerEvent::kPeriodicHeapCollection
                | TriggerEvent::kPeriodicHeapChurnCollection
                | TriggerEvent::kPeriodicRefsetCollection
        );
        self.store
            .receive_serialized_profile(start_timestamp, is_heap_profile, profile);
    }
}
