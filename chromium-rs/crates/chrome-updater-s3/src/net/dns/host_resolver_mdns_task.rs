// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/host_resolver_mdns_task.{h,cc}`.
//!
//! The task resolves a hostname with one multicast DNS transaction per query
//! type. The transactions report to the task through a `Weak` handle, so the
//! task owns its transactions and no `Rc` cycle forms. Dropping the task drops
//! its transactions, which cancels them, and the handles of the callbacks then
//! fail to upgrade: no callback runs after that, as in C++.
//!
//! The completion closure is posted on the task runner that
//! [`get_task_runner`] picks for the priority, as `HostResolver::GetTaskRunner`
//! does. The task runners are a [`TaskRunnerSource`] whose runner is a
//! [`TaskQueue`]. The clock of the results is the current default runner.
//!
//! Differences from the C++ code:
//!
//! - The constructor takes the `Idna` that the result constructors need, and
//!   the value of the feature `kNetTaskSchedulerHostResolver`, which this crate
//!   does not read.
//! - [`HostResolverMdnsTask::get_results`] returns a `Vec` in query order. The
//!   C++ `std::set` of `unique_ptr`s orders by address, which is not a
//!   meaningful order, and the results cannot be ordered here.
//! - The TXT strings and the names of the PTR and SRV records are byte strings
//!   in DNS. The result types keep `String`s, so bytes that are not UTF-8 are
//!   replaced with U+FFFD.
//! - Where the C++ code dereferences a record's data that
//!   `MDnsClient` has already checked to be of the query type, a missing data
//!   gives `ERR_UNEXPECTED` here.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeTicks};
use device_fido_s7::host_resolver_internal_result::{
    HostResolverInternalDataResult, HostResolverInternalErrorResult, HostResolverInternalResult,
    Source,
};
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_NAME_NOT_RESOLVED, ERR_UNEXPECTED, OK};
use net_base_s2::request_priority::RequestPriority;
use net_dns_14::record_parsed::RecordParsed;
use net_dns_s1::dns_query_type::{DnsQueryType, DnsQueryTypeSet};
use net_dns_s1::host_resolver::{get_task_runner, TaskRunnerSource};
use net_dns_s2::dns_util::dns_query_type_to_qtype;
use net_dns_s4::mdns_client::{
    transaction_flags, MDnsClient, MDnsTransaction, ResultCallback, TransactionResult,
};
use net_dns_s4::record_conversion::{
    ARecordRdata, AaaaRecordRdata, PtrRdata, SrvRecordRdata, TxtRecordRdata,
};
use third_party_api::icu::Idna;

/// The state of one task, shared with its transactions through a `Weak`.
struct Core<S: TaskRunnerSource<TaskRunner = TaskQueue>> {
    hostname: String,
    priority: RequestPriority,
    idna: Rc<dyn Idna>,
    source: S,
    net_task_scheduler_enabled: bool,
    transactions: Vec<Transaction>,
    /// Taken when the completion runs.
    completion_closure: Option<Box<dyn FnOnce()>>,
}

/// `HostResolverMdnsTask::Transaction`: one query of the task.
struct Transaction {
    query_type: DnsQueryType,
    /// Set when the transaction completes, or is cancelled.
    result: Option<HostResolverInternalResult>,
    /// Kept only once `start` has returned, so that an inline completion is
    /// told apart from an asynchronous one.
    async_transaction: Option<Box<dyn MDnsTransaction>>,
}

impl Transaction {
    fn is_done(&self) -> bool {
        self.result.is_some()
    }
}

/// `HostResolverMdnsTask::IsError` of a transaction.
fn is_error(transaction: &Transaction) -> bool {
    match &transaction.result {
        Some(HostResolverInternalResult::Error(error)) => error.error() != ERR_NAME_NOT_RESOLVED,
        _ => false,
    }
}

/// `HostResolverMdnsTask`: the task that resolves a hostname with mDNS.
pub struct HostResolverMdnsTask<S: TaskRunnerSource<TaskRunner = TaskQueue> + 'static> {
    mdns_client: Rc<RefCell<dyn MDnsClient>>,
    core: Rc<RefCell<Core<S>>>,
}

impl<S: TaskRunnerSource<TaskRunner = TaskQueue> + 'static> HostResolverMdnsTask<S> {
    /// Creates the task. `query_types` must have a type other than HTTPS,
    /// which mDNS does not support; `mdns_client` stays alive as long as the
    /// task does.
    ///
    /// # Panics
    ///
    /// If `query_types` is empty, or has only HTTPS.
    pub fn new(
        mdns_client: Rc<RefCell<dyn MDnsClient>>,
        hostname: String,
        query_types: DnsQueryTypeSet,
        priority: RequestPriority,
        idna: Rc<dyn Idna>,
        source: S,
        net_task_scheduler_enabled: bool,
    ) -> Self {
        assert!(!query_types.is_empty(), "query_types must not be empty");
        debug_assert!(!query_types.has(DnsQueryType::Unspecified));
        // HTTPS is not supported by mDNS, so it is left out.
        let transactions: Vec<Transaction> = query_types
            .iter()
            .filter(|query_type| *query_type != DnsQueryType::Https)
            .map(|query_type| Transaction {
                query_type,
                result: None,
                async_transaction: None,
            })
            .collect();
        assert!(
            !transactions.is_empty(),
            "Only unwanted query types supplied."
        );
        Self {
            mdns_client,
            core: Rc::new(RefCell::new(Core {
                hostname,
                priority,
                idna,
                source,
                net_task_scheduler_enabled,
                transactions,
                completion_closure: None,
            })),
        }
    }

    /// Starts the task. `completion_closure` runs asynchronously once every
    /// transaction is done, or one of them failed. Should only be called once.
    pub fn start(&mut self, completion_closure: Box<dyn FnOnce()>) {
        {
            let mut core = self.core.borrow_mut();
            debug_assert!(core.completion_closure.is_none(), "start is called once");
            core.completion_closure = Some(completion_closure);
        }
        let count = self.core.borrow().transactions.len();
        for index in 0..count {
            // A transaction can be cancelled by one that failed before it.
            let done = self
                .core
                .borrow()
                .transactions
                .get(index)
                .is_none_or(Transaction::is_done);
            if !done {
                start_transaction(&self.core, &self.mdns_client, index);
            }
        }
    }

    /// The results, once the completion closure has run. If a transaction has
    /// failed, only its error is returned. Otherwise the results are returned
    /// in query order.
    ///
    /// # Panics
    ///
    /// If the task has not completed, or a result is missing.
    pub fn get_results(&self, idna: &dyn Idna) -> Vec<HostResolverInternalResult> {
        let core = self.core.borrow();
        debug_assert!(!core.transactions.is_empty());
        debug_assert!(
            core.completion_closure.is_none(),
            "the task has not completed"
        );
        debug_assert!(core.transactions.iter().all(Transaction::is_done));

        if let Some(found_error) = core.transactions.iter().find(|t| is_error(t)) {
            let result = found_error
                .result
                .as_ref()
                .expect("an error transaction has a result");
            return vec![result.clone_result(idna)];
        }
        core.transactions
            .iter()
            .map(|transaction| {
                transaction
                    .result
                    .as_ref()
                    .expect("every transaction has a result when the task completes")
                    .clone_result(idna)
            })
            .collect()
    }
}

/// `HostResolverMdnsTask::Transaction::Start`. The transaction completes inline
/// if the MDNS client does so during `start`.
fn start_transaction<S: TaskRunnerSource<TaskRunner = TaskQueue> + 'static>(
    core: &Rc<RefCell<Core<S>>>,
    mdns_client: &Rc<RefCell<dyn MDnsClient>>,
    index: usize,
) {
    let (query_type, hostname) = {
        let core = core.borrow();
        let Some(transaction) = core.transactions.get(index) else {
            return;
        };
        (transaction.query_type, core.hostname.clone())
    };
    let qtype = dns_query_type_to_qtype(query_type).unwrap_or_else(|| {
        unreachable!("the transactions are of the types that have a query type")
    });

    // crbug.com/40611558: the QUERY_CACHE flag does not yet depend on
    // allow_cached_response, which the task does not take.
    let flags = transaction_flags::SINGLE_RESULT
        | transaction_flags::QUERY_CACHE
        | transaction_flags::QUERY_NETWORK;
    // If the task is destroyed, the transaction is dropped with it, which
    // cancels it and stops the callback.
    let weak = Rc::downgrade(core);
    let callback: ResultCallback = Rc::new(
        move |result: TransactionResult, parsed: Option<&RecordParsed>| {
            if let Some(core) = weak.upgrade() {
                on_complete(&core, index, result, parsed);
            }
        },
    );
    let mut inner = mdns_client
        .borrow_mut()
        .create_transaction(qtype, &hostname, flags, callback);

    // Side effect warning: start may complete the transaction inline.
    let start_result = inner.start();
    if !start_result {
        complete(core, true);
    } else {
        let mut core = core.borrow_mut();
        if let Some(transaction) = core.transactions.get_mut(index) {
            if transaction.result.is_none() {
                transaction.async_transaction = Some(inner);
            }
        }
    }
}

/// `HostResolverMdnsTask::Transaction::OnComplete`.
fn on_complete<S: TaskRunnerSource<TaskRunner = TaskQueue> + 'static>(
    core: &Rc<RefCell<Core<S>>>,
    index: usize,
    result: TransactionResult,
    parsed: Option<&RecordParsed>,
) {
    let error = match result {
        TransactionResult::Record => OK,
        TransactionResult::NoResults | TransactionResult::Nsec => ERR_NAME_NOT_RESOLVED,
        TransactionResult::Done => {
            unreachable!("No other results should be possible with the request flags used.")
        }
    };

    let (hostname, query_type, idna, clock) = {
        let core = core.borrow();
        let Some(transaction) = core.transactions.get(index) else {
            return;
        };
        if transaction.is_done() {
            debug_assert!(false, "OnComplete is called once for each transaction");
            return;
        }
        (
            core.hostname.clone(),
            transaction.query_type,
            core.idna.clone(),
            core.source.current_default_task_runner(),
        )
    };
    let result = parse_result(idna.as_ref(), &clock, error, hostname, query_type, parsed);

    let post_needed = {
        let mut core = core.borrow_mut();
        let Some(transaction) = core.transactions.get_mut(index) else {
            return;
        };
        transaction.result = Some(result);
        // Without a saved async transaction, the callback ran inline in
        // start, and the completion must be posted.
        transaction.async_transaction.is_none()
    };
    check_completion(core, post_needed);
}

/// `HostResolverMdnsTask::CheckCompletion`.
fn check_completion<S: TaskRunnerSource<TaskRunner = TaskQueue> + 'static>(
    core: &Rc<RefCell<Core<S>>>,
    post_needed: bool,
) {
    let (any_error, all_done) = {
        let core = core.borrow();
        (
            core.transactions.iter().any(is_error),
            core.transactions.iter().all(Transaction::is_done),
        )
    };
    // Finish immediately if any transaction completed with an error.
    if any_error || all_done {
        complete(core, post_needed);
    }
}

/// `HostResolverMdnsTask::Complete`. Cancels the transactions that are not
/// done, then runs the completion closure, posted if `post_needed`.
fn complete<S: TaskRunnerSource<TaskRunner = TaskQueue> + 'static>(
    core: &Rc<RefCell<Core<S>>>,
    post_needed: bool,
) {
    {
        let mut core = core.borrow_mut();
        let Core {
            hostname,
            idna,
            transactions,
            ..
        } = &mut *core;
        for transaction in transactions.iter_mut() {
            if transaction.result.is_none() {
                // The cancelled transaction keeps its async transaction, as in C++.
                transaction.result = Some(error_result(
                    idna.as_ref(),
                    hostname.clone(),
                    transaction.query_type,
                    ERR_FAILED,
                ));
            }
        }
    }

    if post_needed {
        let runner = {
            let core = core.borrow();
            get_task_runner(&core.source, core.net_task_scheduler_enabled, core.priority)
        };
        let weak = Rc::downgrade(core);
        let _ = runner.post(move || {
            // The task may be gone, in which case its completion does not run.
            let closure = weak
                .upgrade()
                .and_then(|core| core.borrow_mut().completion_closure.take());
            if let Some(closure) = closure {
                closure();
            }
        });
    } else {
        let closure = core.borrow_mut().completion_closure.take();
        if let Some(closure) = closure {
            closure();
        }
    }
}

/// `HostResolverMdnsTask::ParseResult`. Takes the clock for the expiration of
/// the data results: the C++ code uses `TimeTicks::Now()` and `Time::Now()`.
///
/// Because MDnsClient does its own caching, the expiration is not known here,
/// so the data results take the time of the parse.
pub fn parse_result(
    idna: &dyn Idna,
    clock: &dyn Clock,
    error: i32,
    query_hostname: String,
    query_type: DnsQueryType,
    parsed: Option<&RecordParsed>,
) -> HostResolverInternalResult {
    if error != OK {
        return error_result(idna, query_hostname, query_type, error);
    }
    // The C++ code expects a record when the error is OK.
    let Some(parsed) = parsed else {
        return error_result(idna, query_hostname, query_type, ERR_UNEXPECTED);
    };

    // Expected to be validated by MDnsClient.
    debug_assert_eq!(
        dns_query_type_to_qtype(query_type),
        Some(parsed.record_type())
    );
    debug_assert!(query_hostname.eq_ignore_ascii_case(parsed.name()));

    let expiration = Some(clock.now_ticks());
    let timed_expiration = clock.now();
    match query_type {
        DnsQueryType::Unspecified | DnsQueryType::Https => {
            // Should create two separate transactions with specified type, and HTTPS is
            // not supported.
            unreachable!("the task has no transaction of this type")
        }
        DnsQueryType::A => match parsed.rdata::<ARecordRdata>() {
            Some(rdata) => data_result(
                idna,
                query_hostname,
                query_type,
                expiration,
                timed_expiration,
                vec![IPEndPoint::new(*rdata.inner().address(), 0, None)],
                Vec::new(),
                Vec::new(),
            ),
            None => error_result(idna, query_hostname, query_type, ERR_UNEXPECTED),
        },
        DnsQueryType::Aaaa => match parsed.rdata::<AaaaRecordRdata>() {
            Some(rdata) => data_result(
                idna,
                query_hostname,
                query_type,
                expiration,
                timed_expiration,
                vec![IPEndPoint::new(*rdata.inner().address(), 0, None)],
                Vec::new(),
                Vec::new(),
            ),
            None => error_result(idna, query_hostname, query_type, ERR_UNEXPECTED),
        },
        DnsQueryType::Txt => match parsed.rdata::<TxtRecordRdata>() {
            Some(rdata) => {
                // TXT is invalid without at least one string: the parser rejects that.
                assert!(
                    !rdata.inner().texts().is_empty(),
                    "a TXT record has at least one string"
                );
                let strings = rdata
                    .inner()
                    .texts()
                    .iter()
                    .map(|text| String::from_utf8_lossy(text).into_owned())
                    .collect();
                data_result(
                    idna,
                    query_hostname,
                    query_type,
                    expiration,
                    timed_expiration,
                    Vec::new(),
                    strings,
                    Vec::new(),
                )
            }
            None => error_result(idna, query_hostname, query_type, ERR_UNEXPECTED),
        },
        DnsQueryType::Ptr => match parsed.rdata::<PtrRdata>() {
            Some(rdata) => parse_hostname_result(
                idna,
                clock,
                query_hostname,
                query_type,
                rdata.ptrdomain(),
                0,
            ),
            None => error_result(idna, query_hostname, query_type, ERR_UNEXPECTED),
        },
        DnsQueryType::Srv => match parsed.rdata::<SrvRecordRdata>() {
            Some(rdata) => parse_hostname_result(
                idna,
                clock,
                query_hostname,
                query_type,
                &String::from_utf8_lossy(rdata.inner().target()),
                rdata.inner().port(),
            ),
            None => error_result(idna, query_hostname, query_type, ERR_UNEXPECTED),
        },
    }
}

/// `ParseHostnameResult`: a PTR or SRV target. The root domain, an empty name,
/// is no result.
fn parse_hostname_result(
    idna: &dyn Idna,
    clock: &dyn Clock,
    query_name: String,
    query_type: DnsQueryType,
    host: &str,
    port: u16,
) -> HostResolverInternalResult {
    // Filter out the root domain. Depending on the type, it either means
    // no-result or is simply not a result important to any expected Chrome
    // usecases.
    if host.is_empty() {
        return error_result(idna, query_name, query_type, ERR_NAME_NOT_RESOLVED);
    }
    data_result(
        idna,
        query_name,
        query_type,
        Some(clock.now_ticks()),
        clock.now(),
        Vec::new(),
        Vec::new(),
        vec![HostPortPair::new(host, port)],
    )
}

/// An error result from `name` and `query_type`, with no expiration.
fn error_result(
    idna: &dyn Idna,
    name: String,
    query_type: DnsQueryType,
    error: i32,
) -> HostResolverInternalResult {
    HostResolverInternalResult::Error(HostResolverInternalErrorResult::new(
        idna,
        name,
        query_type,
        None,
        None,
        Source::Unknown,
        error,
    ))
}

/// A data result from `name` and `query_type`.
#[allow(clippy::too_many_arguments)]
fn data_result(
    idna: &dyn Idna,
    name: String,
    query_type: DnsQueryType,
    expiration: Option<TimeTicks>,
    timed_expiration: Time,
    endpoints: Vec<IPEndPoint>,
    strings: Vec<String>,
    hosts: Vec<HostPortPair>,
) -> HostResolverInternalResult {
    HostResolverInternalResult::Data(HostResolverInternalDataResult::new(
        idna,
        name,
        query_type,
        expiration,
        timed_expiration,
        Source::Unknown,
        endpoints,
        strings,
        hosts,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_dns_s4::mdns_client::{MDnsListener, MDnsListenerDelegate, MDnsSocketFactory};
    use std::cell::Cell;

    /// The idna of the tests: names are already ASCII.
    struct FakeIdna;

    impl Idna for FakeIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            Some(host.to_vec())
        }
    }

    /// The MDNS client of the tests. Its transactions answer `NoResults`
    /// inline when they start, or fail to start.
    struct FakeClient {
        start_ok: bool,
    }

    impl MDnsClient for FakeClient {
        fn create_listener(
            &mut self,
            _rrtype: u16,
            _name: &str,
            _delegate: Rc<RefCell<dyn MDnsListenerDelegate>>,
        ) -> Box<dyn MDnsListener> {
            unreachable!("the task creates no listeners")
        }

        fn create_transaction(
            &mut self,
            rrtype: u16,
            name: &str,
            _flags: i32,
            callback: ResultCallback,
        ) -> Box<dyn MDnsTransaction> {
            Box::new(FakeTransaction {
                rrtype,
                name: name.to_owned(),
                start_ok: self.start_ok,
                callback,
            })
        }

        fn start_listening(&mut self, _factory: &mut dyn MDnsSocketFactory) -> i32 {
            unreachable!("the task does not listen")
        }

        fn stop_listening(&mut self) {
            unreachable!("the task does not listen")
        }

        fn is_listening(&self) -> bool {
            false
        }
    }

    struct FakeTransaction {
        rrtype: u16,
        name: String,
        start_ok: bool,
        callback: ResultCallback,
    }

    impl MDnsTransaction for FakeTransaction {
        fn start(&mut self) -> bool {
            if self.start_ok {
                // A cache answer: the callback runs inside start.
                (self.callback)(TransactionResult::NoResults, None);
            }
            self.start_ok
        }

        fn get_name(&self) -> &str {
            &self.name
        }

        fn get_type(&self) -> u16 {
            self.rrtype
        }
    }

    /// The task runners of the tests: all of them are one queue.
    struct FakeSource {
        queue: TaskQueue,
    }

    impl TaskRunnerSource for FakeSource {
        type TaskRunner = TaskQueue;

        fn is_on_net_task_scheduler_thread(&self) -> bool {
            false
        }

        fn net_task_runner(&self, _priority: RequestPriority) -> TaskQueue {
            self.queue.clone()
        }

        fn current_default_task_runner(&self) -> TaskQueue {
            self.queue.clone()
        }
    }

    fn fake_task(
        start_ok: bool,
        query_types: &[DnsQueryType],
        queue: &TaskQueue,
    ) -> HostResolverMdnsTask<FakeSource> {
        let client: Rc<RefCell<dyn MDnsClient>> = Rc::new(RefCell::new(FakeClient { start_ok }));
        HostResolverMdnsTask::new(
            client,
            "host.local".to_owned(),
            DnsQueryTypeSet::from_types(query_types),
            RequestPriority::Medium,
            Rc::new(FakeIdna),
            FakeSource {
                queue: queue.clone(),
            },
            false,
        )
    }

    #[test]
    fn no_results_completes_with_name_not_resolved() {
        let queue = TaskQueue::default();
        let mut task = fake_task(true, &[DnsQueryType::A], &queue);
        let completed = Rc::new(Cell::new(false));
        let flag = completed.clone();
        task.start(Box::new(move || flag.set(true)));
        // The inline answer completes the transaction, and the completion is
        // posted rather than run inside start.
        assert!(!completed.get());
        queue.run_until_idle();
        assert!(completed.get());

        let results = task.get_results(&FakeIdna);
        assert_eq!(results.len(), 1);
        match &results[0] {
            HostResolverInternalResult::Error(error) => {
                assert_eq!(error.error(), ERR_NAME_NOT_RESOLVED)
            }
            _ => panic!("expected an error result"),
        }
    }

    #[test]
    fn results_of_all_transactions_are_returned_in_query_order() {
        let queue = TaskQueue::default();
        let mut task = fake_task(true, &[DnsQueryType::A, DnsQueryType::Aaaa], &queue);
        let completed = Rc::new(Cell::new(false));
        let flag = completed.clone();
        task.start(Box::new(move || flag.set(true)));
        queue.run_until_idle();
        assert!(completed.get());

        // Both answers are "no results", which is not an error of the task.
        let results = task.get_results(&FakeIdna);
        assert_eq!(results.len(), 2);
        for result in &results {
            match result {
                HostResolverInternalResult::Error(error) => {
                    assert_eq!(error.error(), ERR_NAME_NOT_RESOLVED)
                }
                _ => panic!("expected an error result"),
            }
        }
    }

    #[test]
    fn failed_start_cancels_the_transactions_with_err_failed() {
        let queue = TaskQueue::default();
        let mut task = fake_task(false, &[DnsQueryType::A, DnsQueryType::Aaaa], &queue);
        let completed = Rc::new(Cell::new(false));
        let flag = completed.clone();
        task.start(Box::new(move || flag.set(true)));
        queue.run_until_idle();
        assert!(completed.get());

        // The first transaction did not start, so the task completes with the
        // cancellation of the transactions, which is an error.
        let results = task.get_results(&FakeIdna);
        assert_eq!(results.len(), 1);
        match &results[0] {
            HostResolverInternalResult::Error(error) => assert_eq!(error.error(), ERR_FAILED),
            _ => panic!("expected an error result"),
        }
    }

    #[test]
    #[should_panic(expected = "Only unwanted query types supplied.")]
    fn https_only_is_refused() {
        let queue = TaskQueue::default();
        let _task = fake_task(true, &[DnsQueryType::Https], &queue);
    }
}
