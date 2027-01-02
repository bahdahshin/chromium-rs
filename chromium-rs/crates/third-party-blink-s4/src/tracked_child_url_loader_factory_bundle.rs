// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/platform/tracked_child_url_loader_factory_bundle.h`
//! and `third_party/blink/renderer/platform/loader/tracked_child_url_loader_factory_bundle.cc`.
//!
//! One [`HostChildURLLoaderFactoryBundle`] holds the factories of a frame. Each
//! [`TrackedChildURLLoaderFactoryBundle`] made from it is an observer of the host:
//! when the host is updated, it posts the new factories to every tracked bundle,
//! and a tracked bundle removes itself from the host when it is dropped.
//!
//! Differences from the C++:
//! - Each bundle runs on one [`TaskQueue`], which the constructors take. The C++
//!   posts to `SequencedTaskRunner`s of the main thread and of the worker, and
//!   those are the same queue here when the bundles are on one thread. Every
//!   post is a task of that queue, in the order of the C++ posts.
//! - The C++ `AddObserverOnMainThread` is skipped when the sequence has no
//!   current task runner. This port always has the queue, so it always posts.
//! - The `ObserverKey` of a tracked bundle is the address of its weak reference,
//!   as the C++ key is the address of the object. It is used only as a key.
//! - The observers are kept in a `BTreeMap`, so the updates go out in the order
//!   of their keys. The C++ `unordered_map` has no order.
//! - The `DCHECK(IsMainThread())` checks are not made, since the port has no
//!   thread identity.
//! - `UpdateThisAndAllClones` clones the factories of the partial bundle for each
//!   tracked bundle and once more for the host. The C++ moves them into the host
//!   with `PassInterface()`. `URLLoaderFactoryBundle` of `third-party-blink-s3`
//!   has no pass-through, so each factory of the host gets one extra `Clone`
//!   call, and the partial's own pipes are dropped.
//! - The partial bundle is a base `URLLoaderFactoryBundle` on the queue of the
//!   host. The C++ partial is a default-constructed `ChildURLLoaderFactoryBundle`
//!   with no task runner.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::time::Instant;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use third_party_blink_s3::url_loader_factory_bundle::{
    PendingURLLoaderFactoryBundle as BasePending, URLLoaderFactoryBundle,
};
use url_s3::origin::Origin;

use crate::child_url_loader_factory_bundle::{
    record_clone_time, ChildPendingURLLoaderFactoryBundle, ChildURLLoaderFactoryBundle,
    FetchKeepAliveMetrics, FetchLaterLoader, PendingFetchLaterFactory, TransferrableUrlLoader,
};

/// The key of a tracked bundle in the observer list of its host. It is the
/// address of the tracked bundle, as in C++.
pub type ObserverKey = usize;

/// `HostPtrAndTaskRunner`: a weak reference to the host, and the queue to post
/// to it on.
pub type HostPtrAndTaskRunner<L> = (Weak<HostChildURLLoaderFactoryBundle<L>>, TaskQueue);

/// `HostChildURLLoaderFactoryBundle::ObserverPtrAndTaskRunner`: a weak reference
/// to a tracked bundle, and the queue to post to it on.
pub type ObserverPtrAndTaskRunner<L> = (Weak<TrackedChildURLLoaderFactoryBundle<L>>, TaskQueue);

/// `TrackedChildPendingURLLoaderFactoryBundle`: the state of a tracked bundle
/// that can move to another thread, as pending pipes and the host.
pub struct TrackedChildPendingURLLoaderFactoryBundle<L: 'static = ()> {
    child: ChildPendingURLLoaderFactoryBundle<L>,
    main_thread_host_bundle: Option<HostPtrAndTaskRunner<L>>,
}

impl<L: 'static> Default for TrackedChildPendingURLLoaderFactoryBundle<L> {
    /// `TrackedChildPendingURLLoaderFactoryBundle()`: no host.
    fn default() -> Self {
        Self {
            child: ChildPendingURLLoaderFactoryBundle::default(),
            main_thread_host_bundle: None,
        }
    }
}

impl<L: 'static> TrackedChildPendingURLLoaderFactoryBundle<L> {
    /// The constructor with the child pending bundle and the host.
    pub fn new(
        child: ChildPendingURLLoaderFactoryBundle<L>,
        main_thread_host_bundle: Option<HostPtrAndTaskRunner<L>>,
    ) -> Self {
        Self {
            child,
            main_thread_host_bundle,
        }
    }

    /// The child pending bundle.
    pub fn child(&mut self) -> &mut ChildPendingURLLoaderFactoryBundle<L> {
        &mut self.child
    }

    /// `main_thread_host_bundle()`.
    pub fn main_thread_host_bundle(&mut self) -> &mut Option<HostPtrAndTaskRunner<L>> {
        &mut self.main_thread_host_bundle
    }

    /// `IsTrackedChildPendingURLLoaderFactoryBundle()`: true for this class.
    pub fn is_tracked_child_pending_url_loader_factory_bundle(&self) -> bool {
        true
    }
}

/// `TrackedChildURLLoaderFactoryBundle`: a child bundle that is an observer of its
/// host. It is always held in an `Rc`, and the host holds it weakly.
pub struct TrackedChildURLLoaderFactoryBundle<L: 'static = ()> {
    queue: TaskQueue,
    child: RefCell<ChildURLLoaderFactoryBundle<L>>,
    main_thread_host_bundle: HostPtrAndTaskRunner<L>,
    self_weak: Weak<Self>,
}

impl<L: 'static> TrackedChildURLLoaderFactoryBundle<L> {
    /// `TrackedChildURLLoaderFactoryBundle(std::unique_ptr<TrackedChildPendingURLLoaderFactoryBundle>)`.
    /// Posts to the host that this bundle starts tracking.
    ///
    /// # Panics
    ///
    /// Panics if `pending` has no host bundle. The C++ DCHECK says the same.
    pub fn new(
        queue: TaskQueue,
        mut pending: TrackedChildPendingURLLoaderFactoryBundle<L>,
    ) -> Rc<Self> {
        let Some(host) = pending.main_thread_host_bundle.take() else {
            panic!("DCHECK failed: the pending tracked bundle has no host bundle");
        };
        Rc::new_cyclic(|weak| {
            let mut child = ChildURLLoaderFactoryBundle::new(queue.clone());
            child.update(&mut pending.child);
            let this = Self {
                queue,
                child: RefCell::new(child),
                main_thread_host_bundle: host,
                self_weak: weak.clone(),
            };
            this.add_observer_on_main_thread();
            this
        })
    }

    /// The key of this bundle in the observer list of its host.
    fn observer_key(&self) -> ObserverKey {
        self.self_weak.as_ptr() as ObserverKey
    }

    /// `AddObserverOnMainThread()`: posts `AddObserver` to the host.
    fn add_observer_on_main_thread(&self) {
        let (host, host_queue) = &self.main_thread_host_bundle;
        let key = self.observer_key();
        let observer: ObserverPtrAndTaskRunner<L> = (self.self_weak.clone(), self.queue.clone());
        let host = host.clone();
        host_queue.post(move || {
            if let Some(host) = host.upgrade() {
                host.add_observer(key, observer);
            }
        });
    }

    /// `RemoveObserverOnMainThread()`: posts `RemoveObserver` to the host.
    fn remove_observer_on_main_thread(&self) {
        let (host, host_queue) = &self.main_thread_host_bundle;
        let key = self.observer_key();
        let host = host.clone();
        host_queue.post(move || {
            if let Some(host) = host.upgrade() {
                host.remove_observer(key);
            }
        });
    }

    /// `OnUpdate()`: the host sent new factories. They are bound on this bundle's
    /// queue, in the same order as the host updated them.
    fn on_update(&self, mut pending: ChildPendingURLLoaderFactoryBundle<L>) {
        self.child.borrow_mut().update(&mut pending);
    }

    /// `CreateFactory()` of the pending bundle: the tracked bundle of the same
    /// factories, which starts tracking on `queue`.
    pub fn create_factory(
        queue: TaskQueue,
        pending: TrackedChildPendingURLLoaderFactoryBundle<L>,
    ) -> Rc<Self> {
        Self::new(queue, pending)
    }

    /// `HasBoundDefaultFactory()` of the base bundle.
    pub fn has_bound_default_factory(&self) -> bool {
        self.child.borrow().has_bound_default_factory()
    }

    /// `IsHostChildURLLoaderFactoryBundle()`: false for this class.
    pub fn is_host_child_url_loader_factory_bundle(&self) -> bool {
        false
    }

    /// `CreateLoaderAndStart()`, as in [`ChildURLLoaderFactoryBundle`].
    ///
    /// # Panics
    ///
    /// Panics if the request is a prefetch with `keepalive`. See
    /// [`ChildURLLoaderFactoryBundle::create_loader_and_start`].
    #[allow(clippy::too_many_arguments)]
    pub fn create_loader_and_start(
        &self,
        features: &FeatureList,
        metrics: &dyn FetchKeepAliveMetrics,
        loader: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        isolated_world_origin: Option<&Origin>,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        self.child.borrow_mut().create_loader_and_start(
            features,
            metrics,
            loader,
            request_id,
            options,
            request,
            isolated_world_origin,
            client,
            traffic_annotation,
        );
    }

    /// `UpdateSubresourceOverrides()`, as in [`ChildURLLoaderFactoryBundle`].
    pub fn update_subresource_overrides(&self, overrides: &mut Vec<TransferrableUrlLoader>) {
        self.child
            .borrow_mut()
            .update_subresource_overrides(overrides);
    }

    /// `CreateFetchLaterLoader()`, as in [`ChildURLLoaderFactoryBundle`].
    pub fn create_fetch_later_loader(
        &self,
        loader: PendingReceiver<dyn FetchLaterLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        self.child.borrow().create_fetch_later_loader(
            loader,
            request_id,
            options,
            request,
            traffic_annotation,
        );
    }

    /// `SetFetchLaterLoaderFactory()`, as in [`ChildURLLoaderFactoryBundle`].
    pub fn set_fetch_later_loader_factory(&self, factory: PendingFetchLaterFactory) {
        self.child
            .borrow_mut()
            .set_fetch_later_loader_factory(factory);
    }
}

impl<L: Clone + 'static> TrackedChildURLLoaderFactoryBundle<L> {
    /// `Clone()`: a pending tracked bundle of the same factories and the same host.
    /// The clone time is recorded in `histograms`.
    pub fn clone_pending(
        &self,
        histograms: &Histograms,
    ) -> TrackedChildPendingURLLoaderFactoryBundle<L> {
        let child = self.child.borrow().clone_pending(histograms);
        TrackedChildPendingURLLoaderFactoryBundle::new(
            child,
            Some((
                self.main_thread_host_bundle.0.clone(),
                self.main_thread_host_bundle.1.clone(),
            )),
        )
    }
}

impl<L: 'static> Drop for TrackedChildURLLoaderFactoryBundle<L> {
    /// `~TrackedChildURLLoaderFactoryBundle()`: posts `RemoveObserver` to the host.
    fn drop(&mut self) {
        self.remove_observer_on_main_thread();
    }
}

/// `HostChildURLLoaderFactoryBundle`: the factories of a frame, which are on the
/// main thread, and the observers that track them.
pub struct HostChildURLLoaderFactoryBundle<L: 'static = ()> {
    child: RefCell<ChildURLLoaderFactoryBundle<L>>,
    observer_list: RefCell<BTreeMap<ObserverKey, ObserverPtrAndTaskRunner<L>>>,
    task_runner: TaskQueue,
    self_weak: Weak<Self>,
}

impl<L: 'static> HostChildURLLoaderFactoryBundle<L> {
    /// `HostChildURLLoaderFactoryBundle(scoped_refptr<SequencedTaskRunner>)`.
    pub fn new(task_runner: TaskQueue) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            child: RefCell::new(ChildURLLoaderFactoryBundle::new(task_runner.clone())),
            observer_list: RefCell::new(BTreeMap::new()),
            task_runner,
            self_weak: weak.clone(),
        })
    }

    /// `IsHostChildURLLoaderFactoryBundle()`: true for this class.
    pub fn is_host_child_url_loader_factory_bundle(&self) -> bool {
        true
    }

    /// `AddObserver()`: a tracked bundle starts to get the updates.
    fn add_observer(&self, observer: ObserverKey, observer_info: ObserverPtrAndTaskRunner<L>) {
        self.observer_list
            .borrow_mut()
            .insert(observer, observer_info);
    }

    /// `RemoveObserver()`: a tracked bundle stops getting the updates.
    fn remove_observer(&self, observer: ObserverKey) {
        self.observer_list.borrow_mut().remove(&observer);
    }

    /// `HasBoundDefaultFactory()` of the child bundle.
    pub fn has_bound_default_factory(&self) -> bool {
        self.child.borrow().has_bound_default_factory()
    }

    /// `UpdateSubresourceOverrides()`, as in [`ChildURLLoaderFactoryBundle`].
    pub fn update_subresource_overrides(&self, overrides: &mut Vec<TransferrableUrlLoader>) {
        self.child
            .borrow_mut()
            .update_subresource_overrides(overrides);
    }
}

impl<L: Clone + 'static> HostChildURLLoaderFactoryBundle<L> {
    /// `Clone()`: a pending tracked bundle of the same factories, whose host is
    /// this bundle. The clone time is recorded in `histograms`.
    pub fn clone_pending(
        &self,
        histograms: &Histograms,
    ) -> TrackedChildPendingURLLoaderFactoryBundle<L> {
        let child = self.child.borrow().clone_pending(histograms);
        TrackedChildPendingURLLoaderFactoryBundle::new(
            child,
            Some((self.self_weak.clone(), self.task_runner.clone())),
        )
    }

    /// `UpdateThisAndAllClones()`: updates this bundle with `pending`, and posts
    /// the same factories to every tracked bundle. The tracked bundles are
    /// posted to first, in key order, then this bundle is updated.
    pub fn update_this_and_all_clones(&self, mut pending: BasePending<L>, histograms: &Histograms) {
        // A partial bundle holds only the updated factories, as in the C++.
        let mut partial = URLLoaderFactoryBundle::<L>::new(self.task_runner.clone());
        partial.update(&mut pending);
        for (observer, observer_queue) in self.observer_list.borrow().values() {
            let observer = observer.clone();
            let start = Instant::now();
            let update = ChildPendingURLLoaderFactoryBundle::from_base(partial.clone_pending());
            record_clone_time(histograms, start);
            observer_queue.post(move || {
                if let Some(observer) = observer.upgrade() {
                    observer.on_update(update);
                }
            });
        }
        let mut update = ChildPendingURLLoaderFactoryBundle::from_base(partial.clone_pending());
        self.child.borrow_mut().update(&mut update);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::child_url_loader_factory_bundle::CLONE_TIME_HISTOGRAM;
    use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
    use third_party_blink_s3::url_loader_factory_bundle::{OriginMap, SchemeMap};

    /// A host update reaches every tracked bundle, and a dropped tracked bundle
    /// is removed from the host's observers.
    #[test]
    fn host_update_reaches_tracked_bundles_until_they_are_dropped() {
        let queue = TaskQueue::default();
        let host = HostChildURLLoaderFactoryBundle::<()>::new(queue.clone());
        let histograms = Histograms::default();
        let first =
            TrackedChildURLLoaderFactoryBundle::new(queue.clone(), host.clone_pending(&histograms));
        let second =
            TrackedChildURLLoaderFactoryBundle::new(queue.clone(), host.clone_pending(&histograms));
        queue.run_until_idle();
        assert_eq!(host.observer_list.borrow().len(), 2);
        assert!(!first.has_bound_default_factory());

        let (pending, _receiver) = chromium_mojom::bindings::pipe::<dyn URLLoaderFactory>(&queue);
        host.update_this_and_all_clones(
            BasePending::new(
                Some(pending),
                SchemeMap::new(),
                OriginMap::new(),
                None,
                false,
            ),
            &histograms,
        );
        // Two clones for the tracked bundles, then one for each of the two observers.
        assert_eq!(histograms.total(CLONE_TIME_HISTOGRAM), 4);
        queue.run_until_idle();
        assert!(host.has_bound_default_factory());
        assert!(first.has_bound_default_factory());
        assert!(second.has_bound_default_factory());

        drop(first);
        queue.run_until_idle();
        assert_eq!(host.observer_list.borrow().len(), 1);
    }
}
