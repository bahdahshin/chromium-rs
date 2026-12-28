// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the loader that need no URLRequest. They start from a URLLoader
//! pipe that the test serves itself, which is the adopting `Create` of C++. The
//! C++ tests of `simple_url_loader_unittest.cc` start a real request through the
//! network service, which is not in any crate here; see the crate documentation.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_mojom::bindings::{self, DataPipeProducer, PendingRemote, Remote};
use chromium_mojom::mojo::public::mojom::base::file_path::FilePath;
use chromium_mojom::services::network::public::mojom::url_loader::{
    URLLoader, URLLoaderClient, URLLoaderClientEndpoints,
};
use chromium_mojom::services::network::public::mojom::url_request::{
    DataElement as MojomDataElement, DataElementBytes, DataElementDataPipe, DataElementFile,
    URLRequest, URLRequestBody,
};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_base_s2::net_error_list::{
    ERR_HTTP_RESPONSE_CODE_FAILURE, ERR_INSUFFICIENT_RESOURCES, ERR_TIMED_OUT, ERR_UNEXPECTED, OK,
};
use net_base_s2::request_priority::RequestPriority;
use services_network_s1::data_element::DataElement;
use services_network_s1::resource_request_body::ResourceRequestBody;
use services_network_s4::url_loader_completion_status::from_error_code;
use services_network_s6::resource_request::ResourceRequest;

use super::scripted_server::head_with_status;
use super::{SimpleURLLoader, SimpleURLLoaderWeakPtr, SimpleUrlLoaderEnvironment, TaskPriority};
use crate::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};

/// The upload body of a request in the form the network service gets it: each
/// element in order. A file keeps its path, offset and length; a data pipe is
/// cloned, as the request keeps its own getter. `None` for a chunked pipe, which
/// no test uses.
fn mojom_request_body(body: &ResourceRequestBody, queue: &TaskQueue) -> Option<URLRequestBody> {
    let mut elements = Vec::with_capacity(body.elements().len());
    for element in body.elements() {
        let mojom = match element {
            DataElement::Bytes(bytes) => MojomDataElement::Bytes(DataElementBytes {
                data: bytes.bytes().to_vec(),
            }),
            DataElement::File(file) => MojomDataElement::File(DataElementFile {
                path: FilePath {
                    path: file.path().to_str()?.to_string(),
                },
                offset: file.offset(),
                length: file.length(),
                expected_modification_time: file.expected_modification_time(),
            }),
            DataElement::DataPipe(pipe) => MojomDataElement::DataPipe(DataElementDataPipe {
                data_pipe_getter: pipe.clone_data_pipe_getter(queue)?,
            }),
            DataElement::ChunkedDataPipe(_) | DataElement::Invalid => return None,
        };
        elements.push(mojom);
    }
    Some(URLRequestBody {
        elements,
        identifier: u64::try_from(body.identifier()).ok()?,
        contains_sensitive_info: body.contains_sensitive_info(),
        allow_http1_for_streaming_upload: body.allow_http1_for_streaming_upload(),
    })
}

/// The status code of a raw `HTTP/1.x <code> <reason>` status line.
pub(super) fn status_code_of(headers: &[u8]) -> Option<i32> {
    let line = headers.split(|&b| b == b'\n').next()?;
    let text = std::str::from_utf8(line).ok()?;
    let mut parts = text.split_ascii_whitespace();
    let version = parts.next()?;
    if !version.starts_with("HTTP/") {
        return None;
    }
    parts.next()?.parse().ok()
}

/// Reports the watched pipes as ready again on the queue, when they are armed.
struct TestWatcher {
    queue: TaskQueue,
    on_ready: Rc<dyn Fn()>,
}

impl SimpleWatcher for TestWatcher {
    fn arm_or_notify(&self) {
        let on_ready = self.on_ready.clone();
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
        _pipe: &DataPipeProducer,
        on_ready: Rc<dyn Fn()>,
    ) -> Box<dyn SimpleWatcher> {
        Box::new(TestWatcher {
            queue: self.queue.clone(),
            on_ready,
        })
    }
}

pub(super) struct TestEnvironment {
    pub(super) queue: TaskQueue,
}

impl SimpleUrlLoaderEnvironment for TestEnvironment {
    fn watcher_factory(&self) -> Rc<dyn SimpleWatcherFactory> {
        Rc::new(TestWatchers {
            queue: self.queue.clone(),
        })
    }

    fn to_mojom_url_request(&self, request: &ResourceRequest) -> Option<URLRequest> {
        let mut mojom = URLRequest::default();
        mojom.method = String::from_utf8(request.method.clone()).ok()?;
        mojom.url = chromium_mojom::url::mojom::url::Url {
            url: String::from_utf8(request.url.spec().to_vec()).ok()?,
        };
        let mut headers = chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeaders::default();
        let mut it = net_http_s1::http_request_headers::Iterator::new(&request.headers);
        while it.get_next() {
            headers.headers.push(
                chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeaderKeyValuePair {
                    key: String::from_utf8(it.name().to_vec()).ok()?,
                    value: it.value().to_vec(),
                },
            );
        }
        mojom.headers = headers;
        mojom.enable_upload_progress = request.enable_upload_progress;
        if let Some(body) = request.request_body.as_deref() {
            mojom.request_body = Some(mojom_request_body(body, &self.queue)?);
        }
        Some(mojom)
    }
}

/// A loader that adopts a URLLoader pipe that the test serves. Returns the
/// loader, and the client remote through which the test sends messages.
fn adopting_loader(queue: &TaskQueue) -> (SimpleURLLoader, Remote<dyn URLLoaderClient>) {
    SimpleURLLoader::set_environment(Rc::new(TestEnvironment {
        queue: queue.clone(),
    }));
    let (client_remote, client_receiver): (PendingRemote<dyn URLLoaderClient>, _) =
        bindings::pipe::<dyn URLLoaderClient>(queue);
    let (loader_remote, _loader_receiver) = bindings::pipe::<dyn URLLoader>(queue);
    let endpoints = URLLoaderClientEndpoints {
        url_loader: loader_remote,
        url_loader_client: client_receiver,
    };
    let loader = SimpleURLLoader::create_adopting(
        queue.clone(),
        url_parse_s1::gurl("https://example.com/"),
        endpoints,
    );
    (loader, client_remote.bind())
}

/// A successful completion status whose decoded body has `body_len` bytes.
fn success_status(body_len: u64) -> chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus{
    let mut status = from_error_code(OK, TimeTicks::default());
    status.decoded_body_length.size = body_len;
    status
}

/// A body pipe holding `data`, with its producer closed.
fn body_pipe(data: &[u8]) -> bindings::DataPipeConsumer {
    let (producer, consumer) = bindings::data_pipe(1024 * 1024);
    let written = producer.write(data);
    assert_eq!(written, Ok(data.len()));
    drop(producer);
    consumer
}

#[test]
fn download_to_string_returns_the_body() {
    let queue = TaskQueue::default();
    let (loader, client) = adopting_loader(&queue);
    let result: Rc<RefCell<Option<Option<Vec<u8>>>>> = Rc::new(RefCell::new(None));
    let sink = result.clone();
    loader.download_to_string(
        None,
        Box::new(move |body| *sink.borrow_mut() = Some(body)),
        1024,
    );
    let body = body_pipe(b"hello");
    client.call(move |c| c.on_receive_response(URLResponseHead::default(), Some(body), None));
    client.call(|c| c.on_complete(success_status(5)));
    queue.run_until_idle();

    assert_eq!(*result.borrow(), Some(Some(b"hello".to_vec())));
    assert_eq!(loader.net_error(), OK);
    assert_eq!(loader.get_content_size(), 5);
    assert_eq!(loader.get_num_retries(), 0);
}

#[test]
fn download_to_string_fails_when_the_body_is_too_large() {
    let queue = TaskQueue::default();
    let (loader, client) = adopting_loader(&queue);
    let result: Rc<RefCell<Option<Option<Vec<u8>>>>> = Rc::new(RefCell::new(None));
    let sink = result.clone();
    loader.download_to_string(
        None,
        Box::new(move |body| *sink.borrow_mut() = Some(body)),
        3,
    );
    let body = body_pipe(b"hello");
    client.call(move |c| c.on_receive_response(URLResponseHead::default(), Some(body), None));
    client.call(|c| c.on_complete(from_error_code(OK, TimeTicks::default())));
    queue.run_until_idle();

    // The body is not returned, and the request fails, as in C++.
    assert_eq!(*result.borrow(), Some(None));
    assert_eq!(loader.net_error(), ERR_INSUFFICIENT_RESOURCES);
}

#[test]
fn allow_partial_results_keeps_the_body_read_so_far() {
    let queue = TaskQueue::default();
    let (loader, client) = adopting_loader(&queue);
    loader.set_allow_partial_results(true);
    let result: Rc<RefCell<Option<Option<Vec<u8>>>>> = Rc::new(RefCell::new(None));
    let sink = result.clone();
    loader.download_to_string(
        None,
        Box::new(move |body| *sink.borrow_mut() = Some(body)),
        3,
    );
    let body = body_pipe(b"hello");
    client.call(move |c| c.on_receive_response(URLResponseHead::default(), Some(body), None));
    client.call(|c| c.on_complete(success_status(5)));
    queue.run_until_idle();

    assert_eq!(*result.borrow(), Some(Some(b"hel".to_vec())));
    assert_eq!(loader.net_error(), ERR_INSUFFICIENT_RESOURCES);
    assert_eq!(loader.get_content_size(), 3);
}

#[test]
fn http_error_is_a_failure_unless_allowed() {
    let queue = TaskQueue::default();
    let (loader, client) = adopting_loader(&queue);
    let result: Rc<RefCell<Option<Option<Vec<u8>>>>> = Rc::new(RefCell::new(None));
    let sink = result.clone();
    loader.download_to_string(
        None,
        Box::new(move |body| *sink.borrow_mut() = Some(body)),
        1024,
    );
    let body = body_pipe(b"not found");
    client.call(move |c| {
        c.on_receive_response(
            super::scripted_server::head_with_status(404),
            Some(body),
            None,
        )
    });
    queue.run_until_idle();

    assert_eq!(*result.borrow(), Some(None));
    assert_eq!(loader.net_error(), ERR_HTTP_RESPONSE_CODE_FAILURE);
}

/// A status line without a number gives the response code 200, as C++
/// `HttpResponseHeaders::ParseStatus` does, so the body is read and the request
/// succeeds.
#[test]
fn status_line_without_a_number_is_taken_as_200() {
    let queue = TaskQueue::default();
    let (loader, client) = adopting_loader(&queue);
    let result: Rc<RefCell<Option<Option<Vec<u8>>>>> = Rc::new(RefCell::new(None));
    let sink = result.clone();
    loader.download_to_string(
        None,
        Box::new(move |body| *sink.borrow_mut() = Some(body)),
        1024,
    );
    let head = URLResponseHead {
        headers: Some(
            chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders {
                headers: b"not a status line\0\0".to_vec(),
            },
        ),
        ..URLResponseHead::default()
    };
    let body = body_pipe(b"ok");
    client.call(move |c| c.on_receive_response(head, Some(body), None));
    client.call(move |c| c.on_complete(success_status(2)));
    queue.run_until_idle();

    assert_eq!(*result.borrow(), Some(Some(b"ok".to_vec())));
    assert_eq!(loader.net_error(), OK);
}

/// A response without headers is not HTTP, as for a file URL. Its code is 200,
/// so the body is read and the request succeeds.
#[test]
fn response_without_headers_is_a_success() {
    let queue = TaskQueue::default();
    let (loader, client) = adopting_loader(&queue);
    let result: Rc<RefCell<Option<Option<Vec<u8>>>>> = Rc::new(RefCell::new(None));
    let sink = result.clone();
    loader.download_to_string(
        None,
        Box::new(move |body| *sink.borrow_mut() = Some(body)),
        1024,
    );
    let body = body_pipe(b"file body");
    client.call(move |c| c.on_receive_response(URLResponseHead::default(), Some(body), None));
    client.call(move |c| c.on_complete(success_status(9)));
    queue.run_until_idle();

    assert_eq!(*result.borrow(), Some(Some(b"file body".to_vec())));
    assert_eq!(loader.net_error(), OK);
}

#[test]
fn http_error_body_is_returned_when_allowed() {
    let queue = TaskQueue::default();
    let (loader, client) = adopting_loader(&queue);
    loader.set_allow_http_error_results(true);
    let result: Rc<RefCell<Option<Option<Vec<u8>>>>> = Rc::new(RefCell::new(None));
    let sink = result.clone();
    loader.download_to_string(
        None,
        Box::new(move |body| *sink.borrow_mut() = Some(body)),
        1024,
    );
    let body = body_pipe(b"not found");
    client.call(move |c| {
        c.on_receive_response(
            super::scripted_server::head_with_status(404),
            Some(body),
            None,
        )
    });
    client.call(|c| c.on_complete(success_status(9)));
    queue.run_until_idle();

    assert_eq!(*result.borrow(), Some(Some(b"not found".to_vec())));
    assert_eq!(loader.net_error(), OK);
}

#[test]
fn success_without_a_body_pipe_is_an_error() {
    let queue = TaskQueue::default();
    let (loader, client) = adopting_loader(&queue);
    let result: Rc<RefCell<Option<Option<Vec<u8>>>>> = Rc::new(RefCell::new(None));
    let sink = result.clone();
    loader.download_to_string(
        None,
        Box::new(move |body| *sink.borrow_mut() = Some(body)),
        1024,
    );
    client.call(|c| c.on_receive_response(URLResponseHead::default(), None, None));
    client.call(|c| c.on_complete(from_error_code(OK, TimeTicks::default())));
    queue.run_until_idle();

    assert_eq!(*result.borrow(), Some(None));
    assert_eq!(loader.net_error(), ERR_UNEXPECTED);
}

#[test]
fn timeout_fails_the_request() {
    let queue = TaskQueue::default();
    let (loader, _client) = adopting_loader(&queue);
    loader.set_timeout_duration(TimeDelta::from_secs_f64(1.0));
    let result: Rc<RefCell<Option<Option<Vec<u8>>>>> = Rc::new(RefCell::new(None));
    let sink = result.clone();
    loader.download_to_string(
        None,
        Box::new(move |body| *sink.borrow_mut() = Some(body)),
        1024,
    );
    queue.fast_forward_by(TimeDelta::from_secs_f64(2.0));

    assert_eq!(*result.borrow(), Some(None));
    assert_eq!(loader.net_error(), ERR_TIMED_OUT);
}

#[test]
fn headers_only_discards_the_body() {
    let queue = TaskQueue::default();
    let (loader, client) = adopting_loader(&queue);
    let called = Rc::new(Cell::new(false));
    let flag = called.clone();
    loader.download_headers_only(
        None,
        Box::new(move |headers| {
            assert!(headers.is_none());
            flag.set(true);
        }),
    );
    client.call(|c| c.on_receive_response(URLResponseHead::default(), None, None));
    client.call(|c| c.on_complete(from_error_code(OK, TimeTicks::default())));
    queue.run_until_idle();

    assert!(called.get());
    assert_eq!(loader.net_error(), OK);
}

#[test]
fn dropping_the_loader_cancels_the_request() {
    let queue = TaskQueue::default();
    let (loader, client) = adopting_loader(&queue);
    let called = Rc::new(Cell::new(false));
    let flag = called.clone();
    loader.download_to_string(None, Box::new(move |_| flag.set(true)), 1024);
    drop(loader);
    client.call(|c| c.on_complete(from_error_code(OK, TimeTicks::default())));
    queue.run_until_idle();

    // The callback is not called once the loader is gone.
    assert!(!called.get());
}

#[test]
fn string_upload_streams_the_whole_body() {
    use super::string_upload::StringUploadDataPipeGetter;
    use chromium_mojom::services::network::public::mojom::data_pipe_getter::DataPipeGetter;

    let queue = TaskQueue::default();
    let environment: Rc<dyn SimpleUrlLoaderEnvironment> = Rc::new(TestEnvironment {
        queue: queue.clone(),
    });
    let getter =
        StringUploadDataPipeGetter::new(b"0123456789".to_vec(), queue.clone(), Some(environment));
    let remote: Remote<dyn DataPipeGetter> = getter.get_remote_for_new_upload().bind();
    let (producer, consumer) = bindings::data_pipe(64);
    let size = Rc::new(Cell::new(0u64));
    let size_sink = size.clone();
    remote.call(move |r| {
        r.read(
            producer,
            Box::new(move |result| {
                if let Ok(byte_size) = result {
                    size_sink.set(byte_size.size);
                }
            }),
        )
    });
    queue.run_until_idle();

    assert_eq!(size.get(), 10);
    assert_eq!(consumer.read(64), Ok(b"0123456789".to_vec()));
    assert!(consumer.peer_closed());
}

/// A loader that the test can drop from inside its own callbacks.
type SharedLoader = Rc<RefCell<Option<SimpleURLLoader>>>;

#[test]
fn dropping_the_loader_in_on_response_started_stops_the_body() {
    let queue = TaskQueue::default();
    let (loader, client) = adopting_loader(&queue);
    let shared: SharedLoader = Rc::new(RefCell::new(Some(loader)));
    let called = Rc::new(Cell::new(false));
    let flag = called.clone();
    {
        let guard = shared.borrow();
        let loader = guard.as_ref().expect("loader is present");
        // Callbacks are set before the request starts, as in C++.
        let holder = shared.clone();
        loader.set_on_response_started_callback(Box::new(move |_url, _head| {
            // The owner goes away inside the callback, as in C++.
            let taken = holder.borrow_mut().take();
            drop(taken);
        }));
        loader.download_to_string(None, Box::new(move |_| flag.set(true)), 1024);
    }
    client.call(|c| {
        c.on_receive_response(URLResponseHead::default(), Some(body_pipe(b"hello")), None)
    });
    client.call(|c| c.on_complete(success_status(5)));
    queue.run_until_idle();

    // The body is not read and the body callback is not called once the
    // loader is gone. C++ returns at `if (!weak_this)`.
    assert!(shared.borrow().is_none());
    assert!(!called.get());
}

#[test]
fn dropping_the_loader_in_the_final_progress_callback_skips_completion() {
    let queue = TaskQueue::default();
    let (loader, client) = adopting_loader(&queue);
    let shared: SharedLoader = Rc::new(RefCell::new(Some(loader)));
    let called = Rc::new(Cell::new(false));
    let flag = called.clone();
    {
        let guard = shared.borrow();
        let loader = guard.as_ref().expect("loader is present");
        // Callbacks are set before the request starts, as in C++.
        let holder = shared.clone();
        loader.set_on_download_progress_callback(Rc::new(move |_size| {
            let taken = holder.borrow_mut().take();
            drop(taken);
        }));
        loader.download_to_string(None, Box::new(move |_| flag.set(true)), 1024);
    }
    // An HTTP error fails the request, and the final progress callback runs
    // during that failure.
    client.call(|c| c.on_receive_response(head_with_status(404), None, None));
    queue.run_until_idle();

    // C++ returns after the final progress callback when the loader was
    // deleted, so the completion callback is not run.
    assert!(shared.borrow().is_none());
    assert!(!called.get());
}

/// A loader made from a request with `priority`, which is not started.
fn loader_with_priority(queue: &TaskQueue, priority: RequestPriority) -> SimpleURLLoader {
    let request = ResourceRequest {
        priority,
        ..ResourceRequest::default()
    };
    SimpleURLLoader::create(queue.clone(), Box::new(request), Default::default())
}

/// `created_from()` is the line that called `Create`, as C++ keeps its
/// `base::Location`.
#[test]
fn created_from_is_the_place_that_created_the_loader() {
    let queue = TaskQueue::default();
    let request = Box::new(ResourceRequest::default());
    let line = line!() + 1;
    let loader = SimpleURLLoader::create(queue, request, Default::default());
    assert_eq!(loader.created_from().line(), line);
    assert_eq!(loader.created_from().file(), file!());
}

/// `GetWeakPtr()` reports whether the loader is alive. A copy of the weak
/// pointer follows the loader too, and a default one is never alive.
#[test]
fn weak_pointer_reports_whether_the_loader_is_alive() {
    let queue = TaskQueue::default();
    let loader = loader_with_priority(&queue, RequestPriority::Idle);
    let weak = loader.get_weak_ptr();
    let copy = weak.clone();
    assert!(weak.is_alive());
    assert!(copy.is_alive());
    drop(loader);
    assert!(!weak.is_alive());
    assert!(!copy.is_alive());
    assert!(!SimpleURLLoaderWeakPtr::default().is_alive());
}

/// `GetTaskPriority()` for each request priority, as C++ chooses it: medium
/// and above is user blocking, low is user visible, the rest is best effort.
#[test]
fn task_priority_of_throttled_requests_is_best_effort() {
    let queue = TaskQueue::default();
    let loader = loader_with_priority(&queue, RequestPriority::Throttled);
    assert_eq!(loader.get_task_priority(), TaskPriority::BestEffort);
}

#[test]
fn task_priority_of_idle_requests_is_best_effort() {
    let queue = TaskQueue::default();
    let loader = loader_with_priority(&queue, RequestPriority::Idle);
    assert_eq!(loader.get_task_priority(), TaskPriority::BestEffort);
}

#[test]
fn task_priority_of_lowest_requests_is_best_effort() {
    let queue = TaskQueue::default();
    let loader = loader_with_priority(&queue, RequestPriority::Lowest);
    assert_eq!(loader.get_task_priority(), TaskPriority::BestEffort);
}

#[test]
fn task_priority_of_low_requests_is_user_visible() {
    let queue = TaskQueue::default();
    let loader = loader_with_priority(&queue, RequestPriority::Low);
    assert_eq!(loader.get_task_priority(), TaskPriority::UserVisible);
}

#[test]
fn task_priority_of_medium_requests_is_user_blocking() {
    let queue = TaskQueue::default();
    let loader = loader_with_priority(&queue, RequestPriority::Medium);
    assert_eq!(loader.get_task_priority(), TaskPriority::UserBlocking);
}

#[test]
fn task_priority_of_highest_requests_is_user_blocking() {
    let queue = TaskQueue::default();
    let loader = loader_with_priority(&queue, RequestPriority::Highest);
    assert_eq!(loader.get_task_priority(), TaskPriority::UserBlocking);
}

/// An adopting loader has no request, so its task priority is best effort.
#[test]
fn task_priority_of_an_adopting_loader_is_best_effort() {
    let queue = TaskQueue::default();
    let (loader, _client) = adopting_loader(&queue);
    assert_eq!(loader.get_task_priority(), TaskPriority::BestEffort);
}
