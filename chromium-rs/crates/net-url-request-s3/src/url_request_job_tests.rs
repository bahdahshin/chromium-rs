// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `URLRequestJob` with a fake request and a fake subclass. The C++
//! tests of the class need `URLRequest` and an HTTP transaction, so these are
//! not ports of them.

use std::collections::VecDeque;
use std::panic::{catch_unwind, AssertUnwindSafe};

use super::*;
use net_base_s4::io_buffer::IOBufferWithSize;
use net_http_s1::http_response_headers::ResponseHeadersDeps;
use net_http_s1::http_status_code::HttpStatusCode;
use net_http_s4::external::OnceClosure;
use url_4::component::Component;
use url_parse_s1::gurl;
use url_s1::canon_internal::CanonChar;
use url_s1::canonicalizers::OtherCanonicalizers;
use url_s1::parsed::Parsed;
use url_s1::url_canon::{
    CanonHostInfo, CanonMode, CanonOutput, CharsetConverter, Replacements, SchemeType,
};

/// The calls that the fakes got, in order.
type Log = Rc<RefCell<Vec<String>>>;

struct HeaderDeps;

impl ResponseHeadersDeps for HeaderDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }
    fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }
    fn parse_content_type(
        &self,
        _value: &[u8],
        _mime_type: &mut Vec<u8>,
        _charset: &mut Vec<u8>,
        _had_charset: &mut bool,
    ) {
    }
    fn cache_control_immutable_enabled(&self) -> bool {
        false
    }
    fn record_enumeration(
        &self,
        _histogram: &str,
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }
}

/// The URL functions of `Url`, and what a redirect needs besides.
struct Deps;

impl OtherCanonicalizers for Deps {
    fn canonicalize_path<T: CanonChar>(
        &self,
        path: Option<&[T]>,
        canon_mode: CanonMode,
        output: &mut CanonOutput,
        out_path: &mut Component,
    ) -> bool {
        Url::default().canonicalize_path(path, canon_mode, output, out_path)
    }

    fn canonicalize_file_host<T: CanonChar>(
        &self,
        spec: &[T],
        host: &Component,
        output: &mut CanonOutput,
        out_host: &mut Component,
    ) -> bool {
        Url::default().canonicalize_file_host(spec, host, output, out_host)
    }

    fn canonicalize_non_special_host<T: CanonChar>(
        &self,
        spec: &[T],
        host: &Component,
        output: &mut CanonOutput,
        out_host: &mut Component,
    ) -> bool {
        Url::default().canonicalize_non_special_host(spec, host, output, out_host)
    }

    fn canonicalize_standard_url<T: CanonChar>(
        &self,
        spec: &[T],
        parsed: &Parsed,
        scheme_type: SchemeType,
        query_converter: Option<&mut dyn CharsetConverter>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool {
        Url::default().canonicalize_standard_url(
            spec,
            parsed,
            scheme_type,
            query_converter,
            output,
            new_parsed,
        )
    }
}

impl UrlFunctions for Deps {
    fn extract_scheme<T: CanonChar>(&self, spec: &[T], scheme: &mut Component) -> bool {
        UrlFunctions::extract_scheme(&Url::default(), spec, scheme)
    }

    fn parse_file_url<T: CanonChar>(&self, spec: &[T]) -> Parsed {
        Url::default().parse_file_url(spec)
    }

    fn parse_file_system_url<T: CanonChar>(&self, spec: &[T]) -> Parsed {
        Url::default().parse_file_system_url(spec)
    }

    fn parse_standard_url<T: CanonChar>(&self, spec: &[T]) -> Parsed {
        Url::default().parse_standard_url(spec)
    }

    fn parse_non_special_url_internal<T: CanonChar>(
        &self,
        spec: &[T],
        trim_path_end: bool,
    ) -> Parsed {
        Url::default().parse_non_special_url_internal(spec, trim_path_end)
    }

    fn parse_path_url<T: CanonChar>(&self, spec: &[T], trim_path_end: bool) -> Parsed {
        Url::default().parse_path_url(spec, trim_path_end)
    }

    fn is_relative_url<T: CanonChar>(
        &self,
        base_spec: &[u8],
        base_parsed: &Parsed,
        relative: &[T],
        is_base_hierarchical: bool,
        is_relative: &mut bool,
        relative_component: &mut Component,
    ) -> bool {
        UrlFunctions::is_relative_url(
            &Url::default(),
            base_spec,
            base_parsed,
            relative,
            is_base_hierarchical,
            is_relative,
            relative_component,
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn resolve_relative_url<T: CanonChar>(
        &self,
        base_spec: &[u8],
        base_parsed: &Parsed,
        is_base_file: bool,
        relative: &[T],
        relative_component: Component,
        charset_converter: Option<&mut dyn CharsetConverter>,
        output: &mut CanonOutput,
        output_parsed: &mut Parsed,
    ) -> bool {
        UrlFunctions::resolve_relative_url(
            &Url::default(),
            base_spec,
            base_parsed,
            is_base_file,
            relative,
            relative_component,
            charset_converter,
            output,
            output_parsed,
        )
    }

    fn canonicalize_ip_address<T: CanonChar>(
        &self,
        host_view: &[T],
        output: &mut CanonOutput,
        host_info: &mut CanonHostInfo,
    ) {
        Url::default().canonicalize_ip_address(host_view, output, host_info)
    }

    fn parsed_length(&self, parsed: &Parsed) -> i32 {
        Url::default().parsed_length(parsed)
    }

    fn parsed_count_characters_before_ref(&self, parsed: &Parsed) -> i32 {
        Url::default().parsed_count_characters_before_ref(parsed)
    }

    fn parsed_get_content(&self, parsed: &Parsed) -> Component {
        Url::default().parsed_get_content(parsed)
    }

    fn default_port_for_scheme<T: CanonChar>(&self, scheme: &[T]) -> i32 {
        Url::default().default_port_for_scheme(scheme)
    }

    fn extract_file_name<T: CanonChar>(
        &self,
        spec: &[T],
        path: &Component,
        file_component: &mut Component,
    ) {
        Url::default().extract_file_name(spec, path, file_component)
    }
    #[allow(clippy::too_many_arguments)]
    fn replace_standard_url<T: CanonChar>(
        &self,
        base: &[u8],
        base_parsed: &Parsed,
        replacements: &Replacements<'_, T>,
        scheme_type: SchemeType,
        charset_converter: Option<&mut dyn CharsetConverter>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool {
        Url::default().replace_standard_url(
            base,
            base_parsed,
            replacements,
            scheme_type,
            charset_converter,
            output,
            new_parsed,
        )
    }
}
impl RedirectInfoDeps for Deps {
    fn compute_referrer_for_policy(
        &self,
        policy: ReferrerPolicy,
        referrer: &GURL,
        destination: &GURL,
    ) -> GURL {
        compute_referrer_for_policy(self, policy, referrer, destination, None)
    }
    fn site_for_cookies_from_url(&self, _url: &GURL) -> SiteForCookies {
        SiteForCookies::default()
    }
}

struct Request {
    log: Log,
    url: GURL,
    site_for_cookies: SiteForCookies,
    upgrade_if_insecure: bool,
    headers: Option<Arc<HttpResponseHeaders>>,
    redirect_limit: i32,
    status: Error,
    info: HttpResponseInfo,
    estimator: bool,
    disables_estimation: bool,
    connected: Option<CompletionOnceCallback>,
}

impl Request {
    fn call(&self, what: impl Into<String>) {
        self.log.borrow_mut().push(what.into());
    }
}

impl URLRequest for Request {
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
        FirstPartyURLPolicy::NeverChangeUrl
    }
    fn referrer_policy(&self) -> ReferrerPolicy {
        ReferrerPolicy::NeverClear
    }
    fn referrer(&self) -> &[u8] {
        b"https://referrer.test/page"
    }
    fn initiator(&self) -> Option<&Origin> {
        None
    }
    fn upgrade_if_insecure(&self) -> bool {
        self.upgrade_if_insecure
    }
    fn priority(&self) -> RequestPriority {
        RequestPriority::Medium
    }
    fn response_headers(&self) -> Option<&HttpResponseHeaders> {
        self.headers.as_deref()
    }
    fn redirect_limit(&self) -> i32 {
        self.redirect_limit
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
        self.call(format!("pending: {is_pending}"));
    }
    fn response_info(&mut self) -> &mut HttpResponseInfo {
        &mut self.info
    }
    fn set_proxy_chain(&mut self, _proxy_chain: ProxyChain) {
        self.call("proxy chain");
    }
    fn net_log(&self) -> NetLogWithSource<'_> {
        NetLogWithSource::default()
    }
    fn now(&self) -> Time {
        Time::MAX
    }
    fn has_network_quality_estimator(&self) -> bool {
        self.estimator
    }
    fn notify_headers_received(&mut self) {
        self.call("estimator: headers");
    }
    fn notify_bytes_read(&mut self) {
        self.call("estimator: bytes");
    }
    fn disables_network_quality_estimation(&self) -> bool {
        self.disables_estimation
    }
    fn notify_certificate_requested(&mut self, _cert_request_info: &SSLCertRequestInfo) {}
    fn notify_platform_local_network_access_permission_required(&mut self) {
        self.call("local network access");
    }
    fn notify_ssl_certificate_error(&mut self, _error: Error, _info: &SSLInfo, _fatal: bool) {}
    fn notify_connected(&mut self, info: &TransportInfo, callback: CompletionOnceCallback) -> i32 {
        self.call(format!("connected: {:?}", info.accept_ch_frame));
        self.connected = Some(callback);
        ERR_IO_PENDING
    }
    fn can_set_cookie(
        &self,
        _cookie: &CanonicalCookie,
        _options: &mut CookieOptions,
        _inclusion_status: &mut CookieInclusionStatus,
    ) -> bool {
        true
    }
    fn on_headers_complete(&mut self) {
        self.call("headers complete");
    }
    fn notify_auth_required(&mut self, auth_info: AuthChallengeInfo) {
        self.call(format!("auth: {}", auth_info.scheme));
    }
    fn retry_with_storage_access(&mut self) {
        self.call("retry");
    }
    fn received_redirect(&mut self, info: RedirectInfo) {
        self.call(format!(
            "redirect: {} {} {} upgraded: {}",
            info.status_code,
            String::from_utf8_lossy(info.new_url.spec()),
            String::from_utf8_lossy(&info.new_referrer),
            info.insecure_scheme_was_upgraded
        ));
    }
    fn notify_response_started(&mut self, net_error: Error) {
        self.call(format!("started: {net_error}"));
    }
    fn notify_read_completed(&mut self, bytes_read: i32) {
        self.call(format!("read completed: {bytes_read}"));
    }
    fn on_call_to_delegate(&mut self, _event_type: NetLogEventType) {}
    fn on_call_to_delegate_complete(&mut self) {}
}

/// What the subclass does. A raw read takes the next result of `reads`.
struct Hooks {
    log: Log,
    reads: VecDeque<i32>,
    needs_auth: bool,
    challenge: Option<AuthChallengeInfo>,
    needs_retry: bool,
    safe_redirect: bool,
    /// `SetUpSourceStream` returns null.
    no_stream: bool,
}

impl Hooks {
    fn call(&self, what: &str) {
        self.log.borrow_mut().push(what.to_string());
    }
}

impl URLRequestJobHooks for Hooks {
    fn start(&mut self) {}
    fn read_raw_data(&mut self, _buf: Rc<dyn IOBuffer>, _buf_size: i32) -> i32 {
        self.reads.pop_front().unwrap_or(0)
    }
    fn done_reading(&mut self) {
        self.call("done reading");
    }
    fn done_reading_redirect_response(&mut self) {
        self.call("done reading redirect");
    }
    fn done_reading_retry_response(&mut self) {
        self.call("done reading retry");
    }
    fn set_up_source_stream(&mut self) -> Option<Option<Box<dyn SourceStream>>> {
        self.no_stream.then_some(None)
    }
    fn get_response_info(&mut self, _info: &mut HttpResponseInfo) {
        self.call("response info");
    }
    fn is_safe_redirect(&self, _location: &GURL) -> bool {
        self.safe_redirect
    }
    fn needs_auth(&self) -> bool {
        self.needs_auth
    }
    fn get_auth_challenge_info(&mut self) -> Option<AuthChallengeInfo> {
        self.challenge.take()
    }
    fn needs_retry_with_storage_access(&self) -> bool {
        self.needs_retry
    }
}

#[derive(Default)]
struct Tasks(RefCell<VecDeque<OnceClosure>>);

impl SequencedTaskRunner for Tasks {
    fn post_task(&self, task: OnceClosure) {
        self.0.borrow_mut().push_back(task);
    }
}

struct Test {
    log: Log,
    request: Rc<RefCell<Request>>,
    hooks: Rc<RefCell<Hooks>>,
    tasks: Rc<Tasks>,
    job: URLRequestJob,
}

impl Test {
    /// A job for a response with these headers, or with none.
    fn new(headers: Option<&str>) -> Self {
        let log = Log::default();
        let headers = headers.map(|text| {
            HttpResponseHeaders::try_to_create(&HeaderDeps, text.as_bytes())
                .expect("the headers are valid")
        });
        let request = Rc::new(RefCell::new(Request {
            log: log.clone(),
            url: gurl("https://a.test/start#part"),
            site_for_cookies: SiteForCookies::default(),
            upgrade_if_insecure: false,
            headers,
            redirect_limit: 20,
            status: ERR_IO_PENDING,
            info: HttpResponseInfo::default(),
            estimator: false,
            disables_estimation: false,
            connected: None,
        }));
        let hooks = Rc::new(RefCell::new(Hooks {
            log: log.clone(),
            reads: VecDeque::new(),
            needs_auth: false,
            challenge: None,
            needs_retry: false,
            safe_redirect: true,
            no_stream: false,
        }));
        let tasks = Rc::new(Tasks::default());
        let as_dyn: Rc<RefCell<dyn URLRequest>> = request.clone();
        let runner = tasks.clone();
        let job = URLRequestJob::new(
            Rc::downgrade(&as_dyn),
            hooks.clone(),
            Rc::new(move |priority| {
                assert_eq!(priority, RequestPriority::Medium);
                runner.clone()
            }),
        );
        Self {
            log,
            request,
            hooks,
            tasks,
            job,
        }
    }

    /// A job whose response has started, with the results of its raw reads.
    fn started(reads: &[i32]) -> Self {
        let mut test = Self::new(None);
        test.hooks.borrow_mut().reads = reads.iter().copied().collect();
        test.job.notify_headers_complete(&Deps);
        assert_eq!(
            test.take_log(),
            ["response info", "headers complete", "started: 0"]
        );
        test
    }

    fn read(&mut self) -> i32 {
        self.job.read(Rc::new(IOBufferWithSize::new(100)), 100)
    }

    fn take_log(&self) -> Vec<String> {
        std::mem::take(&mut self.log.borrow_mut())
    }

    fn run_tasks(&self) {
        while let Some(task) = self.pop_task() {
            task();
        }
    }

    fn pop_task(&self) -> Option<OnceClosure> {
        self.tasks.0.borrow_mut().pop_front()
    }
}

#[test]
fn synchronous_reads() {
    let mut test = Test::started(&[10, 5, 0]);
    assert!(test.job.has_response_started());
    assert_eq!(test.request.borrow().status, OK);
    assert_eq!(test.request.borrow().info.response_time, Time::MAX);
    assert_eq!(test.request.borrow().info.original_response_time, Time::MAX);
    assert_eq!(test.read(), 10);
    assert_eq!(test.read(), 5);
    assert!(!test.job.is_done());
    assert!(test.take_log().is_empty());
    assert_eq!(test.read(), 0);
    // The caller of `read` notifies the request.
    assert!(test.job.is_done());
    test.run_tasks();
    assert_eq!(test.take_log(), ["done reading", "pending: false"]);
    assert_eq!(test.job.prefilter_bytes_read(), 15);
    assert_eq!(test.job.postfilter_bytes_read(), 15);
    // Nothing is left to cancel.
    test.job.kill();
    test.run_tasks();
    assert!(test.take_log().is_empty());
    assert_eq!(test.request.borrow().status, OK);
}

#[test]
fn asynchronous_reads() {
    let mut test = Test::started(&[ERR_IO_PENDING; 2]);
    assert_eq!(test.read(), ERR_IO_PENDING);
    assert_eq!(test.job.prefilter_bytes_read(), 0);
    test.job.read_raw_data_complete(7);
    assert_eq!(test.take_log(), ["read completed: 7"]);
    assert_eq!(test.job.prefilter_bytes_read(), 7);
    assert_eq!(test.job.postfilter_bytes_read(), 7);
    assert_eq!(test.read(), ERR_IO_PENDING);
    test.job.read_raw_data_complete(0);
    assert_eq!(
        test.take_log(),
        ["done reading", "pending: false", "read completed: 0"]
    );
    assert!(test.job.is_done());
}

#[test]
fn read_errors() {
    // The caller of a synchronous read reports the error.
    let mut test = Test::started(&[ERR_UNEXPECTED]);
    assert_eq!(test.read(), ERR_UNEXPECTED);
    test.run_tasks();
    assert_eq!(test.take_log(), ["pending: false"]);
    assert_eq!(test.request.borrow().status, ERR_UNEXPECTED);

    // An asynchronous one is reported in a posted task.
    let mut test = Test::started(&[ERR_IO_PENDING]);
    assert_eq!(test.read(), ERR_IO_PENDING);
    test.job.read_raw_data_complete(ERR_UNEXPECTED);
    assert_eq!(test.take_log(), ["pending: false"]);
    test.run_tasks();
    assert_eq!(test.take_log(), ["read completed: -1"]);
    assert_eq!(test.request.borrow().status, ERR_UNEXPECTED);
}

#[test]
fn kill_cancels_a_read() {
    let mut test = Test::started(&[ERR_IO_PENDING]);
    assert_eq!(test.read(), ERR_IO_PENDING);
    test.job.kill();
    assert_eq!(test.request.borrow().status, ERR_ABORTED);
    assert_eq!(test.take_log(), ["pending: false"]);
    // The late result does not reach the request.
    test.job.read_raw_data_complete(7);
    assert!(test.take_log().is_empty());
    assert_eq!(test.job.postfilter_bytes_read(), 0);
    test.run_tasks();
    assert_eq!(test.take_log(), ["read completed: -1"]);
}

#[test]
fn kill_or_drop_cancels_the_posted_task() {
    for kill in [true, false] {
        let mut test = Test::new(None);
        // Killed before the response starts: the task will report the error.
        test.job.kill();
        let task = test.pop_task().expect("the job posted a task");
        assert_eq!(test.take_log(), ["pending: false"]);
        if kill {
            test.job.kill();
        } else {
            drop(test.job);
        }
        task();
        assert!(test.log.borrow().is_empty());
        assert!(test.tasks.0.borrow().is_empty());
    }
    let mut test = Test::new(None);
    test.job.kill();
    test.run_tasks();
    assert_eq!(test.take_log(), ["pending: false", "started: -3"]);
    assert!(test.job.has_response_started());
}

#[test]
fn the_request_may_be_gone() {
    let mut test = Test::started(&[ERR_IO_PENDING]);
    assert_eq!(test.read(), ERR_IO_PENDING);
    let Test {
        request, mut job, ..
    } = test;
    drop(request);
    assert!(job.request().is_none());
    job.read_raw_data_complete(7);
    job.notify_headers_complete(&Deps);
    job.notify_start_error(ERR_UNEXPECTED);
    assert_eq!(job.read(Rc::new(IOBufferWithSize::new(1)), 1), ERR_ABORTED);
    job.kill();
}

#[test]
fn network_quality_estimator() {
    for (estimator, disables, expected) in [
        (true, false, vec!["estimator: headers", "estimator: bytes"]),
        (true, true, vec![]),
        (false, false, vec![]),
    ] {
        let mut test = Test::started(&[1, 2]);
        test.request.borrow_mut().estimator = estimator;
        test.request.borrow_mut().disables_estimation = disables;
        assert_eq!(test.read(), 1);
        assert_eq!(test.read(), 2);
        assert_eq!(test.take_log(), expected);
    }
}

#[test]
fn start_error() {
    let mut test = Test::new(None);
    test.job.notify_start_error(ERR_UNEXPECTED);
    assert_eq!(test.take_log(), ["response info", "started: -9"]);
    assert!(test.job.has_response_started());
    // The response is handled, so late headers change nothing.
    test.job.notify_headers_complete(&Deps);
    test.job.notify_final_headers_received();
    assert!(test.take_log().is_empty());
}

#[test]
fn source_stream_error() {
    let mut test = Test::new(None);
    test.hooks.borrow_mut().no_stream = true;
    test.job.notify_final_headers_received();
    assert_eq!(
        test.take_log(),
        [format!("started: {ERR_CONTENT_DECODING_INIT_FAILED}")]
    );
}

#[test]
fn content_length() {
    for (header, preset, expected) in [
        ("Content-Length: 30\n", -1, 30),
        ("Content-Length: 30\n", 12, 12),
        ("Content-Length: -30\n", -1, -1),
        ("Content-Length: 9223372036854775807\n", -1, i64::MAX),
        ("Content-Length: 99999999999999999999\n", -1, -1),
        ("", -1, -1),
    ] {
        let mut test = Test::new(Some(&format!("HTTP/1.1 200 OK\n{header}\n")));
        test.job.set_expected_content_size(preset);
        test.job.notify_headers_complete(&Deps);
        assert_eq!(test.job.expected_content_size(), expected, "{header}");
    }
}

fn redirect_to(location: &str) -> Test {
    Test::new(Some(&format!(
        "HTTP/1.1 302 Found\nLocation: {location}\n\n"
    )))
}

#[test]
fn redirects() {
    for (location, upgrade, expected) in [
        (
            "/next",
            false,
            "redirect: 302 https://a.test/next#part https://referrer.test/page upgraded: false",
        ),
        (
            "http://b.test/#other",
            false,
            "redirect: 302 http://b.test/#other https://referrer.test/page upgraded: false",
        ),
        (
            "http://b.test/",
            true,
            "redirect: 302 https://b.test/#part https://referrer.test/page upgraded: true",
        ),
    ] {
        let mut test = redirect_to(location);
        test.request.borrow_mut().upgrade_if_insecure = upgrade;
        test.job.notify_headers_complete(&Deps);
        assert_eq!(
            test.take_log(),
            [
                "response info",
                "headers complete",
                "done reading redirect",
                expected
            ]
        );
        assert!(!test.job.has_response_started());
        assert!(!test.job.is_done());
    }
}

#[test]
fn redirects_that_fail() {
    let check = |mut test: Test, error: Error| {
        test.job.notify_headers_complete(&Deps);
        assert!(test.job.is_done());
        test.run_tasks();
        assert_eq!(
            test.take_log(),
            [
                "response info",
                "headers complete",
                "done reading redirect",
                "pending: false",
                &format!("started: {error}")
            ]
        );
        assert_eq!(test.request.borrow().status, error);
    };
    let test = redirect_to("/next");
    test.request.borrow_mut().redirect_limit = 0;
    check(test, ERR_TOO_MANY_REDIRECTS);
    check(redirect_to("https://[bad/"), ERR_INVALID_REDIRECT);
    let test = redirect_to("/next");
    test.hooks.borrow_mut().safe_redirect = false;
    check(test, ERR_UNSAFE_REDIRECT);
}

#[test]
fn auth() {
    let challenge = AuthChallengeInfo {
        scheme: "basic".to_string(),
        ..Default::default()
    };
    let mut test = Test::new(None);
    test.hooks.borrow_mut().needs_auth = true;
    test.hooks.borrow_mut().challenge = Some(challenge);
    test.job.notify_headers_complete(&Deps);
    assert_eq!(
        test.take_log(),
        ["response info", "headers complete", "auth: basic"]
    );
    // `CancelAuth` posts this.
    test.job.notify_final_headers_received();
    assert_eq!(test.take_log(), ["started: 0"]);

    // A 401 without a challenge is a normal response.
    let mut test = Test::new(None);
    test.hooks.borrow_mut().needs_auth = true;
    test.job.notify_headers_complete(&Deps);
    assert_eq!(
        test.take_log(),
        ["response info", "headers complete", "started: 0"]
    );
}

#[test]
fn a_redirect_that_needs_auth_panics() {
    let mut test = redirect_to("/next");
    test.hooks.borrow_mut().needs_auth = true;
    let result = catch_unwind(AssertUnwindSafe(|| test.job.notify_headers_complete(&Deps)));
    assert!(result.is_err());
}

#[test]
fn retry_with_storage_access() {
    let mut test = redirect_to("/next");
    test.hooks.borrow_mut().needs_retry = true;
    test.job.notify_headers_complete(&Deps);
    assert_eq!(
        test.take_log(),
        [
            "response info",
            "headers complete",
            "done reading retry",
            "retry"
        ]
    );
}

#[test]
fn connected() {
    let test = Test::new(None);
    let result = Rc::new(Cell::new(1));
    let out = result.clone();
    let info = TransportInfo {
        accept_ch_frame: b"ch".to_vec(),
        ..Default::default()
    };
    let returned = test
        .job
        .notify_connected(&info, Box::new(move |value| out.set(value)));
    assert_eq!(returned, ERR_IO_PENDING);
    assert_eq!(test.take_log(), ["connected: [99, 104]"]);
    let callback = test.request.borrow_mut().connected.take();
    callback.expect("the request keeps the callback")(OK);
    assert_eq!(result.get(), OK);
}
