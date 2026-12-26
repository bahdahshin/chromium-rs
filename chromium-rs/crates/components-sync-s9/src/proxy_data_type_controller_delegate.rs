// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/proxy_data_type_controller_delegate.h` and `.cc`.
//!
//! The C++ proxy posts each call to the sequence of the model (the backend)
//! and posts each callback back to the sequence that made the call. Here both
//! sequences are [`TaskQueue`]s of the same thread, because the delegates hold
//! `Rc`s and can not cross threads. The caller passes the queue of its own
//! thread as `ui_task_runner`, which is the "current default" that the C++
//! `BindPostTaskToCurrentDefault` uses.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
use components_sync_s1::model::type_entities_count::TypeEntitiesCount;
use components_sync_s2::model::data_type_activation_request::DataTypeActivationRequest;
use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;
use components_sync_s2::model::model_error::ModelError;
use components_sync_s7::engine::data_type_activation_response::DataTypeActivationResponse;

use crate::data_type_controller::{AllNodesCallback, Delegate, DelegateRef};

/// `ProxyDataTypeControllerDelegate::DelegateProvider`. It runs lazily on the
/// model task runner, and returns the delegate of the data type.
pub type DelegateProvider<P> = Rc<dyn Fn() -> Weak<RefCell<Delegate<P>>>>;

/// A call that runs on the model task runner with the delegate.
type ModelTask<P> = Box<dyn FnOnce(DelegateRef<P>)>;

/// `ProxyDataTypeControllerDelegate`: a delegate that forwards the calls to a
/// delegate that lives on the model task runner.
pub struct ProxyDataTypeControllerDelegate<P> {
    /// The queue of the caller, where the callbacks run.
    ui_task_runner: TaskQueue,
    /// The model task runner, where the delegate runs.
    task_runner: TaskQueue,
    delegate_provider: DelegateProvider<P>,
}

/// `BindPostTaskToCurrentDefault` of a one-argument callback: the call is
/// posted to `queue`.
fn post_to_queue<A: 'static>(queue: TaskQueue, callback: Box<dyn FnOnce(A)>) -> Box<dyn FnOnce(A)> {
    Box::new(move |arg: A| {
        let _ = queue.post(move || callback(arg));
    })
}

/// `BindPostTaskToCurrentDefault` of an error handler.
fn post_error_handler(
    queue: TaskQueue,
    handler: Rc<dyn Fn(&ModelError)>,
) -> Rc<dyn Fn(&ModelError)> {
    Rc::new(move |error: &ModelError| {
        let error = error.clone();
        let handler = handler.clone();
        let _ = queue.post(move || handler(&error));
    })
}

/// `RunModelTask`: runs `task` with the delegate, if the provider has one.
fn run_model_task<P: 'static>(delegate_provider: &DelegateProvider<P>, task: ModelTask<P>) {
    if let Some(delegate) = delegate_provider().upgrade() {
        task(delegate);
    }
}

impl<P: 'static> ProxyDataTypeControllerDelegate<P> {
    /// `ProxyDataTypeControllerDelegate::ProxyDataTypeControllerDelegate`.
    /// `delegate_provider` runs lazily and in `task_runner`.
    pub fn new(
        ui_task_runner: TaskQueue,
        task_runner: TaskQueue,
        delegate_provider: DelegateProvider<P>,
    ) -> Self {
        Self {
            ui_task_runner,
            task_runner,
            delegate_provider,
        }
    }

    /// `PostTask`: runs `task` with the delegate, on the model task runner.
    fn post_task(&self, task: ModelTask<P>) {
        let delegate_provider = self.delegate_provider.clone();
        let _ = self
            .task_runner
            .post(move || run_model_task(&delegate_provider, task));
    }

    /// The queue of the caller, where the callbacks are posted.
    fn ui(&self) -> TaskQueue {
        self.ui_task_runner.clone()
    }
}

impl<P: 'static> DataTypeControllerDelegate for ProxyDataTypeControllerDelegate<P> {
    type ActivationResponse = DataTypeActivationResponse<P>;

    /// `ProxyDataTypeControllerDelegate::OnSyncStarting`.
    fn on_sync_starting(
        &mut self,
        request: &DataTypeActivationRequest,
        callback: Box<dyn FnOnce(Box<DataTypeActivationResponse<P>>)>,
    ) {
        let mut proxy_request: DataTypeActivationRequest = request.clone();
        proxy_request.error_handler = request
            .error_handler
            .clone()
            .map(|handler| post_error_handler(self.ui(), handler));
        // The attachment uploader is not wrapped in a proxy that posts tasks across
        // sequences yet. Until then it is not passed on,
        // which is the NOTIMPLEMENTED() of the C++.
        if request.attachment_uploader.is_some() {
            proxy_request.attachment_uploader = None;
        }
        let callback = post_to_queue(self.ui(), callback);
        self.post_task(Box::new(move |delegate: DelegateRef<P>| {
            delegate
                .borrow_mut()
                .on_sync_starting(&proxy_request, callback);
        }));
    }

    /// `ProxyDataTypeControllerDelegate::OnSyncStopping`.
    fn on_sync_stopping(&mut self, metadata_fate: SyncStopMetadataFate) {
        self.post_task(Box::new(move |delegate: DelegateRef<P>| {
            delegate.borrow_mut().on_sync_stopping(metadata_fate);
        }));
    }

    /// `ProxyDataTypeControllerDelegate::GetUnsyncedDataCount`.
    fn get_unsynced_data_count(&mut self, callback: Box<dyn FnOnce(usize)>) {
        let callback = post_to_queue(self.ui(), callback);
        self.post_task(Box::new(move |delegate: DelegateRef<P>| {
            delegate.borrow_mut().get_unsynced_data_count(callback);
        }));
    }

    /// `ProxyDataTypeControllerDelegate::GetAllNodesForDebugging`.
    fn get_all_nodes_for_debugging(
        &mut self,
        callback: Box<dyn FnOnce(chromium_base::value::List)>,
    ) {
        let callback: AllNodesCallback = post_to_queue(self.ui(), callback);
        self.post_task(Box::new(move |delegate: DelegateRef<P>| {
            delegate.borrow_mut().get_all_nodes_for_debugging(callback);
        }));
    }

    /// `ProxyDataTypeControllerDelegate::GetTypeEntitiesCountForDebugging`. The
    /// count is copied, since it is posted to the caller's queue.
    fn get_type_entities_count_for_debugging(&self, callback: Box<dyn FnOnce(&TypeEntitiesCount)>) {
        let ui = self.ui();
        let callback: Box<dyn FnOnce(TypeEntitiesCount)> =
            Box::new(move |count: TypeEntitiesCount| callback(&count));
        let callback = post_to_queue(ui, callback);
        self.post_task(Box::new(move |delegate: DelegateRef<P>| {
            delegate
                .borrow()
                .get_type_entities_count_for_debugging(Box::new(
                    move |count: &TypeEntitiesCount| {
                        callback(*count);
                    },
                ));
        }));
    }

    /// `ProxyDataTypeControllerDelegate::RecordMemoryUsageAndCountsHistograms`.
    fn record_memory_usage_and_counts_histograms(&mut self) {
        self.post_task(Box::new(move |delegate: DelegateRef<P>| {
            delegate
                .borrow_mut()
                .record_memory_usage_and_counts_histograms();
        }));
    }

    /// `ProxyDataTypeControllerDelegate::ClearMetadataIfStopped`.
    fn clear_metadata_if_stopped(&mut self) {
        self.post_task(Box::new(move |delegate: DelegateRef<P>| {
            delegate.borrow_mut().clear_metadata_if_stopped();
        }));
    }

    /// `ProxyDataTypeControllerDelegate::ReportBridgeErrorForTest`.
    fn report_bridge_error_for_test(&mut self) {
        self.post_task(Box::new(move |delegate: DelegateRef<P>| {
            delegate.borrow_mut().report_bridge_error_for_test();
        }));
    }
}
