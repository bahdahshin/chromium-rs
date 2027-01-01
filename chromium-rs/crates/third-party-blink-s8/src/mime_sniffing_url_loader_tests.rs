// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`crate::mime_sniffing_url_loader`]. The C++ file has no unit test
//! in this slice, so these follow the behaviour of the C++ code paths.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{data_pipe, pipe, DataPipeConsumer, PendingReceiver, PendingRemote};
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use url_s2::gurl::GURL;

use crate::mime_sniffing_url_loader::{
    MimeSniffer, MimeSniffingURLLoader, SimpleWatcher, State, ThrottleResume,
};

#[derive(Default)]
struct FakeThrottle {
    resumes: RefCell<Vec<(String, Option<DataPipeConsumer>)>>,
}

impl ThrottleResume for FakeThrottle {
    fn resume_with_new_response_head(&self, head: URLResponseHead, body: Option<DataPipeConsumer>) {
        self.resumes.borrow_mut().push((head.mime_type, body));
    }
}

struct FakeSniffer {
    final_decision: bool,
    sniffed_type: &'static str,
}

impl MimeSniffer for FakeSniffer {
    fn sniff_mime_type(
        &self,
        _content: &[u8],
        _url: &GURL,
        _type_hint: &str,
        _force_sniff_file_urls_for_html: bool,
        new_type: &mut String,
    ) -> bool {
        *new_type = self.sniffed_type.to_owned();
        self.final_decision
    }
}

#[derive(Clone, Default)]
struct FakeWatcher {
    watches: Rc<Cell<u32>>,
    arms: Rc<Cell<u32>>,
    cancels: Rc<Cell<u32>>,
}

impl SimpleWatcher for FakeWatcher {
    fn watch(&mut self, _signal_readable: bool) {
        self.watches.set(self.watches.get() + 1);
    }
    fn arm_or_notify(&mut self) {
        self.arms.set(self.arms.get() + 1);
    }
    fn cancel(&mut self) {
        self.cancels.set(self.cancels.get() + 1);
    }
}

fn head(mime_type: &str) -> URLResponseHead {
    URLResponseHead {
        mime_type: mime_type.to_owned(),
        ..URLResponseHead::default()
    }
}

/// A loader with fakes, and the pipes that the source loader would use.
struct Fixture {
    queue: TaskQueue,
    throttle: Rc<FakeThrottle>,
    loader: MimeSniffingURLLoader,
    consumer_watcher: FakeWatcher,
    _source_url_loader: PendingRemote<dyn URLLoader>,
    _source_client_receiver: PendingReceiver<dyn URLLoaderClient>,
    _url_loader_receiver: PendingReceiver<dyn URLLoader>,
}

fn fixture(final_decision: bool, sniffed_type: &'static str, response_mime: &str) -> Fixture {
    let queue = TaskQueue::default();
    let throttle = Rc::new(FakeThrottle::default());
    let weak: Weak<dyn ThrottleResume> = Rc::downgrade(&throttle) as Weak<dyn ThrottleResume>;
    let consumer_watcher = FakeWatcher::default();
    let created = MimeSniffingURLLoader::create_loader(
        &queue,
        Some(weak),
        GURL::default(),
        head(response_mime),
        Box::new(FakeSniffer {
            final_decision,
            sniffed_type,
        }),
        64,
        Box::new(consumer_watcher.clone()),
        Box::new(FakeWatcher::default()),
    );
    let (source_url_loader, _) = pipe::<dyn URLLoader>(&queue);
    let (_, source_client_receiver) = pipe::<dyn URLLoaderClient>(&queue);
    Fixture {
        queue,
        throttle,
        loader: created.loader,
        consumer_watcher,
        _source_url_loader: source_url_loader,
        _source_client_receiver: source_client_receiver,
        _url_loader_receiver: created.url_loader_receiver,
    }
}

/// Starts the loader on a body pipe that already holds `body`. Returns the
/// producer of that pipe, which stays open.
fn start_with_body(
    fixture: &mut Fixture,
    body: &[u8],
) -> chromium_mojom::bindings::DataPipeProducer {
    let (producer, consumer) = data_pipe(64);
    producer.write(body).expect("the pipe has room");
    let (source_url_loader, _) = pipe::<dyn URLLoader>(&fixture.queue);
    let (_, source_client_receiver) = pipe::<dyn URLLoaderClient>(&fixture.queue);
    fixture
        .loader
        .start(source_url_loader, source_client_receiver, Some(consumer));
    producer
}

#[test]
fn start_without_a_body_does_not_watch() {
    let mut f = fixture(true, "text/html", "text/plain");
    let (source_url_loader, _) = pipe::<dyn URLLoader>(&f.queue);
    let (_, source_client_receiver) = pipe::<dyn URLLoaderClient>(&f.queue);
    f.loader
        .start(source_url_loader, source_client_receiver, None);
    assert_eq!(State::WaitForBody, f.loader.state());
    assert_eq!(0, f.consumer_watcher.watches.get());
}

#[test]
fn start_with_a_body_watches_the_consumer_and_arms_it() {
    let mut f = fixture(true, "text/html", "text/plain");
    let _producer = start_with_body(&mut f, b"");
    assert_eq!(State::Sniffing, f.loader.state());
    assert_eq!(1, f.consumer_watcher.watches.get());
    assert_eq!(1, f.consumer_watcher.arms.get());
}

#[test]
fn a_final_sniff_resumes_with_the_sniffed_type_and_sends_the_body() {
    let mut f = fixture(true, "text/html", "text/plain");
    let _producer = start_with_body(&mut f, b"hello");

    f.loader.on_body_readable();

    assert_eq!(State::Sending, f.loader.state());
    let resumes = f.throttle.resumes.borrow();
    assert_eq!(1, resumes.len());
    assert_eq!("text/html", resumes[0].0);
    let body = resumes[0].1.as_ref().expect("the throttle gets a body");
    assert_eq!(
        b"hello".to_vec(),
        body.read(10).expect("the bytes were sent")
    );
}

#[test]
fn a_sniff_that_is_not_final_arms_the_consumer_and_waits() {
    let mut f = fixture(false, "text/html", "text/plain");
    let _producer = start_with_body(&mut f, b"abc");
    let arms_before = f.consumer_watcher.arms.get();

    f.loader.on_body_readable();

    assert_eq!(State::Sniffing, f.loader.state());
    assert!(f.throttle.resumes.borrow().is_empty());
    assert_eq!(arms_before + 1, f.consumer_watcher.arms.get());
}

#[test]
fn a_closed_empty_body_sniffs_as_text_plain_and_completes() {
    let mut f = fixture(true, "text/html", "application/octet-stream");
    let (producer, consumer) = data_pipe(64);
    drop(producer);
    let (source_url_loader, _) = pipe::<dyn URLLoader>(&f.queue);
    let (_, source_client_receiver) = pipe::<dyn URLLoaderClient>(&f.queue);
    f.loader
        .start(source_url_loader, source_client_receiver, Some(consumer));

    f.loader.on_body_readable();

    assert_eq!(State::Completed, f.loader.state());
    let resumes = f.throttle.resumes.borrow();
    assert_eq!(1, resumes.len());
    assert_eq!("text/plain", resumes[0].0);
}

#[test]
fn forwarding_copies_the_rest_of_the_body_after_sniffing() {
    let mut f = fixture(true, "text/html", "text/plain");
    let source = start_with_body(&mut f, b"hello");
    f.loader.on_body_readable();
    let sent_consumer = f.throttle.resumes.borrow_mut().remove(0).1.expect("a body");

    // The sent bytes are read by the throttle, then the rest follows.
    assert_eq!(b"hello".to_vec(), sent_consumer.read(10).expect("sent"));
    source.write(b"world").expect("room");
    f.loader.on_body_writable();
    f.loader.on_body_readable();

    assert_eq!(
        b"world".to_vec(),
        sent_consumer.read(10).expect("forwarded")
    );
}

#[test]
fn completion_before_the_body_resumes_without_a_body_as_text_plain() {
    let mut f = fixture(true, "text/html", "application/octet-stream");
    let status = chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus {
        error_code: -1,
        ..Default::default()
    };

    f.loader.on_complete(status);

    assert_eq!(State::Completed, f.loader.state());
    let resumes = f.throttle.resumes.borrow();
    assert_eq!(1, resumes.len());
    assert_eq!("text/plain", resumes[0].0);
    assert!(resumes[0].1.is_none());
}

#[test]
fn completion_aborts_when_the_throttle_is_gone() {
    let mut f = fixture(true, "text/html", "text/plain");
    let throttle = std::mem::take(&mut f.throttle);
    drop(throttle);
    let status = chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus {
        error_code: -1,
        ..Default::default()
    };

    f.loader.on_complete(status);

    assert_eq!(State::Aborted, f.loader.state());
}

#[test]
fn a_missing_throttle_at_sniff_time_aborts_and_stops_watching() {
    let mut f = fixture(true, "text/html", "text/plain");
    let _producer = start_with_body(&mut f, b"x");
    let throttle = std::mem::take(&mut f.throttle);
    drop(throttle);

    f.loader.on_body_readable();

    assert_eq!(State::Aborted, f.loader.state());
    assert!(f.consumer_watcher.cancels.get() >= 1);
}
