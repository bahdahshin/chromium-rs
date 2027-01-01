// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/url_request/url_request_error_job.{h,cc}`.
//!
//! Invalid URLs go through this job rather than to the default job handler.
//! It fails the request with an error, on a posted task.
//!
//! The C++ class overrides `Start` and `Kill` of `URLRequestJob`. In Rust the
//! job is a [`URLRequestJob`] whose hooks are [`URLRequestErrorJobHooks`], and
//! [`URLRequestErrorJob`] adds `kill`. The base class has no kill hook, so the
//! owner of the job calls [`URLRequestErrorJob::kill`] instead of
//! `URLRequestJob::kill`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use net_base_s2::net_error_list::Error;
use net_base_s2::request_priority::RequestPriority;
use net_http_s4::external::{OnceClosure, SequencedTaskRunner};
use net_url_request_s3::url_request_job::{
    TaskRunnerForPriority, URLRequest, URLRequestJob, URLRequestJobHooks,
};

/// `TaskRunner(priority)` of the C++ anonymous namespace: the runner for a
/// request of `priority`. `net_task_runner` is the net task scheduler runner
/// for the priority, `current_default` is the runner of the current sequence.
/// With `feature_enabled` (the value of `kNetTaskSchedulerURLRequestErrorJob`)
/// the net runner is used, otherwise the current runner.
pub fn error_job_task_runner_for_priority(
    feature_enabled: bool,
    net_task_runner: TaskRunnerForPriority,
    current_default: Rc<dyn SequencedTaskRunner>,
) -> TaskRunnerForPriority {
    if feature_enabled {
        net_task_runner
    } else {
        Rc::new(move |_priority: RequestPriority| Rc::clone(&current_default))
    }
}

/// The virtual methods of `URLRequestErrorJob`: `Start` posts `StartAsync`.
pub struct URLRequestErrorJobHooks {
    /// The job. Held weakly, as the posted `StartAsync` holds a weak pointer.
    job: Weak<RefCell<URLRequestErrorJob>>,
    request: Weak<RefCell<dyn URLRequest>>,
    task_runner_for_priority: TaskRunnerForPriority,
    /// Incremented by `kill`. A `StartAsync` posted before the change does
    /// nothing.
    weak_generation: Rc<Cell<u64>>,
}

impl URLRequestJobHooks for URLRequestErrorJobHooks {
    /// `Start()`: posts `StartAsync` to the runner of the request priority.
    /// If the request is gone, nothing is posted.
    fn start(&mut self) {
        let Some(request) = self.request.upgrade() else {
            return;
        };
        let priority = request.borrow().priority();
        let runner = (self.task_runner_for_priority)(priority);
        let job = self.job.clone();
        let generation = self.weak_generation.get();
        let current = Rc::clone(&self.weak_generation);
        let task: OnceClosure = Box::new(move || {
            if current.get() != generation {
                return;
            }
            if let Some(job) = job.upgrade() {
                URLRequestErrorJob::start_async(&job);
            }
        });
        runner.post_task(task);
    }
}

/// `net::URLRequestErrorJob`.
pub struct URLRequestErrorJob {
    /// The base job. It is out of the job only while `StartAsync` notifies the
    /// request, because that call needs the base job as `&mut`.
    job: Option<URLRequestJob>,
    /// The virtual methods, as the base job holds them.
    hooks: Rc<RefCell<dyn URLRequestJobHooks>>,
    /// `error_`: the error that `StartAsync` reports.
    error: Error,
    /// Shared with the hooks and the posted `StartAsync`.
    weak_generation: Rc<Cell<u64>>,
    /// Set by `kill` while the base job is out. The kill is applied when the
    /// notification returns.
    kill_during_notify: bool,
}

impl URLRequestErrorJob {
    /// `URLRequestErrorJob(URLRequest* request, int error)`. The job is
    /// returned as a shared handle. The posted `StartAsync` holds a weak
    /// pointer to it, so dropping the handle cancels the start.
    pub fn new(
        request: Weak<RefCell<dyn URLRequest>>,
        error: Error,
        task_runner_for_priority: TaskRunnerForPriority,
    ) -> Rc<RefCell<URLRequestErrorJob>> {
        let weak_generation = Rc::new(Cell::new(0));
        Rc::new_cyclic(|this: &Weak<RefCell<URLRequestErrorJob>>| {
            let hooks: Rc<RefCell<dyn URLRequestJobHooks>> =
                Rc::new(RefCell::new(URLRequestErrorJobHooks {
                    job: this.clone(),
                    request: request.clone(),
                    task_runner_for_priority: Rc::clone(&task_runner_for_priority),
                    weak_generation: Rc::clone(&weak_generation),
                }));
            RefCell::new(URLRequestErrorJob {
                job: Some(URLRequestJob::new(
                    request,
                    Rc::clone(&hooks),
                    task_runner_for_priority,
                )),
                hooks,
                error,
                weak_generation: Rc::clone(&weak_generation),
                kill_during_notify: false,
            })
        })
    }

    /// `Start()`, which the request calls: posts `StartAsync` to the runner of
    /// the request priority.
    pub fn start(&self) {
        let hooks = Rc::clone(&self.hooks);
        hooks.borrow_mut().start();
    }

    /// `Kill()`: invalidates the pending `StartAsync`, then kills the base job.
    /// Called from a notification of `StartAsync`, the kill is applied when that
    /// notification returns.
    pub fn kill(&mut self) {
        self.weak_generation.set(self.weak_generation.get() + 1);
        match self.job.as_mut() {
            Some(job) => job.kill(),
            None => self.kill_during_notify = true,
        }
    }

    /// The base job. It is `None` while `StartAsync` notifies the request,
    /// because the notification takes the base job out of this object.
    pub fn job(&mut self) -> Option<&mut URLRequestJob> {
        self.job.as_mut()
    }

    /// `StartAsync()`: `NotifyStartError(error_)`. The job is not borrowed while
    /// the request is notified, so the request may reach it.
    fn start_async(job: &Rc<RefCell<URLRequestErrorJob>>) {
        let (error, base) = {
            let mut this = job.borrow_mut();
            (this.error, this.job.take())
        };
        let Some(mut base) = base else {
            return;
        };
        base.notify_start_error(error);
        let mut this = job.borrow_mut();
        this.job = Some(base);
        if std::mem::take(&mut this.kill_during_notify) {
            if let Some(base) = this.job.as_mut() {
                base.kill();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::{Rc, Weak};

    use chromium_base::time::Time;
    use chromium_mojom::services::network::public::mojom::site_for_cookies::SiteForCookies;
    use net_base_s2::net_error_list::{Error, ERR_ABORTED, ERR_FAILED, ERR_IO_PENDING, OK};
    use net_base_s2::proxy_chain::ProxyChain;
    use net_base_s2::request_priority::RequestPriority;
    use net_base_s3::completion_once_callback::CompletionOnceCallback;
    use net_base_s4::auth::AuthChallengeInfo;
    use net_cookies_s1::canonical_cookie::CanonicalCookie;
    use net_cookies_s2::cookie_inclusion_status::CookieInclusionStatus;
    use net_cookies_s2::cookie_options::CookieOptions;
    use net_extras_s1::net_log_with_source::NetLogWithSource;
    use net_extras_s1::redirect_info::{FirstPartyURLPolicy, RedirectInfo};
    use net_extras_s1::referrer_policy::ReferrerPolicy;
    use net_http_s1::http_response_headers::HttpResponseHeaders;
    use net_http_s4::external::{OnceClosure, SequencedTaskRunner};
    use net_http_s4::http_response_info::HttpResponseInfo;
    use net_http_s8::transport_info::TransportInfo;
    use net_log_s1::net_log_event_type::NetLogEventType;
    use net_ssl_s1::ssl_cert_request_info::SSLCertRequestInfo;
    use net_ssl_s1::ssl_info::SSLInfo;
    use net_url_request_s3::url_request_job::{TaskRunnerForPriority, URLRequest};
    use url_parse_s1::gurl;
    use url_s2::gurl::GURL;
    use url_s3::origin::Origin;

    use super::URLRequestErrorJob;

    /// A request that records what the job tells it. Only the calls of the job
    /// are implemented; the others are not reached by these tests.
    struct FakeRequest {
        url: GURL,
        site_for_cookies: SiteForCookies,
        priority: RequestPriority,
        status: Error,
        is_pending: bool,
        response_info: HttpResponseInfo,
        /// The errors that `notify_response_started` was called with.
        started: Vec<Error>,
        /// For each notification, whether the error job could be borrowed
        /// mutably while the request was notified.
        job_free_during_notify: Vec<bool>,
        /// For each notification, whether the base job was still in the error
        /// job (`job()` returned `Some`).
        base_job_present_during_notify: Vec<bool>,
        /// If set, the notification kills the job.
        kill_on_notify: bool,
        job: Weak<RefCell<URLRequestErrorJob>>,
    }

    impl FakeRequest {
        fn new(priority: RequestPriority) -> FakeRequest {
            FakeRequest {
                url: gurl("http://error.test/"),
                site_for_cookies: SiteForCookies::default(),
                priority,
                status: OK,
                is_pending: false,
                response_info: HttpResponseInfo::default(),
                started: Vec::new(),
                job_free_during_notify: Vec::new(),
                base_job_present_during_notify: Vec::new(),
                kill_on_notify: false,
                job: Weak::new(),
            }
        }
    }

    impl URLRequest for FakeRequest {
        fn url(&self) -> &GURL {
            &self.url
        }
        fn method(&self) -> &str {
            "GET"
        }
        fn site_for_cookies(&self) -> &SiteForCookies {
            &self.site_for_cookies
        }
        fn first_party_url_policy(&self) -> FirstPartyURLPolicy {
            panic!("not used by the error job tests")
        }
        fn referrer_policy(&self) -> ReferrerPolicy {
            panic!("not used by the error job tests")
        }
        fn referrer(&self) -> &[u8] {
            &[]
        }
        fn initiator(&self) -> Option<&Origin> {
            None
        }
        fn upgrade_if_insecure(&self) -> bool {
            false
        }
        fn priority(&self) -> RequestPriority {
            self.priority
        }
        fn response_headers(&self) -> Option<&HttpResponseHeaders> {
            None
        }
        fn redirect_limit(&self) -> i32 {
            panic!("not used by the error job tests")
        }
        fn status(&self) -> Error {
            self.status
        }
        fn set_status(&mut self, status: Error) {
            self.status = status;
        }
        fn failed(&self) -> bool {
            self.status != OK && self.status != ERR_IO_PENDING
        }
        fn set_is_pending(&mut self, is_pending: bool) {
            self.is_pending = is_pending;
        }
        fn response_info(&mut self) -> &mut HttpResponseInfo {
            &mut self.response_info
        }
        fn set_proxy_chain(&mut self, _proxy_chain: ProxyChain) {
            panic!("not used by the error job tests")
        }
        fn net_log(&self) -> NetLogWithSource<'_> {
            NetLogWithSource::default()
        }
        fn now(&self) -> Time {
            Time::UNIX_EPOCH
        }
        fn has_network_quality_estimator(&self) -> bool {
            false
        }
        fn notify_headers_received(&mut self) {
            panic!("not used by the error job tests")
        }
        fn notify_bytes_read(&mut self) {
            panic!("not used by the error job tests")
        }
        fn disables_network_quality_estimation(&self) -> bool {
            false
        }
        fn notify_certificate_requested(&mut self, _cert_request_info: &SSLCertRequestInfo) {
            panic!("not used by the error job tests")
        }
        fn notify_platform_local_network_access_permission_required(&mut self) {
            panic!("not used by the error job tests")
        }
        fn notify_ssl_certificate_error(
            &mut self,
            _net_error: Error,
            _ssl_info: &SSLInfo,
            _fatal: bool,
        ) {
            panic!("not used by the error job tests")
        }
        fn notify_connected(
            &mut self,
            _info: &TransportInfo,
            _callback: CompletionOnceCallback,
        ) -> i32 {
            panic!("not used by the error job tests")
        }
        fn can_set_cookie(
            &self,
            _cookie: &CanonicalCookie,
            _options: &mut CookieOptions,
            _inclusion_status: &mut CookieInclusionStatus,
        ) -> bool {
            panic!("not used by the error job tests")
        }
        fn on_headers_complete(&mut self) {
            panic!("not used by the error job tests")
        }
        fn notify_auth_required(&mut self, _auth_info: AuthChallengeInfo) {
            panic!("not used by the error job tests")
        }
        fn retry_with_storage_access(&mut self) {
            panic!("not used by the error job tests")
        }
        fn received_redirect(&mut self, _redirect_info: RedirectInfo) {
            panic!("not used by the error job tests")
        }
        /// Records the error. The job is checked to be free: the notification
        /// must not hold its borrow.
        fn notify_response_started(&mut self, net_error: Error) {
            let mut free = false;
            let mut base_present = false;
            if let Some(job) = self.job.upgrade() {
                if let Ok(mut job) = job.try_borrow_mut() {
                    free = true;
                    base_present = job.job().is_some();
                }
            }
            self.job_free_during_notify.push(free);
            self.base_job_present_during_notify.push(base_present);
            self.started.push(net_error);
            if self.kill_on_notify {
                if let Some(job) = self.job.upgrade() {
                    job.borrow_mut().kill();
                }
            }
        }
        fn notify_read_completed(&mut self, _bytes_read: i32) {
            panic!("not used by the error job tests")
        }
        fn on_call_to_delegate(&mut self, _event_type: NetLogEventType) {
            panic!("not used by the error job tests")
        }
        fn on_call_to_delegate_complete(&mut self) {
            panic!("not used by the error job tests")
        }
    }

    /// A task runner that keeps the posted tasks, so that a test decides when
    /// they run.
    #[derive(Default)]
    struct FakeRunner {
        tasks: RefCell<Vec<OnceClosure>>,
    }

    impl SequencedTaskRunner for FakeRunner {
        fn post_task(&self, task: OnceClosure) {
            self.tasks.borrow_mut().push(task);
        }
    }

    impl FakeRunner {
        fn task_count(&self) -> usize {
            self.tasks.borrow().len()
        }

        /// Runs the first posted task, the one that was posted first.
        fn run_first(&self) {
            let task = {
                let mut tasks = self.tasks.borrow_mut();
                if tasks.is_empty() {
                    return;
                }
                tasks.remove(0)
            };
            task();
        }
    }

    struct Fixture {
        request: Rc<RefCell<FakeRequest>>,
        runner: Rc<FakeRunner>,
        /// The priorities that the job asked its runner for.
        asked: Rc<RefCell<Vec<RequestPriority>>>,
        job: Rc<RefCell<URLRequestErrorJob>>,
    }

    fn fixture(priority: RequestPriority, error: Error) -> Fixture {
        let request = Rc::new(RefCell::new(FakeRequest::new(priority)));
        let runner = Rc::new(FakeRunner::default());
        let asked = Rc::new(RefCell::new(Vec::new()));
        let task_runner_for_priority: TaskRunnerForPriority = {
            let runner = Rc::clone(&runner);
            let asked = Rc::clone(&asked);
            Rc::new(move |priority: RequestPriority| {
                asked.borrow_mut().push(priority);
                Rc::clone(&runner) as Rc<dyn SequencedTaskRunner>
            })
        };
        let dyn_request: Rc<RefCell<dyn URLRequest>> = request.clone();
        let job =
            URLRequestErrorJob::new(Rc::downgrade(&dyn_request), error, task_runner_for_priority);
        request.borrow_mut().job = Rc::downgrade(&job);
        Fixture {
            request,
            runner,
            asked,
            job,
        }
    }

    #[test]
    fn start_posts_start_async_on_the_runner_of_the_priority() {
        let fixture = fixture(RequestPriority::Highest, ERR_FAILED);

        fixture.job.borrow().start();

        assert_eq!(*fixture.asked.borrow(), vec![RequestPriority::Highest]);
        assert_eq!(fixture.runner.task_count(), 1);
        assert!(fixture.request.borrow().started.is_empty());
    }

    #[test]
    fn kill_before_start_async_runs_drops_it() {
        let fixture = fixture(RequestPriority::Medium, ERR_FAILED);
        fixture.job.borrow().start();

        fixture.job.borrow_mut().kill();
        // The first task is the StartAsync posted by `start`. It does nothing,
        // so the request is not told about ERR_FAILED.
        fixture.runner.run_first();

        assert!(!fixture.request.borrow().started.contains(&ERR_FAILED));
    }

    #[test]
    fn start_async_reports_the_error_through_notify_start_error() {
        let fixture = fixture(RequestPriority::Medium, ERR_FAILED);
        fixture.job.borrow().start();

        fixture.runner.run_first();

        assert_eq!(fixture.request.borrow().started, vec![ERR_FAILED]);
        // The job was free while the request was notified.
        assert_eq!(fixture.request.borrow().job_free_during_notify, vec![true]);
    }

    /// The request can reach the job during the notification: the job is
    /// borrowable, its base job is out, and a kill from the notification is
    /// applied when the notification returns.
    #[test]
    fn request_can_reach_the_job_during_the_notification() {
        let fixture = fixture(RequestPriority::Medium, ERR_FAILED);
        fixture.job.borrow().start();
        fixture.request.borrow_mut().kill_on_notify = true;

        fixture.runner.run_first();

        assert_eq!(fixture.request.borrow().started, vec![ERR_FAILED]);
        assert_eq!(fixture.request.borrow().job_free_during_notify, vec![true]);
        assert_eq!(
            fixture.request.borrow().base_job_present_during_notify,
            vec![false]
        );
        // The base job is back after the notification.
        assert!(fixture.job.borrow_mut().job().is_some());
    }

    #[test]
    fn start_async_with_ok_reports_ok() {
        let fixture = fixture(RequestPriority::Idle, OK);
        fixture.job.borrow().start();

        fixture.runner.run_first();

        assert_eq!(fixture.request.borrow().started, vec![OK]);
    }

    #[test]
    fn aborted_error_is_reported_as_given() {
        let fixture = fixture(RequestPriority::Idle, ERR_ABORTED);
        fixture.job.borrow().start();

        fixture.runner.run_first();

        assert_eq!(fixture.request.borrow().started, vec![ERR_ABORTED]);
    }

    /// Each posted task reports the error once. Two starts post two tasks, and
    /// each task reports once.
    #[test]
    fn each_posted_start_async_reports_once() {
        let fixture = fixture(RequestPriority::Low, ERR_FAILED);
        fixture.job.borrow().start();
        fixture.runner.run_first();
        fixture.job.borrow().start();
        fixture.runner.run_first();
        assert_eq!(
            fixture.request.borrow().started,
            vec![ERR_FAILED, ERR_FAILED]
        );
    }
}
