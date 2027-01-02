// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/devtools/protocol/devtools_network_resource_loader`: loads a
//! network resource for DevTools and passes the body to a call-back once the
//! loading has completed. The body is passed as bytes.
//!
//! The loader is owned by its caller, as the C++ `unique_ptr` is. Its
//! `SimpleURLLoader` and its stream consumer point back to it through a `Weak`
//! reference, so that nothing keeps it alive after the caller drops it, and
//! dropping it cancels the request.
//!
//! The C++ `ResourceRequest` is not copied for the loader: it is moved into it,
//! since the C++ member is only read once, to make that copy.
//!
//! The headers that the call-back gets are parsed with the response headers
//! dependencies of this module, which do not parse dates or content types (see
//! [`HeadersDeps`]).

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::Time;
use chromium_mojom::bindings::{PendingReceiver, PendingRemote, Remote};
use chromium_mojom::services::network::public::mojom::fetch_api::{
    CredentialsMode, RedirectMode, RequestMode,
};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_base_s2::load_flags::LOAD_BYPASS_CACHE;
use net_base_s2::net_error_list::{Error, ERR_BLOCKED_BY_CSP};
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_extras_s1::redirect_info::RedirectInfo;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use services_network_s3::simple_url_loader_stream_consumer::SimpleURLLoaderStreamConsumer;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::{RedirectCallback, SimpleURLLoader};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// The traffic annotation text of `DefineNetworkTrafficAnnotation`. The Rust
/// annotation ignores it, as the C++ one does not use it at run time.
const TRAFFIC_ANNOTATION_PROTO: &str = r#"
        semantics {
          sender: "Developer Tools via CDP"
          description:
            "When user opens Developer Tools, the browser may fetch additional "
            "resources from the network to enrich the debugging experience "
            "(e.g. source map resources)."
          trigger: "User opens Developer Tools to debug a web page."
          data: "Any resources requested by Developer Tools."
          destination: WEBSITE
        }
        policy {
          cookies_allowed: YES
          cookies_store: "user"
          setting:
            "It's not possible to disable this feature from settings."
          chrome_policy {
            DeveloperToolsAvailability {
              policy_options {mode: MANDATORY}
              DeveloperToolsAvailability: 2
            }
          }
        }"#;

/// `DevToolsNetworkResourceLoader::CompletionCallback`. It gets the loader, the
/// response headers (`None` if there are none), whether the loading succeeded,
/// the network error, and the body.
///
/// The loader is a handle to the same loader as the one that was created, so
/// [`DevToolsNetworkResourceLoader::is_same_loader`] compares them.
pub type CompletionCallback = Box<
    dyn FnOnce(&DevToolsNetworkResourceLoader, Option<&HttpResponseHeaders>, bool, Error, Vec<u8>),
>;

/// `DevToolsNetworkResourceLoader::RedirectCheckCallback`: returns whether the
/// redirect may be followed.
pub type RedirectCheckCallback = Rc<dyn Fn(&RedirectInfo) -> bool>;

/// `DevToolsNetworkResourceLoader::Caching`.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caching {
    /// `kBypass`: the request sets `LOAD_BYPASS_CACHE`.
    kBypass,
    /// `kDefault`.
    kDefault,
}

/// `DevToolsNetworkResourceLoader::Credentials`.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Credentials {
    /// `kInclude`: credentials are sent with cross-site requests.
    kInclude,
    /// `kSameSite`: credentials are sent to the same origin only.
    kSameSite,
}

/// The state of one loader. The loader and the target of the stream consumer
/// share it, the target through a `Weak` reference.
///
/// The fields are in the order of the C++ members, so that they are dropped in
/// the C++ order: the content, the callbacks, the factory, then the loader.
struct State {
    /// `content_`: the body so far.
    content: Vec<u8>,
    /// `redirect_check_callback_`.
    redirect_check_callback: Option<RedirectCheckCallback>,
    /// `completion_callback_`. Taken when it runs.
    completion_callback: Option<CompletionCallback>,
    /// `url_loader_factory_`.
    url_loader_factory: Rc<dyn URLLoaderFactory>,
    /// `loader_`. `None` after a redirect is refused.
    loader: Option<Rc<SimpleURLLoader>>,
}

/// `DevToolsNetworkResourceLoader`: a loader of one resource.
pub struct DevToolsNetworkResourceLoader {
    state: Rc<RefCell<State>>,
}

/// `DevToolsNetworkResourceLoader`: the stream consumer of the loader. It holds
/// only a `Weak` reference to the loader's state.
struct StreamTarget {
    state: Weak<RefCell<State>>,
}

/// The URL loader factory that the caller gives as a `mojo::Remote`. It forwards
/// the calls to that remote, as C++ `url_loader_factory_.get()` does.
struct RemoteURLLoaderFactory {
    remote: Remote<dyn URLLoaderFactory>,
}

impl URLLoaderFactory for RemoteURLLoaderFactory {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        self.remote.call(move |factory| {
            factory.create_loader_and_start(
                loader,
                request_id,
                options,
                request,
                client,
                traffic_annotation,
            );
        });
    }

    fn clone(&self, factory: PendingReceiver<dyn URLLoaderFactory>) {
        self.remote.call(move |remote| remote.clone(factory));
    }
}

/// The dependencies of `net::HttpResponseHeaders` for the headers that the
/// call-back gets. The status line and the header lines are parsed. The dates
/// are not parsed, and no content type is parsed, so their values are empty.
/// The cache-control feature is off, and no histogram is recorded.
struct HeadersDeps;

impl ResponseHeadersDeps for HeadersDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn parse_content_type(
        &self,
        _value: &[u8],
        mime_type: &mut Vec<u8>,
        charset: &mut Vec<u8>,
        had_charset: &mut bool,
    ) {
        mime_type.clear();
        charset.clear();
        *had_charset = false;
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

/// The parsed headers of a response, or `None` if it has none.
fn parse_headers(head: &URLResponseHead) -> Option<HttpResponseHeaders> {
    head.headers
        .as_ref()
        .map(|headers| HttpResponseHeaders::new(&HeadersDeps, &headers.headers))
}

/// `DevToolsNetworkResourceLoader::DownloadAsStream`: starts the request, with
/// this loader as the consumer of its body.
fn download_as_stream(
    state: &Rc<RefCell<State>>,
    queue: TaskQueue,
    traffic_annotation: NetworkTrafficAnnotationTag,
    resource_request: ResourceRequest,
) {
    // `content_.erase()`.
    state.borrow_mut().content.clear();
    // The mojom tag holds the same hash, as an unsigned integer.
    let loader = Rc::new(SimpleURLLoader::create(
        queue,
        Box::new(resource_request),
        MutableNetworkTrafficAnnotationTag {
            unique_id_hash_code: traffic_annotation.unique_id_hash_code as u32,
        },
    ));
    let weak = Rc::downgrade(state);
    let redirect_callback: RedirectCallback = Rc::new(
        move |_url_before_redirect: &GURL,
              redirect_info: &RedirectInfo,
              response_head: &URLResponseHead,
              _removed_headers: &mut Vec<String>| {
            if let Some(state) = weak.upgrade() {
                on_redirect(&state, redirect_info, response_head);
            }
        },
    );
    loader.set_redirect_callback(redirect_callback);
    state.borrow_mut().loader = Some(Rc::clone(&loader));
    let factory = Rc::clone(&state.borrow().url_loader_factory);
    let consumer: Rc<RefCell<dyn SimpleURLLoaderStreamConsumer>> =
        Rc::new(RefCell::new(StreamTarget {
            state: Rc::downgrade(state),
        }));
    loader.download_as_stream(Some(factory), consumer);
}

/// `DevToolsNetworkResourceLoader::OnRedirect`. A redirect that the check
/// refuses ends the loading with `ERR_BLOCKED_BY_CSP`, and the loader is reset.
fn on_redirect(
    state: &Rc<RefCell<State>>,
    redirect_info: &RedirectInfo,
    response_head: &URLResponseHead,
) {
    let Some(check) = state.borrow().redirect_check_callback.clone() else {
        return;
    };
    if check(redirect_info) {
        return;
    }
    let response_headers = parse_headers(response_head);
    // `loader_.reset()`. It is dropped after the borrow is released.
    let loader = state.borrow_mut().loader.take();
    drop(loader);
    let callback = state.borrow_mut().completion_callback.take();
    if let Some(callback) = callback {
        let handle = DevToolsNetworkResourceLoader {
            state: Rc::clone(state),
        };
        callback(
            &handle,
            response_headers.as_ref(),
            false,
            ERR_BLOCKED_BY_CSP,
            Vec::new(),
        );
    }
}

/// `DevToolsNetworkResourceLoader::OnDataReceived`: appends the chunk, then
/// resumes the loader.
fn on_data_received(state: &Rc<RefCell<State>>, chunk: &[u8], resume: Box<dyn FnOnce()>) {
    state.borrow_mut().content.extend_from_slice(chunk);
    resume();
}

/// `DevToolsNetworkResourceLoader::OnComplete`: passes the headers, the result,
/// the network error and the body to the call-back.
fn on_complete(state: &Rc<RefCell<State>>, success: bool) {
    let Some(loader) = state.borrow().loader.clone() else {
        return;
    };
    let response_headers = loader.with_response_info(|info| info.and_then(parse_headers));
    let net_error = loader.net_error();
    let content = std::mem::take(&mut state.borrow_mut().content);
    let callback = state.borrow_mut().completion_callback.take();
    if let Some(callback) = callback {
        let handle = DevToolsNetworkResourceLoader {
            state: Rc::clone(state),
        };
        callback(
            &handle,
            response_headers.as_ref(),
            success,
            net_error,
            content,
        );
    }
}

impl SimpleURLLoaderStreamConsumer for StreamTarget {
    fn on_data_received(&mut self, data: &[u8], resume: Box<dyn FnOnce()>) {
        if let Some(state) = self.state.upgrade() {
            on_data_received(&state, data, resume);
        }
    }

    fn on_complete(&mut self, success: bool) {
        if let Some(state) = self.state.upgrade() {
            on_complete(&state, success);
        }
    }

    fn on_retry(&mut self, _start_retry: Box<dyn FnOnce()>) {
        // The loader never enables retries, so it never calls this.
        unreachable!("DevToolsNetworkResourceLoader does not enable retries");
    }
}

impl DevToolsNetworkResourceLoader {
    /// `DevToolsNetworkResourceLoader::Create`: starts loading `gurl`.
    ///
    /// `queue` is the sequence of the loader, which C++ takes from the current
    /// sequence. `origin` is the last committed origin of the frame that the
    /// request is for, as the caller supplies it.
    #[allow(clippy::too_many_arguments)]
    pub fn create(
        queue: TaskQueue,
        url_loader_factory: Remote<dyn URLLoaderFactory>,
        gurl: GURL,
        origin: &Origin,
        site_for_cookies: SiteForCookies,
        caching: Caching,
        include_credentials: Credentials,
        completion_callback: CompletionCallback,
        is_outermost_main_frame: bool,
        redirect_check_callback: Option<RedirectCheckCallback>,
    ) -> Box<Self> {
        let resource_request = ResourceRequest {
            url: gurl,
            request_initiator: Some(origin.clone()),
            site_for_cookies,
            is_outermost_main_frame,
            load_flags: if caching == Caching::kBypass {
                LOAD_BYPASS_CACHE
            } else {
                0
            },
            mode: RequestMode::kNoCors,
            credentials_mode: if include_credentials == Credentials::kInclude {
                CredentialsMode::kInclude
            } else {
                CredentialsMode::kSameOrigin
            },
            redirect_mode: RedirectMode::kFollow,
            ..ResourceRequest::default()
        };

        let traffic_annotation = define_network_traffic_annotation(
            StringLiteralToHash::new("devtools_cdp_network_resource"),
            TRAFFIC_ANNOTATION_PROTO,
        );

        let state = Rc::new(RefCell::new(State {
            content: Vec::new(),
            redirect_check_callback,
            completion_callback: Some(completion_callback),
            url_loader_factory: Rc::new(RemoteURLLoaderFactory {
                remote: url_loader_factory,
            }),
            loader: None,
        }));
        download_as_stream(&state, queue, traffic_annotation, resource_request);
        Box::new(Self { state })
    }

    /// Whether `other` is the same loader as this one. Handles to one loader
    /// are passed to the call-back, so the caller compares them with this.
    pub fn is_same_loader(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.state, &other.state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeTicks;
    use chromium_mojom::bindings::{self, Receiver};
    use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams;
    use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojomHeaders;
    use chromium_mojom::services::network::public::mojom::url_loader::URLRequestRedirectInfo;
    use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
    use net_base_s2::load_flags::LOAD_BYPASS_CACHE as BYPASS;
    use net_base_s2::net_error_list::{
        ERR_BLOCKED_BY_CSP, ERR_FAILED, ERR_HTTP_RESPONSE_CODE_FAILURE, OK,
    };
    use net_cookies_s2::site_for_cookies::SiteForCookies;
    use services_network_s4::url_loader_completion_status::from_error_code;
    use services_network_s7::simple_url_loader::environment::SimpleUrlLoaderEnvironment;
    use services_network_s7::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};
    use std::cell::RefCell;

    /// The watchers of the tests. A watched pipe is ready again on the queue, as
    /// the pipe of a body is when it holds data.
    struct TestWatcher {
        queue: TaskQueue,
        on_ready: Rc<dyn Fn()>,
    }

    impl SimpleWatcher for TestWatcher {
        fn arm_or_notify(&self) {
            let on_ready = Rc::clone(&self.on_ready);
            self.queue.post(move || on_ready());
        }
    }

    struct TestWatchers {
        queue: TaskQueue,
    }

    impl SimpleWatcherFactory for TestWatchers {
        fn watch_consumer(
            &self,
            _pipe: &bindings::DataPipeConsumer,
            on_ready: Rc<dyn Fn()>,
        ) -> Box<dyn SimpleWatcher> {
            Box::new(TestWatcher {
                queue: self.queue.clone(),
                on_ready,
            })
        }

        fn watch_producer(
            &self,
            _pipe: &bindings::DataPipeProducer,
            on_ready: Rc<dyn Fn()>,
        ) -> Box<dyn SimpleWatcher> {
            Box::new(TestWatcher {
                queue: self.queue.clone(),
                on_ready,
            })
        }
    }

    /// The conversion of the request to the mojom request. It carries the URL,
    /// the flags and the modes that this loader sets. The site for cookies and the
    /// initiator are kept in `seen`, since the mojom request is converted from a
    /// request that is not copied here.
    struct TestEnvironment {
        queue: TaskQueue,
        seen: Sites,
    }

    impl SimpleUrlLoaderEnvironment for TestEnvironment {
        fn watcher_factory(&self) -> Rc<dyn SimpleWatcherFactory> {
            Rc::new(TestWatchers {
                queue: self.queue.clone(),
            })
        }

        fn to_mojom_url_request(&self, request: &ResourceRequest) -> Option<URLRequest> {
            self.seen.borrow_mut().push((
                request.site_for_cookies.clone(),
                request.request_initiator.clone(),
            ));
            let mut mojom = URLRequest::default();
            mojom.method = "GET".to_string();
            mojom.url = chromium_mojom::url::mojom::url::Url {
                url: String::from_utf8(request.url.spec().to_vec()).ok()?,
            };
            mojom.load_flags = request.load_flags;
            mojom.mode = request.mode;
            mojom.credentials_mode = request.credentials_mode;
            mojom.redirect_mode = request.redirect_mode;
            Some(mojom)
        }
    }

    /// What the fake server answers for one request.
    #[derive(Clone)]
    enum Reply {
        /// A response with the serialized header block and a body, which
        /// completes with success.
        Response { headers: Vec<u8>, body: Vec<u8> },
        /// A redirect to `to`, with the serialized header block.
        Redirect { to: String, headers: Vec<u8> },
        /// The request fails with `error`, before any response.
        Fail(Error),
    }

    /// The sites and initiators that the loader set for its requests.
    type Sites = Rc<RefCell<Vec<(SiteForCookies, Option<Origin>)>>>;

    /// The answer for a URL and the load flags of its request. The network
    /// stack sets the flags, so a script can answer for what the request sent.
    type Script = dyn Fn(&str, i32) -> Reply;

    /// The serialized header block of a `200 OK` response without headers.
    fn ok_headers() -> Vec<u8> {
        b"HTTP/1.1 200 OK\0\0".to_vec()
    }

    /// The URL of the source map that the tests download. Its body is the bytes
    /// the fake serves: the test data file of the C++ test is not in the tree.
    const SOURCE_MAP_URL: &str = "https://a.com/devtools/source.map";
    const SOURCE_MAP: &[u8] = b"{\"version\":3,\"sources\":[\"a.js\"],\"mappings\":\"AAAA\"}";

    fn source_map_reply() -> Reply {
        Reply::Response {
            headers: ok_headers(),
            body: SOURCE_MAP.to_vec(),
        }
    }

    /// The serialized header block of a redirect to `to`, with status 301.
    fn redirect_reply(to: &str) -> Reply {
        Reply::Redirect {
            to: to.to_owned(),
            headers: format!("HTTP/1.1 301 Moved Permanently\0Location: {to}\0\0").into_bytes(),
        }
    }

    fn head_with(headers: Vec<u8>) -> URLResponseHead {
        URLResponseHead {
            headers: Some(MojomHeaders { headers }),
            ..URLResponseHead::default()
        }
    }

    /// Sends `reply` to the client. A redirect records its target, which
    /// `follow_redirect` loads.
    fn send(
        client: &Remote<dyn URLLoaderClient>,
        reply: Reply,
        redirect_to: &RefCell<Option<String>>,
    ) {
        match reply {
            Reply::Response { headers, body } => {
                let (producer, consumer) = bindings::data_pipe(body.len() + 1);
                assert_eq!(Ok(body.len()), producer.write(&body));
                drop(producer);
                let head = head_with(headers);
                client.call(move |c| c.on_receive_response(head, Some(consumer), None));
                // The completion reports the size of the body that was written.
                let size = u64::try_from(body.len()).unwrap_or(u64::MAX);
                let mut status = from_error_code(OK, TimeTicks::default());
                status.encoded_data_length.size = size;
                status.encoded_body_length.size = size;
                status.decoded_body_length.size = size;
                client.call(move |c| c.on_complete(status));
            }
            Reply::Redirect { to, headers } => {
                let info = RedirectInfo {
                    status_code: 301,
                    new_method: "GET".to_owned(),
                    new_url: url_parse_s1::gurl(&to),
                    ..RedirectInfo::default()
                };
                *redirect_to.borrow_mut() = Some(to);
                let redirect = URLRequestRedirectInfo {
                    native: bindings::NativeValue::new(info),
                };
                let head = head_with(headers);
                client.call(move |c| c.on_receive_redirect(redirect, head));
            }
            Reply::Fail(error) => {
                client.call(move |c| c.on_complete(from_error_code(error, TimeTicks::default())));
            }
        }
    }

    /// The loader that the fake server binds to each request.
    struct ScriptedLoader {
        client: Rc<Remote<dyn URLLoaderClient>>,
        script: Rc<Script>,
        flags: i32,
        redirect_to: RefCell<Option<String>>,
    }

    impl URLLoader for ScriptedLoader {
        fn follow_redirect(
            &self,
            _headers_update_params: HttpRequestHeadersUpdateParams,
            _new_url: Option<chromium_mojom::url::mojom::url::Url>,
        ) {
            let Some(to) = self.redirect_to.borrow_mut().take() else {
                return;
            };
            let reply = (self.script)(&to, self.flags);
            send(&self.client, reply, &self.redirect_to);
        }

        fn set_priority(
            &self,
            _priority: chromium_mojom::services::network::public::mojom::request_priority::RequestPriority,
            _intra_priority_value: i32,
        ) {
        }
    }

    /// The factory of the tests: it answers each request from the script, and
    /// keeps the requests it got and the receivers of its loaders.
    struct ScriptedFactory {
        script: Rc<Script>,
        requests: RefCell<Vec<URLRequest>>,
        loaders: RefCell<Vec<Receiver<dyn URLLoader>>>,
    }

    impl URLLoaderFactory for ScriptedFactory {
        fn create_loader_and_start(
            &self,
            loader: PendingReceiver<dyn URLLoader>,
            _request_id: i32,
            _options: u32,
            request: URLRequest,
            client: PendingRemote<dyn URLLoaderClient>,
            _traffic_annotation: MutableNetworkTrafficAnnotationTag,
        ) {
            let url = request.url.url.clone();
            let flags = request.load_flags;
            self.requests.borrow_mut().push(request);
            let reply = (self.script)(&url, flags);
            let target = Rc::new(ScriptedLoader {
                client: Rc::new(client.bind()),
                script: Rc::clone(&self.script),
                flags,
                redirect_to: RefCell::new(None),
            });
            let redirect_to = RefCell::new(None);
            let client = Rc::clone(&target.client);
            send(&client, reply, &redirect_to);
            // The redirect target is kept by the loader, as the C++ loader keeps
            // its redirect info.
            if let Some(to) = redirect_to.into_inner() {
                *target.redirect_to.borrow_mut() = Some(to);
            }
            let target: Rc<dyn URLLoader> = target;
            self.loaders.borrow_mut().push(loader.bind(target));
        }

        fn clone(&self, _factory: PendingReceiver<dyn URLLoaderFactory>) {}
    }

    /// The response code and the header lines of a completion.
    type Headers = (i32, Vec<(Vec<u8>, Vec<u8>)>);

    /// What the completion call-back saw.
    #[derive(Debug, Default, Clone)]
    struct Seen {
        success: bool,
        error: Option<Error>,
        /// The response code and the header lines, if there were headers.
        headers: Option<Headers>,
        content: Vec<u8>,
    }

    /// The completion call-backs of one run.
    type Completions = Rc<RefCell<Vec<Seen>>>;

    fn recording(completions: &Completions) -> CompletionCallback {
        let completions = Rc::clone(completions);
        Box::new(move |_loader, headers, success, error, content| {
            let headers = headers.map(|headers| {
                let mut lines = Vec::new();
                let mut iter = 0;
                while let Some(line) = headers.enumerate_header_lines(&mut iter) {
                    lines.push(line);
                }
                (headers.response_code(), lines)
            });
            completions.borrow_mut().push(Seen {
                success,
                error: Some(error),
                headers,
                content,
            });
        })
    }

    /// One run of a loader: the queue, the factory, the completions and the
    /// loader itself, which cancels the request when it is dropped.
    struct Run {
        queue: TaskQueue,
        factory: Rc<ScriptedFactory>,
        sites: Sites,
        completions: Completions,
        _receiver: Receiver<dyn URLLoaderFactory>,
        _loader: Box<DevToolsNetworkResourceLoader>,
    }

    /// Starts a loader for `url`, with the answers of `script`.
    fn run(
        script: impl Fn(&str, i32) -> Reply + 'static,
        url: &str,
        caching: Caching,
        redirect_check: Option<RedirectCheckCallback>,
    ) -> Run {
        let queue = TaskQueue::default();
        let sites = Rc::new(RefCell::new(Vec::new()));
        SimpleURLLoader::set_environment(Rc::new(TestEnvironment {
            queue: queue.clone(),
            seen: Rc::clone(&sites),
        }));
        let (pending_remote, pending_receiver) = bindings::pipe::<dyn URLLoaderFactory>(&queue);
        let factory = Rc::new(ScriptedFactory {
            script: Rc::new(script),
            requests: RefCell::default(),
            loaders: RefCell::default(),
        });
        // The receiver keeps the factory alive for the run.
        let receiver = pending_receiver.bind(factory.clone());
        let completions = Completions::default();
        let loader = DevToolsNetworkResourceLoader::create(
            queue.clone(),
            pending_remote.bind(),
            url_parse_s1::gurl(url),
            &tuple_origin(),
            SiteForCookies::default(),
            caching,
            Credentials::kInclude,
            recording(&completions),
            false,
            redirect_check,
        );
        let run = Run {
            queue,
            factory,
            sites,
            completions,
            _receiver: receiver,
            _loader: loader,
        };
        run.queue.run_until_idle();
        run
    }

    /// The factory of the first tests. It records the requests. Its pipes are
    /// kept, so the loader waits for a reply and never gets one; with
    /// `close_pipes` the pipes are dropped, so that the loader sees its
    /// connection end.
    #[derive(Default)]
    struct RecordingFactory {
        requests: RefCell<Vec<URLRequest>>,
        pipes: RefCell<Vec<Box<dyn std::any::Any>>>,
        close_pipes: bool,
    }

    impl URLLoaderFactory for RecordingFactory {
        fn create_loader_and_start(
            &self,
            loader: PendingReceiver<dyn URLLoader>,
            _request_id: i32,
            _options: u32,
            request: URLRequest,
            client: PendingRemote<dyn URLLoaderClient>,
            _traffic_annotation: MutableNetworkTrafficAnnotationTag,
        ) {
            self.requests.borrow_mut().push(request);
            if self.close_pipes {
                drop((loader, client));
            } else {
                self.pipes.borrow_mut().push(Box::new((loader, client)));
            }
        }

        fn clone(&self, _factory: PendingReceiver<dyn URLLoaderFactory>) {}
    }

    /// The factory of the first tests, with the queue that serves it.
    fn factory(
        queue: &TaskQueue,
    ) -> (
        Remote<dyn URLLoaderFactory>,
        Rc<RecordingFactory>,
        Receiver<dyn URLLoaderFactory>,
    ) {
        factory_with(queue, false)
    }

    fn factory_with(
        queue: &TaskQueue,
        close_pipes: bool,
    ) -> (
        Remote<dyn URLLoaderFactory>,
        Rc<RecordingFactory>,
        Receiver<dyn URLLoaderFactory>,
    ) {
        SimpleURLLoader::set_environment(Rc::new(TestEnvironment {
            queue: queue.clone(),
            seen: Rc::default(),
        }));
        let (pending_remote, pending_receiver) = bindings::pipe::<dyn URLLoaderFactory>(queue);
        let recorder = Rc::new(RecordingFactory {
            close_pipes,
            ..RecordingFactory::default()
        });
        let receiver = pending_receiver.bind(recorder.clone());
        (pending_remote.bind(), recorder, receiver)
    }

    fn create(
        queue: &TaskQueue,
        remote: Remote<dyn URLLoaderFactory>,
        caching: Caching,
        credentials: Credentials,
    ) -> Box<DevToolsNetworkResourceLoader> {
        DevToolsNetworkResourceLoader::create(
            queue.clone(),
            remote,
            url_parse_s1::gurl("https://example.com/source.map"),
            &origin(),
            SiteForCookies::default(),
            caching,
            credentials,
            Box::new(|_, _, _, _, _| {}),
            false,
            None,
        )
    }

    #[test]
    fn a_bypass_request_is_sent_with_the_bypass_flag_and_no_cors() {
        let queue = TaskQueue::default();
        let (remote, recorder, _receiver) = factory(&queue);
        let loader = create(&queue, remote, Caching::kBypass, Credentials::kInclude);
        queue.run_until_idle();
        let requests = recorder.requests.borrow();
        assert_eq!(1, requests.len());
        assert_ne!(0, requests[0].load_flags & BYPASS);
        assert_eq!(RequestMode::kNoCors, requests[0].mode);
        assert_eq!(CredentialsMode::kInclude, requests[0].credentials_mode);
        assert_eq!(RedirectMode::kFollow, requests[0].redirect_mode);
        drop(requests);
        drop(loader);
    }

    #[test]
    fn a_default_request_has_no_bypass_flag_and_same_origin_credentials() {
        let queue = TaskQueue::default();
        let (remote, recorder, _receiver) = factory(&queue);
        let loader = create(&queue, remote, Caching::kDefault, Credentials::kSameSite);
        queue.run_until_idle();
        let requests = recorder.requests.borrow();
        assert_eq!(1, requests.len());
        assert_eq!(0, requests[0].load_flags & BYPASS);
        assert_eq!(CredentialsMode::kSameOrigin, requests[0].credentials_mode);
        drop(requests);
        drop(loader);
    }

    #[test]
    fn a_handle_is_the_same_loader_only_as_itself() {
        let queue = TaskQueue::default();
        let (remote, _recorder, _receiver) = factory(&queue);
        let first = create(&queue, remote, Caching::kDefault, Credentials::kSameSite);
        let (remote, _recorder, _receiver) = factory(&queue);
        let second = create(&queue, remote, Caching::kDefault, Credentials::kSameSite);
        assert!(first.is_same_loader(&first));
        assert!(!first.is_same_loader(&second));
    }

    /// The success and body of each completion.
    type Bodies = Rc<RefCell<Vec<(bool, Vec<u8>)>>>;

    #[test]
    fn a_failed_request_completes_with_no_body_and_not_success_on_a_closed_pipe() {
        let queue = TaskQueue::default();
        let (remote, recorder, _receiver) = factory_with(&queue, true);
        let completed: Bodies = Rc::default();
        let seen = Rc::clone(&completed);
        let _loader = DevToolsNetworkResourceLoader::create(
            queue.clone(),
            remote,
            url_parse_s1::gurl("https://example.com/source.map"),
            &origin(),
            SiteForCookies::default(),
            Caching::kDefault,
            Credentials::kSameSite,
            Box::new(move |_, headers, success, _error, content| {
                assert!(headers.is_none());
                seen.borrow_mut().push((success, content));
            }),
            false,
            None,
        );
        queue.run_until_idle();
        assert_eq!(1, recorder.requests.borrow().len());
        let completed = completed.borrow();
        assert_eq!(1, completed.len());
        assert!(!completed[0].0);
        assert!(completed[0].1.is_empty());
    }

    fn origin() -> Origin {
        Origin::default()
    }

    /// An origin with a scheme, host and port, which compares equal to itself.
    fn tuple_origin() -> Origin {
        Origin::create_from_normalized_tuple(b"https".to_vec(), b"a.com".to_vec(), 443)
    }

    /// The answers of the test server for the source map, and for the echo of
    /// the `Cache-Control` request header. The network stack sends `no-cache`
    /// for a request that bypasses the cache, and no such header otherwise.
    fn echo_cache_control(url: &str, flags: i32) -> Reply {
        if url == "https://a.com/echoheader?Cache-Control" {
            let body: &[u8] = if flags & BYPASS != 0 {
                b"no-cache"
            } else {
                b""
            };
            return Reply::Response {
                headers: ok_headers(),
                body: body.to_vec(),
            };
        }
        source_map_reply()
    }

    #[test]
    fn a_basic_download_completes_with_the_body_and_no_headers() {
        let r = run(
            |_, _| source_map_reply(),
            SOURCE_MAP_URL,
            Caching::kDefault,
            None,
        );
        let seen = r.completions.borrow();
        assert_eq!(1, seen.len());
        assert!(seen[0].success, "{:?}", seen[0]);
        assert_eq!(Some(OK), seen[0].error);
        let (code, lines) = seen[0].headers.clone().unwrap_or_else(|| unreachable!());
        assert_eq!(200, code);
        assert!(lines.is_empty());
        assert_eq!(SOURCE_MAP, seen[0].content.as_slice());
    }

    #[test]
    fn a_cross_origin_download_completes_the_same_way() {
        let r = run(
            |_, _| source_map_reply(),
            "https://b.com/devtools/source.map",
            Caching::kDefault,
            None,
        );
        let seen = r.completions.borrow();
        assert_eq!(1, seen.len());
        assert!(seen[0].success, "{:?}", seen[0]);
        assert_eq!(Some(OK), seen[0].error);
        // `CheckSuccess` of the C++ test: status 200 and no header lines.
        let (code, lines) = seen[0].headers.clone().unwrap_or_else(|| unreachable!());
        assert_eq!(200, code);
        assert!(lines.is_empty());
        assert_eq!(SOURCE_MAP, seen[0].content.as_slice());
    }

    #[test]
    fn a_cross_origin_download_without_cache_sets_the_bypass_flag() {
        let r = run(
            |_, _| source_map_reply(),
            "https://b.com/devtools/source.map",
            Caching::kBypass,
            None,
        );
        let seen = r.completions.borrow();
        assert_eq!(1, seen.len());
        assert!(seen[0].success, "{:?}", seen[0]);
        assert_eq!(Some(OK), seen[0].error);
        let (code, lines) = seen[0].headers.clone().unwrap_or_else(|| unreachable!());
        assert_eq!(200, code);
        assert!(lines.is_empty());
        assert_eq!(SOURCE_MAP, seen[0].content.as_slice());
        let requests = r.factory.requests.borrow();
        assert_eq!(1, requests.len());
        assert_ne!(0, requests[0].load_flags & BYPASS);
    }

    #[test]
    fn a_download_that_bypasses_the_cache_asks_the_server_for_no_cache() {
        let r = run(
            echo_cache_control,
            "https://a.com/echoheader?Cache-Control",
            Caching::kBypass,
            None,
        );
        let seen = r.completions.borrow();
        assert_eq!(1, seen.len());
        assert!(seen[0].success, "{:?}", seen[0]);
        assert_eq!(Some(OK), seen[0].error);
        assert_eq!(200, seen[0].headers.as_ref().map_or(0, |h| h.0));
        assert_eq!(b"no-cache".as_slice(), seen[0].content.as_slice());
    }

    #[test]
    fn a_404_completes_with_the_status_and_its_header_and_no_body() {
        let r = run(
            |_, _| Reply::Response {
                headers: b"HTTP/1.1 404 Not Found\0Content-type: text/html\0\0".to_vec(),
                body: Vec::new(),
            },
            "https://a.com/page404.html",
            Caching::kBypass,
            None,
        );
        let seen = r.completions.borrow();
        assert_eq!(1, seen.len());
        assert!(!seen[0].success);
        assert_eq!(Some(ERR_HTTP_RESPONSE_CODE_FAILURE), seen[0].error);
        let (code, lines) = seen[0].headers.clone().unwrap_or_else(|| unreachable!());
        assert_eq!(404, code);
        assert_eq!(
            vec![(b"Content-type".to_vec(), b"text/html".to_vec())],
            lines
        );
        assert!(seen[0].content.is_empty());
    }

    #[test]
    fn a_failed_request_completes_without_headers_or_body() {
        let r = run(
            |_, _| Reply::Fail(ERR_FAILED),
            SOURCE_MAP_URL,
            Caching::kBypass,
            None,
        );
        let seen = r.completions.borrow();
        assert_eq!(1, seen.len());
        assert!(!seen[0].success);
        assert_eq!(Some(ERR_FAILED), seen[0].error);
        assert!(seen[0].content.is_empty());
        assert!(seen[0].headers.is_none());
    }

    #[test]
    fn the_request_carries_the_site_for_cookies_and_the_initiator_of_the_frame() {
        let r = run(
            |_, _| source_map_reply(),
            SOURCE_MAP_URL,
            Caching::kDefault,
            None,
        );
        assert_eq!(1, r.completions.borrow().len());
        let sites = r.sites.borrow();
        assert_eq!(1, sites.len());
        // `IsEquivalent` of the C++ test.
        assert!(SiteForCookies::default().is_equivalent(&sites[0].0));
        assert_eq!(Some(tuple_origin()), sites[0].1);
        let requests = r.factory.requests.borrow();
        assert_eq!(0, requests[0].load_flags & BYPASS);
    }

    #[test]
    fn a_redirect_that_is_allowed_is_followed_to_the_body() {
        let redirect_url = "https://a.com/server-redirect?https://a.com/devtools/source.map";
        let r = run(
            move |url, _| {
                if url == redirect_url {
                    redirect_reply(SOURCE_MAP_URL)
                } else {
                    source_map_reply()
                }
            },
            redirect_url,
            Caching::kDefault,
            Some(Rc::new(|_| true)),
        );
        // The redirect is followed by the loader: the call-back comes once.
        r.queue.run_until_idle();
        let seen = r.completions.borrow();
        assert_eq!(1, seen.len());
        assert!(seen[0].success, "{:?}", seen[0]);
        assert_eq!(Some(OK), seen[0].error);
        let (code, lines) = seen[0].headers.clone().unwrap_or_else(|| unreachable!());
        assert_eq!(200, code);
        assert!(lines.is_empty());
        assert_eq!(SOURCE_MAP, seen[0].content.as_slice());
    }

    #[test]
    fn a_redirect_that_the_callback_blocks_completes_with_the_redirect_status() {
        let redirect_url = "https://a.com/server-redirect?https://a.com/devtools/source.map";
        let r = run(
            move |url, _| {
                if url == redirect_url {
                    redirect_reply(SOURCE_MAP_URL)
                } else {
                    source_map_reply()
                }
            },
            redirect_url,
            Caching::kDefault,
            Some(Rc::new(|_| false)),
        );
        let seen = r.completions.borrow();
        assert_eq!(1, seen.len());
        assert!(!seen[0].success);
        assert_eq!(Some(ERR_BLOCKED_BY_CSP), seen[0].error);
        assert!(seen[0].content.is_empty());
        assert_eq!(301, seen[0].headers.as_ref().map_or(0, |h| h.0));
    }
}
