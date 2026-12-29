// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/data_decoder/public/cpp/data_decoder.h` and
//! `data_decoder.cc`: [`DataDecoder`], which encapsulates an exclusive
//! connection to an instance of the Data Decoder service.
//!
//! The service is reached through the mojo bindings of `chromium-mojom`. The
//! C++ `mojo::Remote` is a [`Remote`], and `BindNewPipeAndPassReceiver` is
//! [`pipe`]. The C++ binds to the sequence it was created on. Here each
//! `DataDecoder` takes the [`TaskQueue`] that its calls and replies run on.
//!
//! The service is started by the [`ServiceProvider`] that the embedder sets. If
//! none is set, the in-process service is used, which the caller supplies with
//! [`set_in_process_service`]. The class that the C++ builds for it is
//! [`crate::data_decoder_service::DataDecoderService`]. Without either, the C++
//! `LOG(FATAL)` of the Blink build is a panic here.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_base::value::Value;
use chromium_mojom::bindings::{pipe, PendingReceiver, ReceiverSet, Remote};
use chromium_mojom::services::data_decoder::public::mojom::data_decoder_service::DataDecoderService;
use chromium_mojom::services::data_decoder::public::mojom::gzipper::Gzipper;
use chromium_mojom::services::data_decoder::public::mojom::xml_parser::{
    XmlParser, XmlParser_WhitespaceBehavior,
};
use services_data_decoder_s1::service_provider;

/// `kServiceProcessIdleTimeoutDefault`: five seconds of idle time.
pub const SERVICE_PROCESS_IDLE_TIMEOUT_DEFAULT: TimeDelta = TimeDelta::from_secs(5);

/// `ValueOrError`: the parsed value, or the error message.
pub type ValueOrError = Result<Value, String>;

/// `ResultCallback<T>`: passes the result, or the error message.
pub type ResultCallback<T> = Box<dyn FnOnce(Result<T, String>)>;

/// `ValueParseCallback`.
pub type ValueParseCallback = ResultCallback<Value>;

/// `GzipperCallback`. The C++ result is `mojo_base::BigBuffer`, which is a
/// `Vec<u8>` in the generated mojom trait.
pub type GzipperCallback = ResultCallback<Vec<u8>>;

/// `CancellationFlag`: `base::RefCountedData<bool>`. It is set when the
/// [`DataDecoder`] that started the requests is dropped.
pub type CancellationFlag = Rc<Cell<bool>>;

thread_local! {
    /// The in-process service, which the C++ `BindInProcessService` creates on
    /// first use.
    static IN_PROCESS_SERVICE: RefCell<Option<Rc<dyn DataDecoderService>>> =
        const { RefCell::new(None) };

    /// The receivers that the in-process service keeps bound. The C++ service
    /// keeps them in its `mojo::ReceiverSet`.
    static IN_PROCESS_RECEIVERS: ReceiverSet<dyn DataDecoderService> =
        ReceiverSet::default();
}

/// Sets the in-process Data Decoder service, used when no [`ServiceProvider`] is
/// set. `None` clears it. The C++ creates the service in
/// `BindInProcessService`, and the caller creates it here, for example with
/// [`crate::data_decoder_service::DataDecoderService::new`].
pub fn set_in_process_service(service: Option<Rc<dyn DataDecoderService>>) {
    IN_PROCESS_SERVICE.with(|slot| *slot.borrow_mut() = service);
}

/// An `UnboundRemote`: a remote whose other end is already gone. It is the
/// state of a `mojo::Remote` that is not bound.
fn unbound_remote(queue: &TaskQueue) -> Remote<dyn DataDecoderService> {
    let (pending, receiver) = pipe::<dyn DataDecoderService>(queue);
    drop(receiver);
    pending.bind()
}

/// `BindInProcessService` and the `ServiceProvider` branch of `GetService`:
/// binds `receiver` to a new instance of the service.
fn bind_service(receiver: PendingReceiver<dyn DataDecoderService>) {
    if let Some(provider) = service_provider::get() {
        provider.bind_data_decoder_service(receiver);
        return;
    }
    let service = IN_PROCESS_SERVICE.with(|slot| slot.borrow().clone());
    let Some(service) = service else {
        panic!(
            "data_decoder::ServiceProvider::Set() must be called before any instances of \
             DataDecoder can be used."
        );
    };
    IN_PROCESS_RECEIVERS.with(|receivers| {
        receivers.add(service, receiver);
    });
}

/// `ValueParseRequest<T, V>`: one request to the service, which owns a remote
/// to the object that handles it. The callback runs exactly once: from the reply,
/// or from the disconnect handler if the object goes away first.
struct ValueParseRequest<T: ?Sized + 'static, V: 'static> {
    remote: RefCell<Option<Remote<T>>>,
    callback: RefCell<Option<ResultCallback<V>>>,
    is_cancelled: CancellationFlag,
}

impl<T: ?Sized + 'static, V: 'static> ValueParseRequest<T, V> {
    fn new(callback: ResultCallback<V>, is_cancelled: CancellationFlag) -> Rc<Self> {
        Rc::new(Self {
            remote: RefCell::new(None),
            callback: RefCell::new(Some(callback)),
            is_cancelled,
        })
    }

    /// `BindRemote()`: creates a pipe, binds the remote to it, and sets the
    /// disconnect handler. Returns the receiver end.
    fn bind_remote(self: &Rc<Self>, queue: &TaskQueue) -> PendingReceiver<T> {
        let (pending, receiver) = pipe::<T>(queue);
        let remote = pending.bind();
        let request = self.clone();
        remote.set_disconnect_handler(move || request.on_remote_disconnected());
        *self.remote.borrow_mut() = Some(remote);
        receiver
    }

    /// `OnServiceValue(value)`.
    fn on_service_value(&self, value: Option<V>) {
        self.on_service_value_or_error(value, None);
    }

    /// `OnServiceValueOrError(value, error)`: a reply from the service.
    fn on_service_value_or_error(&self, value: Option<V>, error: Option<String>) {
        if self.is_cancelled.get() {
            return;
        }
        let Some(callback) = self.callback.borrow_mut().take() else {
            return;
        };

        let result = match value {
            Some(value) => Ok(value),
            None => Err(error.unwrap_or_else(|| "unknown error".to_string())),
        };

        // Reset the remote, since it is not used again. This must not trip the
        // disconnect handler, which runs only when the other end goes away.
        let remote = self.remote.borrow_mut().take();
        drop(remote);

        // The callback runs after the reset, in case it spins a nested run loop.
        callback(result);
    }

    /// `OnRemoteDisconnected()`.
    fn on_remote_disconnected(&self) {
        if self.is_cancelled.get() {
            return;
        }
        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(Err("Data Decoder terminated unexpectedly".to_string()));
        }
    }
}

/// `DataDecoder`: an exclusive connection to an isolated instance of the Data
/// Decoder service, for a series of related decoding operations.
///
/// Its requests run on the [`TaskQueue`] it was made with. Dropping it cancels
/// the requests that are still waiting, so their callbacks do not run.
pub struct DataDecoder {
    queue: TaskQueue,
    idle_timeout: TimeDelta,
    /// The connection to the service. It is not bound until it is first used,
    /// and an unbound one is one whose other end is gone.
    service: Rc<RefCell<Remote<dyn DataDecoderService>>>,
    /// The timer that resets `service` when it is idle for `idle_timeout`.
    idle_timer: Cell<Option<TaskId>>,
    cancel_requests: CancellationFlag,
}

impl DataDecoder {
    /// `DataDecoder()`: with the default idle timeout.
    pub fn new(queue: TaskQueue) -> Self {
        Self::with_idle_timeout(queue, SERVICE_PROCESS_IDLE_TIMEOUT_DEFAULT)
    }

    /// `DataDecoder(idle_timeout)`.
    pub fn with_idle_timeout(queue: TaskQueue, idle_timeout: TimeDelta) -> Self {
        let service = Rc::new(RefCell::new(unbound_remote(&queue)));
        Self {
            queue,
            idle_timeout,
            service,
            idle_timer: Cell::new(None),
            cancel_requests: Rc::new(Cell::new(false)),
        }
    }

    /// `GetService()`: runs `f` with the connection to the service, which is
    /// started first if it is not connected.
    ///
    /// The C++ returns a raw interface pointer, and it resets the connection when
    /// the pipe disconnects. Here a disconnected connection is started again on the
    /// next use.
    pub fn with_service<R>(&self, f: impl FnOnce(&Remote<dyn DataDecoderService>) -> R) -> R {
        if !self.service.borrow().is_connected() {
            let (pending, receiver) = pipe::<dyn DataDecoderService>(&self.queue);
            bind_service(receiver);
            *self.service.borrow_mut() = pending.bind();
        }
        self.restart_idle_timer();
        f(&self.service.borrow())
    }

    /// The `reset_on_idle_timeout` of the C++ remote. The timer runs again on
    /// each use, and when it fires, the connection is reset.
    fn restart_idle_timer(&self) {
        if let Some(id) = self.idle_timer.take() {
            self.queue.cancel(id);
        }
        let service = Rc::downgrade(&self.service);
        let queue = self.queue.clone();
        let id = self.queue.post_delayed(self.idle_timeout, move || {
            if let Some(service) = service.upgrade() {
                *service.borrow_mut() = unbound_remote(&queue);
            }
        });
        self.idle_timer.set(Some(id));
    }

    /// `ParseXml(xml, whitespace_behavior, callback)`. The callback runs only if
    /// the parse succeeds or fails before this `DataDecoder` is dropped.
    pub fn parse_xml(
        &self,
        xml: &str,
        whitespace_behavior: XmlParser_WhitespaceBehavior,
        callback: ValueParseCallback,
    ) {
        let request =
            ValueParseRequest::<dyn XmlParser, Value>::new(callback, self.cancel_requests.clone());
        let receiver = request.bind_remote(&self.queue);
        self.with_service(|service| {
            service.call(move |service| service.bind_xml_parser(receiver));
        });

        let xml = xml.to_string();
        let reply_to = request.clone();
        let remote = request.remote.borrow();
        if let Some(remote) = remote.as_ref() {
            remote.call(move |parser| {
                parser.parse(
                    xml,
                    whitespace_behavior,
                    Box::new(move |value, error| reply_to.on_service_value_or_error(value, error)),
                );
            });
        }
    }

    /// `Deflate(data, callback)`: raw DEFLATE, with no headers.
    pub fn deflate(&self, data: &[u8], callback: GzipperCallback) {
        let data = data.to_vec();
        self.start_gzipper(callback, move |gzipper, reply| gzipper.deflate(data, reply));
    }

    /// `Inflate(data, max_uncompressed_size, callback)`. `data` must have been
    /// deflated raw. If the uncompressed data exceeds `max_uncompressed_size`,
    /// the result is empty.
    pub fn inflate(&self, data: &[u8], max_uncompressed_size: u64, callback: GzipperCallback) {
        let data = data.to_vec();
        self.start_gzipper(callback, move |gzipper, reply| {
            gzipper.inflate(data, max_uncompressed_size, reply);
        });
    }

    /// `GzipCompress(data, callback)`.
    pub fn gzip_compress(&self, data: &[u8], callback: GzipperCallback) {
        let data = data.to_vec();
        self.start_gzipper(callback, move |gzipper, reply| {
            gzipper.compress(data, reply)
        });
    }

    /// `GzipUncompress(data, callback)`.
    pub fn gzip_uncompress(&self, data: &[u8], callback: GzipperCallback) {
        let data = data.to_vec();
        self.start_gzipper(callback, move |gzipper, reply| {
            gzipper.uncompress(data, reply)
        });
    }

    /// The part that the four gzipper operations share: binds a `Gzipper` and
    /// makes the call on it.
    fn start_gzipper(
        &self,
        callback: GzipperCallback,
        call: impl FnOnce(&dyn Gzipper, Box<dyn FnOnce(Option<Vec<u8>>)>) + 'static,
    ) {
        let request =
            ValueParseRequest::<dyn Gzipper, Vec<u8>>::new(callback, self.cancel_requests.clone());
        let receiver = request.bind_remote(&self.queue);
        self.with_service(|service| {
            service.call(move |service| service.bind_gzipper(receiver));
        });

        let reply_to = request.clone();
        let remote = request.remote.borrow();
        if let Some(remote) = remote.as_ref() {
            remote.call(move |gzipper| {
                call(
                    gzipper,
                    Box::new(move |value| reply_to.on_service_value(value)),
                );
            });
        }
    }
}

impl Drop for DataDecoder {
    fn drop(&mut self) {
        // Cancel any outstanding requests.
        self.cancel_requests.set(true);
    }
}

/// `DataDecoder::ParseXmlIsolated(xml, whitespace_behavior, callback)`: parses
/// `xml` with a dedicated `DataDecoder`, which lives until the callback has run.
pub fn parse_xml_isolated(
    queue: &TaskQueue,
    xml: &str,
    whitespace_behavior: XmlParser_WhitespaceBehavior,
    callback: ValueParseCallback,
) {
    let decoder = Rc::new(DataDecoder::new(queue.clone()));
    // The result callback keeps the decoder alive until the operation is done.
    let holder = decoder.clone();
    decoder.parse_xml(
        xml,
        whitespace_behavior,
        Box::new(move |result| {
            callback(result);
            drop(holder);
        }),
    );
}

#[cfg(test)]
mod tests {
    //! These tests run the requests through fake services, which are not the
    //! C++ tests of this file. The C++ test parses XML with libxml, which no
    //! crate has.

    use super::*;
    use chromium_base::value::Value;
    use chromium_mojom::bindings::{PendingReceiver, Receiver};
    use chromium_mojom::services::data_decoder::public::mojom::image_decoder::ImageDecoder;
    use chromium_mojom::services::data_decoder::public::mojom::xml_parser::XmlParser_WhitespaceBehavior;
    use services_data_decoder_s1::service_provider::ServiceProvider;

    /// The `XmlParser` of the fake service. It parses only the document that the
    /// C++ test uses, and it returns the value that the test expects for it.
    struct FakeXmlParser;

    impl XmlParser for FakeXmlParser {
        fn parse(
            &self,
            xml: String,
            _whitespace_behavior: XmlParser_WhitespaceBehavior,
            callback: Box<dyn FnOnce(Option<Value>, Option<String>)>,
        ) {
            if xml == "<hello>bonjour</hello>" {
                callback(Some(Value::String("bonjour".to_string())), None);
            } else {
                callback(None, Some("syntax error".to_string()));
            }
        }
    }

    /// The `Gzipper` of the fake service: deflate reverses the data, so that a
    /// reply can be told from the input.
    struct FakeGzipper;

    impl Gzipper for FakeGzipper {
        fn deflate(&self, mut data: Vec<u8>, callback: Box<dyn FnOnce(Option<Vec<u8>>)>) {
            data.reverse();
            callback(Some(data));
        }
        fn inflate(
            &self,
            _data: Vec<u8>,
            _max_uncompressed_size: u64,
            _callback: Box<dyn FnOnce(Option<Vec<u8>>)>,
        ) {
            panic!("inflate is not used by these tests");
        }
        fn compress(&self, _data: Vec<u8>, _callback: Box<dyn FnOnce(Option<Vec<u8>>)>) {
            panic!("compress is not used by these tests");
        }
        fn uncompress(
            &self,
            _compressed_data: Vec<u8>,
            _callback: Box<dyn FnOnce(Option<Vec<u8>>)>,
        ) {
            panic!("uncompress is not used by these tests");
        }
    }

    /// The service. Its XML receivers are dropped at once when `drop_xml` is set,
    /// as a service that crashes would drop them.
    #[derive(Default)]
    struct FakeService {
        drop_xml: bool,
        xml_receivers: RefCell<Vec<Receiver<dyn XmlParser>>>,
        gzipper_receivers: RefCell<Vec<Receiver<dyn Gzipper>>>,
    }

    impl DataDecoderService for FakeService {
        fn bind_image_decoder(&self, _receiver: PendingReceiver<dyn ImageDecoder>) {
            panic!("image decoding is not used by these tests");
        }
        fn bind_xml_parser(&self, receiver: PendingReceiver<dyn XmlParser>) {
            let receiver = receiver.bind(Rc::new(FakeXmlParser));
            if self.drop_xml {
                drop(receiver);
            } else {
                self.xml_receivers.borrow_mut().push(receiver);
            }
        }
        fn bind_gzipper(&self, receiver: PendingReceiver<dyn Gzipper>) {
            self.gzipper_receivers
                .borrow_mut()
                .push(receiver.bind(Rc::new(FakeGzipper)));
        }
    }

    /// The provider that the embedder sets. It keeps the service's receiver.
    struct FakeProvider {
        service: Rc<FakeService>,
        receivers: RefCell<Vec<Receiver<dyn DataDecoderService>>>,
    }

    impl ServiceProvider for FakeProvider {
        fn bind_data_decoder_service(&self, receiver: PendingReceiver<dyn DataDecoderService>) {
            self.receivers
                .borrow_mut()
                .push(receiver.bind(self.service.clone()));
        }
    }

    /// The result that a callback stored.
    type Slot<T> = Rc<RefCell<Option<Result<T, String>>>>;

    /// A callback that the test calls with the result.
    type Callback<T> = Box<dyn FnOnce(Result<T, String>)>;

    /// A callback that stores its result in the returned slot.
    fn store<T: 'static>() -> (Slot<T>, Callback<T>) {
        let slot: Slot<T> = Rc::new(RefCell::new(None));
        let out = slot.clone();
        (
            slot,
            Box::new(move |result| *out.borrow_mut() = Some(result)),
        )
    }

    /// Sets a provider for the thread's `ServiceProvider` slot.
    fn set_provider(drop_xml: bool) -> Rc<FakeService> {
        let service = Rc::new(FakeService {
            drop_xml,
            ..FakeService::default()
        });
        let provider = Rc::new(FakeProvider {
            service: service.clone(),
            receivers: RefCell::default(),
        });
        service_provider::set(Some(provider));
        service
    }

    #[test]
    fn parse_xml_replies_with_the_value() {
        let queue = TaskQueue::default();
        let _service = set_provider(false);
        let decoder = DataDecoder::new(queue.clone());
        let (slot, callback) = store::<Value>();

        decoder.parse_xml(
            "<hello>bonjour</hello>",
            XmlParser_WhitespaceBehavior::kIgnore,
            callback,
        );
        queue.run_until_idle();

        let result = slot.borrow_mut().take();
        assert_eq!(result, Some(Ok(Value::String("bonjour".to_string()))));
        service_provider::set(None);
    }

    #[test]
    fn parse_xml_reports_the_error_from_the_service() {
        let queue = TaskQueue::default();
        let _service = set_provider(false);
        let decoder = DataDecoder::new(queue.clone());
        let (slot, callback) = store::<Value>();

        decoder.parse_xml(
            "[\"not xml\"]",
            XmlParser_WhitespaceBehavior::kIgnore,
            callback,
        );
        queue.run_until_idle();

        let result = slot.borrow_mut().take();
        assert_eq!(result, Some(Err("syntax error".to_string())));
        service_provider::set(None);
    }

    #[test]
    fn a_parser_that_goes_away_fails_the_request() {
        let queue = TaskQueue::default();
        let _service = set_provider(true);
        let decoder = DataDecoder::new(queue.clone());
        let (slot, callback) = store::<Value>();

        decoder.parse_xml(
            "<hello>bonjour</hello>",
            XmlParser_WhitespaceBehavior::kIgnore,
            callback,
        );
        queue.run_until_idle();

        let result = slot.borrow_mut().take();
        assert_eq!(
            result,
            Some(Err("Data Decoder terminated unexpectedly".to_string()))
        );
        service_provider::set(None);
    }

    #[test]
    fn dropping_the_decoder_cancels_the_request() {
        let queue = TaskQueue::default();
        let _service = set_provider(false);
        let decoder = DataDecoder::new(queue.clone());
        let (slot, callback) = store::<Value>();

        decoder.parse_xml(
            "<hello>bonjour</hello>",
            XmlParser_WhitespaceBehavior::kIgnore,
            callback,
        );
        drop(decoder);
        queue.run_until_idle();

        assert!(slot.borrow().is_none());
        service_provider::set(None);
    }

    #[test]
    fn deflate_replies_through_the_gzipper() {
        let queue = TaskQueue::default();
        let _service = set_provider(false);
        let decoder = DataDecoder::new(queue.clone());
        let (slot, callback) = store::<Vec<u8>>();

        decoder.deflate(b"abc", callback);
        queue.run_until_idle();

        assert_eq!(slot.borrow_mut().take(), Some(Ok(b"cba".to_vec())));
        service_provider::set(None);
    }

    #[test]
    fn parse_xml_isolated_keeps_the_decoder_until_the_callback_ran() {
        let queue = TaskQueue::default();
        let _service = set_provider(false);
        let (slot, callback) = store::<Value>();

        parse_xml_isolated(
            &queue,
            "<hello>bonjour</hello>",
            XmlParser_WhitespaceBehavior::kIgnore,
            callback,
        );
        queue.run_until_idle();

        assert_eq!(
            slot.borrow_mut().take(),
            Some(Ok(Value::String("bonjour".to_string())))
        );
        service_provider::set(None);
    }

    #[test]
    #[should_panic(expected = "ServiceProvider::Set() must be called")]
    fn without_a_provider_or_an_in_process_service_the_decoder_panics() {
        service_provider::set(None);
        set_in_process_service(None);
        let queue = TaskQueue::default();
        let decoder = DataDecoder::new(queue.clone());
        let (_slot, callback) = store::<Value>();
        decoder.parse_xml(
            "<hello>bonjour</hello>",
            XmlParser_WhitespaceBehavior::kIgnore,
            callback,
        );
    }
}
