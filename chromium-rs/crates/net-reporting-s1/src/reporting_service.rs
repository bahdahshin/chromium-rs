// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/reporting/reporting_service.h` and `.cc`.
//!
//! `ReportingService::Create` is not ported: it builds the `ReportingContext`,
//! which is not in this crate. [`create_for_testing`] takes a context that the
//! caller built.
//!
//! The C++ `ReportingServiceImpl` posts its work as closures, which hold a
//! pointer back to the service. Here the work is a [`BacklogTask`] value that
//! the service runs itself, so there is no pointer back.

use std::cell::{Ref, RefCell};
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::time::TimeTicks;
use chromium_base::token::UnguessableToken;
use chromium_base::value::{Dict, JsonOptions, List, Value};
use net_base_s4::isolation_info::IsolationInfo;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::reporting_cache_observer::ReportingCacheObserver;
use crate::reporting_context::{ReportingBrowsingDataRemover, ReportingContext};
use crate::reporting_endpoint::{CachedReportingEndpointGroup, ReportingEndpoint};
use crate::reporting_header_parser::ReportingHeaderParser;
use crate::reporting_report::ReportingReport;
use crate::reporting_target_type::ReportingTargetType;

/// Largest Report-To header that is parsed, in bytes.
const MAX_JSON_SIZE: usize = 16 * 1024;

/// The `max_depth` that C++ passes to `JSONReader::Read`. The reader counts the
/// top level as one, so it accepts one nested container less than this.
const MAX_JSON_DEPTH: usize = 5;

/// The endpoints and groups that the store loads.
type LoadedClients = (Vec<ReportingEndpoint>, Vec<CachedReportingEndpointGroup>);

/// The external interface to the Reporting system, used by the embedder of
/// the network stack and by other parts of it.
pub trait ReportingService {
    /// The policy type of the context.
    type Policy;
    /// The context type of the service.
    type Context;

    /// Queues a report for delivery. `url` is the URL that originated the
    /// report. `reporting_source` is the source token for the document or worker
    /// that triggered it, if there is one. The `body` is taken, the other
    /// parameters are copied.
    #[allow(clippy::too_many_arguments)]
    fn queue_report(
        &mut self,
        url: &GURL,
        reporting_source: Option<UnguessableToken>,
        network_anonymization_key: &NetworkAnonymizationKey,
        user_agent: &str,
        group: &str,
        report_type: &str,
        body: Dict,
        depth: i32,
        target_type: ReportingTargetType,
    );

    /// Processes a Report-To header. `header_value` is the normalized header
    /// value, and `origin` is the origin of the URL that sent it.
    fn process_report_to_header(
        &mut self,
        origin: &Origin,
        network_anonymization_key: &NetworkAnonymizationKey,
        header_value: &str,
    );

    /// Configures the endpoints of the Reporting-Endpoints header, once the
    /// document or worker `reporting_source` has been committed.
    fn set_document_reporting_endpoints(
        &mut self,
        reporting_source: &UnguessableToken,
        origin: &Origin,
        isolation_info: &IsolationInfo,
        endpoints: BTreeMap<String, String>,
    );

    /// Sends the queued reports and removes the configuration of
    /// `reporting_source`. Called when a source is destroyed.
    fn send_reports_and_remove_source(&mut self, reporting_source: &UnguessableToken);

    /// Sends the queued reports for `reporting_source` now, and keeps its
    /// endpoint configuration.
    fn send_reports_for_source(&mut self, reporting_source: &UnguessableToken);

    /// Removes browsing data for the origins that `origin_filter` accepts.
    fn remove_browsing_data(
        &mut self,
        data_type_mask: u64,
        origin_filter: Rc<dyn Fn(&Origin) -> bool>,
    );

    /// Removes browsing data for all origins.
    fn remove_all_browsing_data(&mut self, data_type_mask: u64);

    /// Shuts the service down, so that no new headers or reports are processed.
    fn on_shutdown(&mut self);

    /// The reporting policy.
    fn get_policy(&self) -> Ref<'_, Self::Policy>;

    /// The status of the service as a value. Not implemented in the base class,
    /// which returns a null value, as in C++.
    fn status_as_value(&self) -> Value {
        Value::Null
    }

    /// Copies of all reports that are not doomed. C++ returns pointers into the
    /// cache.
    fn get_reports(&self) -> Vec<ReportingReport>;

    /// All V1 endpoints, keyed by origin.
    #[allow(clippy::mutable_key_type)]
    fn get_v1_reporting_endpoints_by_origin(&self) -> BTreeMap<Origin, Vec<ReportingEndpoint>>;

    /// Adds an observer of the reporting cache.
    fn add_reporting_cache_observer(&mut self, observer: Rc<dyn ReportingCacheObserver>);

    /// Removes an observer of the reporting cache.
    fn remove_reporting_cache_observer(&mut self, observer: &Rc<dyn ReportingCacheObserver>);

    /// The context, for tests.
    fn get_context_for_testing(&self) -> Ref<'_, Self::Context>;
}

/// Work that waits until the clients are loaded from the store.
#[allow(clippy::large_enum_variant)]
enum BacklogTask {
    SetDocumentReportingEndpoints {
        reporting_source: UnguessableToken,
        isolation_info: IsolationInfo,
        network_anonymization_key: NetworkAnonymizationKey,
        origin: Origin,
        endpoints: BTreeMap<String, String>,
    },
    SendReportsAndRemoveSource(UnguessableToken),
    SendReportsForSource(UnguessableToken),
    QueueReport {
        reporting_source: Option<UnguessableToken>,
        network_anonymization_key: NetworkAnonymizationKey,
        sanitized_url: GURL,
        user_agent: String,
        group: String,
        report_type: String,
        body: Dict,
        depth: i32,
        queued_ticks: TimeTicks,
        target_type: ReportingTargetType,
    },
    ProcessReportToHeader {
        network_anonymization_key: NetworkAnonymizationKey,
        origin: Origin,
        header_list: List,
    },
    RemoveBrowsingData {
        data_type_mask: u64,
        origin_filter: Rc<dyn Fn(&Origin) -> bool>,
    },
    RemoveAllBrowsingData(u64),
}

/// The implementation of [`ReportingService`], as `ReportingServiceImpl` in C++.
///
/// If the context persists client data, the first call on a valid input starts
/// loading it from the store. Work that comes in before the load completes is
/// kept in a backlog and runs in order once the load completes.
///
/// The state is shared with the callback of the store, which holds a weak
/// reference to it, as the C++ callback does. The backlog therefore runs as soon
/// as the store answers.
pub struct ReportingServiceImpl<C, H, B>
where
    C: ReportingContext,
    H: ReportingHeaderParser,
    B: ReportingBrowsingDataRemover,
{
    inner: Rc<RefCell<Inner<C, H, B>>>,
}

/// The state of [`ReportingServiceImpl`].
struct Inner<C, H, B>
where
    C: ReportingContext,
    H: ReportingHeaderParser,
    B: ReportingBrowsingDataRemover,
{
    context: C,
    shut_down: bool,
    started_loading_from_store: bool,
    initialized: bool,
    task_backlog: Vec<BacklogTask>,
    respect_network_anonymization_key: bool,
    _parsers: PhantomData<fn() -> (H, B)>,
}

impl<C, H, B> ReportingServiceImpl<C, H, B>
where
    C: ReportingContext + 'static,
    H: ReportingHeaderParser + 'static,
    B: ReportingBrowsingDataRemover + 'static,
{
    /// `ReportingServiceImpl(context)`. Network anonymization keys are kept only
    /// if partitioning is enabled in `features`.
    fn new(context: C, features: &FeatureList) -> Self {
        let initialized = !context.is_client_data_persisted();
        Self {
            inner: Rc::new(RefCell::new(Inner {
                context,
                shut_down: false,
                started_loading_from_store: false,
                initialized,
                task_backlog: Vec::new(),
                respect_network_anonymization_key: NetworkAnonymizationKey::is_partitioning_enabled(
                    features,
                ),
                _parsers: PhantomData,
            })),
        }
    }

    /// Returns `nak`, or an empty key if NAKs are not respected.
    fn fixup_network_anonymization_key(
        &self,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> NetworkAnonymizationKey {
        if self.inner.borrow().respect_network_anonymization_key {
            network_anonymization_key.clone()
        } else {
            NetworkAnonymizationKey::default()
        }
    }

    /// Runs `task` now if the clients are loaded, or puts it in the backlog.
    fn do_or_backlog_task(&self, task: BacklogTask) {
        if self.inner.borrow().shut_down {
            return;
        }
        self.fetch_all_clients_from_store_if_necessary();
        let mut inner = self.inner.borrow_mut();
        if !inner.initialized {
            inner.task_backlog.push(task);
            return;
        }
        inner.run_task(task);
    }

    fn fetch_all_clients_from_store_if_necessary(&self) {
        {
            let mut inner = self.inner.borrow_mut();
            if !inner.context.is_client_data_persisted() || inner.started_loading_from_store {
                return;
            }
            inner.started_loading_from_store = true;
        }
        self.fetch_all_clients_from_store();
    }

    /// Asks the store for the clients.
    ///
    /// # Panics
    ///
    /// Panics if client data is persisted but the context has no store. C++
    /// dereferences the null store there.
    fn fetch_all_clients_from_store(&self) {
        // The store is part of the context, so the state is borrowed while it
        // runs. A store that answers during the call leaves the clients in
        // `loaded_now`, and they are handled right after it.
        let loaded_now: Rc<RefCell<Option<LoadedClients>>> = Rc::default();
        {
            let mut inner = self.inner.borrow_mut();
            debug_assert!(inner.context.is_client_data_persisted());
            debug_assert!(!inner.initialized);
            let service: Weak<RefCell<Inner<C, H, B>>> = Rc::downgrade(&self.inner);
            let slot = Rc::clone(&loaded_now);
            let store = inner
                .context
                .store()
                .expect("persisted client data needs a store");
            store.load_reporting_clients(Box::new(move |endpoints, groups| {
                let Some(service) = service.upgrade() else {
                    return;
                };
                let Ok(mut inner) = service.try_borrow_mut() else {
                    *slot.borrow_mut() = Some((endpoints, groups));
                    return;
                };
                inner.on_clients_loaded(endpoints, groups);
            }));
        }
        let loaded = loaded_now.borrow_mut().take();
        if let Some((endpoints, groups)) = loaded {
            self.inner.borrow_mut().on_clients_loaded(endpoints, groups);
        }
    }
}

impl<C, H, B> Inner<C, H, B>
where
    C: ReportingContext,
    H: ReportingHeaderParser,
    B: ReportingBrowsingDataRemover,
{
    fn on_clients_loaded(
        &mut self,
        loaded_endpoints: Vec<ReportingEndpoint>,
        loaded_endpoint_groups: Vec<CachedReportingEndpointGroup>,
    ) {
        self.initialized = true;
        self.context
            .cache_mut()
            .add_clients_loaded_from_store(loaded_endpoints, loaded_endpoint_groups);
        self.execute_backlog();
    }

    fn execute_backlog(&mut self) {
        debug_assert!(self.initialized);
        if self.shut_down {
            return;
        }
        let tasks = std::mem::take(&mut self.task_backlog);
        for task in tasks {
            self.run_task(task);
        }
    }

    fn run_task(&mut self, task: BacklogTask) {
        debug_assert!(self.initialized);
        match task {
            BacklogTask::SetDocumentReportingEndpoints {
                reporting_source,
                isolation_info,
                network_anonymization_key,
                origin,
                endpoints,
            } => H::process_parsed_reporting_endpoints_header(
                &mut self.context,
                &reporting_source,
                &isolation_info,
                &network_anonymization_key,
                &origin,
                endpoints,
            ),
            BacklogTask::SendReportsAndRemoveSource(reporting_source) => {
                self.context
                    .delivery_agent()
                    .send_reports_for_source(&reporting_source);
                self.context
                    .cache_mut()
                    .set_expired_source(&reporting_source);
            }
            BacklogTask::SendReportsForSource(reporting_source) => {
                self.context
                    .delivery_agent()
                    .send_reports_for_source(&reporting_source);
            }
            BacklogTask::QueueReport {
                reporting_source,
                network_anonymization_key,
                sanitized_url,
                user_agent,
                group,
                report_type,
                body,
                depth,
                queued_ticks,
                target_type,
            } => self.context.cache_mut().add_report(
                reporting_source,
                &network_anonymization_key,
                &sanitized_url,
                &user_agent,
                &group,
                &report_type,
                body,
                depth,
                queued_ticks,
                target_type,
            ),
            BacklogTask::ProcessReportToHeader {
                network_anonymization_key,
                origin,
                header_list,
            } => H::parse_report_to_header(
                &mut self.context,
                &network_anonymization_key,
                &origin,
                &header_list,
            ),
            BacklogTask::RemoveBrowsingData {
                data_type_mask,
                origin_filter,
            } => B::remove_browsing_data(
                self.context.cache_mut(),
                data_type_mask,
                origin_filter.as_ref(),
            ),
            BacklogTask::RemoveAllBrowsingData(data_type_mask) => {
                B::remove_all_browsing_data(self.context.cache_mut(), data_type_mask);
            }
        }
    }
}

/// Depth of nested containers in `value`. A scalar has depth 0.
fn container_depth(value: &Value) -> usize {
    match value {
        Value::List(items) => 1 + items.iter().map(container_depth).max().unwrap_or(0),
        Value::Dict(dict) => 1 + dict.values().map(container_depth).max().unwrap_or(0),
        _ => 0,
    }
}

impl<C, H, B> Drop for Inner<C, H, B>
where
    C: ReportingContext,
    H: ReportingHeaderParser,
    B: ReportingBrowsingDataRemover,
{
    fn drop(&mut self) {
        if self.initialized {
            self.context.cache_mut().flush();
        }
    }
}

impl<C, H, B> ReportingService for ReportingServiceImpl<C, H, B>
where
    C: ReportingContext + 'static,
    H: ReportingHeaderParser + 'static,
    B: ReportingBrowsingDataRemover + 'static,
{
    type Policy = C::Policy;
    type Context = C;

    fn queue_report(
        &mut self,
        url: &GURL,
        reporting_source: Option<UnguessableToken>,
        network_anonymization_key: &NetworkAnonymizationKey,
        user_agent: &str,
        group: &str,
        report_type: &str,
        body: Dict,
        depth: i32,
        target_type: ReportingTargetType,
    ) {
        if !self
            .inner
            .borrow()
            .context
            .can_queue_report(&Origin::create(&Url::default(), url))
        {
            return;
        }
        // Strips the username, password and fragment. This uses GetAsReferrer,
        // which keeps only http and https URLs, as in C++.
        let sanitized_url = url.get_as_referrer(&Url::default());
        if !sanitized_url.is_valid() {
            return;
        }
        let queued_ticks = self.inner.borrow().context.now_ticks();
        let network_anonymization_key =
            self.fixup_network_anonymization_key(network_anonymization_key);
        self.do_or_backlog_task(BacklogTask::QueueReport {
            reporting_source,
            network_anonymization_key,
            sanitized_url,
            user_agent: user_agent.to_string(),
            group: group.to_string(),
            report_type: report_type.to_string(),
            body,
            depth,
            queued_ticks,
            target_type,
        });
    }

    fn process_report_to_header(
        &mut self,
        origin: &Origin,
        network_anonymization_key: &NetworkAnonymizationKey,
        header_value: &str,
    ) {
        if header_value.len() > MAX_JSON_SIZE {
            return;
        }
        // The header is a list, so it is read as one.
        let text = format!("[{header_value}]");
        let Some(value) = Value::from_json_with(&text, JsonOptions::default()) else {
            return;
        };
        // The reader here does not take the nesting limit of JSONReader::Read as
        // an option. Checking the depth gives the same result.
        if container_depth(&value) >= MAX_JSON_DEPTH {
            return;
        }
        let Value::List(header_list) = value else {
            return;
        };
        let network_anonymization_key =
            self.fixup_network_anonymization_key(network_anonymization_key);
        self.do_or_backlog_task(BacklogTask::ProcessReportToHeader {
            network_anonymization_key,
            origin: origin.clone(),
            header_list,
        });
    }

    fn set_document_reporting_endpoints(
        &mut self,
        reporting_source: &UnguessableToken,
        origin: &Origin,
        isolation_info: &IsolationInfo,
        endpoints: BTreeMap<String, String>,
    ) {
        let network_anonymization_key =
            self.fixup_network_anonymization_key(isolation_info.network_anonymization_key());
        self.do_or_backlog_task(BacklogTask::SetDocumentReportingEndpoints {
            reporting_source: *reporting_source,
            isolation_info: isolation_info.clone(),
            network_anonymization_key,
            origin: origin.clone(),
            endpoints,
        });
    }

    fn send_reports_and_remove_source(&mut self, reporting_source: &UnguessableToken) {
        // The expiration of the source is queued as a backlog task too, so that
        // reports and expirations stay in order.
        self.do_or_backlog_task(BacklogTask::SendReportsAndRemoveSource(*reporting_source));
    }

    fn send_reports_for_source(&mut self, reporting_source: &UnguessableToken) {
        self.do_or_backlog_task(BacklogTask::SendReportsForSource(*reporting_source));
    }

    fn remove_browsing_data(
        &mut self,
        data_type_mask: u64,
        origin_filter: Rc<dyn Fn(&Origin) -> bool>,
    ) {
        self.do_or_backlog_task(BacklogTask::RemoveBrowsingData {
            data_type_mask,
            origin_filter,
        });
    }

    fn remove_all_browsing_data(&mut self, data_type_mask: u64) {
        self.do_or_backlog_task(BacklogTask::RemoveAllBrowsingData(data_type_mask));
    }

    fn on_shutdown(&mut self) {
        let mut inner = self.inner.borrow_mut();
        inner.shut_down = true;
        inner.context.on_shutdown();
    }

    fn get_policy(&self) -> Ref<'_, C::Policy> {
        Ref::map(self.inner.borrow(), |inner| inner.context.policy())
    }

    fn status_as_value(&self) -> Value {
        let inner = self.inner.borrow();
        let mut dict = Dict::new();
        dict.insert("reportingEnabled".to_string(), Value::Bool(true));
        dict.insert(
            "clients".to_string(),
            inner.context.cache().get_clients_as_value(),
        );
        dict.insert(
            "reports".to_string(),
            inner.context.cache().get_reports_as_value(),
        );
        Value::Dict(dict)
    }

    fn get_reports(&self) -> Vec<ReportingReport> {
        let inner = self.inner.borrow();
        inner
            .context
            .cache()
            .get_reports()
            .into_iter()
            .cloned()
            .collect()
    }

    fn get_v1_reporting_endpoints_by_origin(&self) -> BTreeMap<Origin, Vec<ReportingEndpoint>> {
        self.inner
            .borrow()
            .context
            .cache()
            .get_v1_reporting_endpoints_by_origin()
    }

    fn add_reporting_cache_observer(&mut self, observer: Rc<dyn ReportingCacheObserver>) {
        self.inner.borrow_mut().context.add_cache_observer(observer);
    }

    fn remove_reporting_cache_observer(&mut self, observer: &Rc<dyn ReportingCacheObserver>) {
        self.inner
            .borrow_mut()
            .context
            .remove_cache_observer(observer);
    }

    fn get_context_for_testing(&self) -> Ref<'_, C> {
        Ref::map(self.inner.borrow(), |inner| &inner.context)
    }
}

/// `ReportingService::CreateForTesting`: wraps an already-built context.
///
/// The C++ version reads the network anonymization key feature from the global
/// feature list. Here the caller passes that list as `features`. The header
/// parser `H` and the browsing data remover `B` are type parameters, since
/// their code is not in this crate.
pub fn create_for_testing<C, H, B>(
    context: C,
    features: &FeatureList,
) -> Box<dyn ReportingService<Policy = C::Policy, Context = C>>
where
    C: ReportingContext + 'static,
    H: ReportingHeaderParser + 'static,
    B: ReportingBrowsingDataRemover + 'static,
{
    Box::new(ReportingServiceImpl::<C, H, B>::new(context, features))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &str) -> Value {
        match Value::from_json_with(text, JsonOptions::default()) {
            Some(value) => value,
            None => panic!("{text} did not parse"),
        }
    }

    #[test]
    fn container_depth_counts_nested_containers() {
        assert_eq!(container_depth(&parsed("1")), 0);
        assert_eq!(container_depth(&parsed("[]")), 1);
        assert_eq!(container_depth(&parsed("[1, [2]]")), 2);
        assert_eq!(container_depth(&parsed(r#"{"a": {"b": []}}"#)), 3);
    }

    #[test]
    fn json_limits_match_cpp_constants() {
        assert_eq!(MAX_JSON_SIZE, 16 * 1024);
        assert_eq!(MAX_JSON_DEPTH, 5);
    }
}
