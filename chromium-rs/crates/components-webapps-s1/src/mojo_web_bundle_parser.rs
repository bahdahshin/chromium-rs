// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webapps/isolated_web_apps/reading/mojo_web_bundle_parser.{h,cc}`.
//!
//! The parser talks to a `WebBundleParserFactory` over Mojo pipes of
//! `chromium_mojom::bindings`. The factory binder is a closure that the caller
//! supplies, as in C++. A data source is either a file, which is given to the
//! factory through a [`BundleFile`], or any other strategy that implements
//! [`DataSourceCreatingStrategy`].
//!
//! Differences from the C++:
//! - `base::File` is not in any crate. [`BundleFile`] is the small part of it
//!   that this class calls: validity, the error text, duplication as a mojom
//!   `ReadOnlyFile`, and closing.
//! - The class is shared through an `Rc`, and the callbacks it gives to the
//!   parser hold a `Weak` to it. Dropping the [`MojoWebBundleParser`] therefore
//!   drops the callbacks that are still in flight, as the C++ does.
//! - The C++ closes the file on the thread pool and replies on the calling
//!   sequence. A [`BundleFile`] is a handle in this port, so it is closed on the
//!   calling thread, and the reply is posted to the [`TaskQueue`], as
//!   `PostTaskAndReply` does.
//! - The Mojo pipes need the [`TaskQueue`] of the thread, which the constructor
//!   takes.
//! - `base::Optional<GURL>` is the mojom `Url` that a `GURL` maps to over Mojo.
//! - The `CHECK`s of the C++ are `assert!`s, and the `DCHECK`s are
//!   `debug_assert!`s. The `CHECK(factory_binder_)` of the constructor is
//!   implied by the type, which cannot be null.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, PendingRemote, Remote};
use chromium_mojom::components::web_package::mojom::web_bundle_parser::{
    BundleDataSource, BundleIntegrityBlock, BundleIntegrityBlockParseError, BundleMetadata,
    BundleMetadataParseError, BundleParseErrorType, BundleResponse, BundleResponseParseError,
    WebBundleParser, WebBundleParserFactory,
};
use chromium_mojom::mojo::public::mojom::base::file::ReadOnlyFile;
use chromium_mojom::url::mojom::url::Url;

/// `kConnectionError`.
pub const CONNECTION_ERROR: &str = "Cannot connect to the remote parser service";

/// `WebBundleParser::ParseIntegrityBlockCallback`.
pub type ParseIntegrityBlockCallback =
    Box<dyn FnOnce(Option<BundleIntegrityBlock>, Option<BundleIntegrityBlockParseError>)>;
/// `WebBundleParser::ParseMetadataCallback`.
pub type ParseMetadataCallback =
    Box<dyn FnOnce(Option<BundleMetadata>, Option<BundleMetadataParseError>)>;
/// `WebBundleParser::ParseResponseCallback`.
pub type ParseResponseCallback =
    Box<dyn FnOnce(Option<BundleResponse>, Option<BundleResponseParseError>)>;

/// `MojoWebBundleParser::WebBundleParserFactoryBinder`: binds a receiver of the
/// factory to an implementation. It runs each time a connection is made, and
/// may run more than once, as a `RepeatingCallback` does.
pub type WebBundleParserFactoryBinder =
    Rc<dyn Fn(bindings::PendingReceiver<dyn WebBundleParserFactory>)>;

/// The part of `base::File` that the data sources of this class use.
pub trait BundleFile {
    /// `IsValid()`.
    fn is_valid(&self) -> bool;
    /// `base::File::ErrorToString(error_details())`.
    fn error_to_string(&self) -> String;
    /// `Duplicate()`, as the mojom `ReadOnlyFile` that the factory takes.
    fn duplicate(&self) -> ReadOnlyFile;
    /// `Close()`. Closing a file that is not valid does nothing.
    fn close(&mut self);
}

/// `DataSourceCreatingStrategy`: how the data source of a parser is made.
pub trait DataSourceCreatingStrategy {
    /// Checks that the connection can be established, e.g. that the source of
    /// the data is readable.
    fn expect_ready(&self) -> Result<(), String>;

    /// Creates the data source. `factory` binds the receiver on the side of the
    /// parser, and the returned remote is given to the parser.
    fn create_data_source(
        &self,
        queue: &TaskQueue,
        factory: &Remote<dyn WebBundleParserFactory>,
    ) -> PendingRemote<dyn BundleDataSource>;

    /// Closes the underlying source of data. `callback` runs once it is closed.
    fn close(&self, callback: Box<dyn FnOnce()>);
}

/// `FileDataSourceStrategy`: a data source that is a file.
pub struct FileDataSourceStrategy {
    queue: TaskQueue,
    file: RefCell<Box<dyn BundleFile>>,
}

impl FileDataSourceStrategy {
    /// `FileDataSourceStrategy(base::File file)`.
    pub fn new(queue: TaskQueue, file: Box<dyn BundleFile>) -> Self {
        Self {
            queue,
            file: RefCell::new(file),
        }
    }
}

impl DataSourceCreatingStrategy for FileDataSourceStrategy {
    fn expect_ready(&self) -> Result<(), String> {
        let file = self.file.borrow();
        if !file.is_valid() {
            return Err(file.error_to_string());
        }
        Ok(())
    }

    fn create_data_source(
        &self,
        queue: &TaskQueue,
        factory: &Remote<dyn WebBundleParserFactory>,
    ) -> PendingRemote<dyn BundleDataSource> {
        let (data_source_remote, data_source_receiver) =
            bindings::pipe::<dyn BundleDataSource>(queue);
        let file = self.file.borrow().duplicate();
        factory.call(move |binder| binder.bind_file_data_source(data_source_receiver, file));
        data_source_remote
    }

    fn close(&self, callback: Box<dyn FnOnce()>) {
        self.file.borrow_mut().close();
        self.queue.post(callback);
    }
}

impl Drop for FileDataSourceStrategy {
    fn drop(&mut self) {
        let file = self.file.get_mut();
        if file.is_valid() {
            file.close();
        }
    }
}

/// `MojoWebBundleParser::Connection`.
struct Connection {
    /// Kept so that the factory pipe lives as long as the connection, as in C++.
    _factory: Rc<Remote<dyn WebBundleParserFactory>>,
    parser: Rc<Remote<dyn WebBundleParser>>,
}

/// The state of [`MojoWebBundleParser`], shared with its callbacks through a
/// `Weak`.
struct Inner {
    queue: TaskQueue,
    base_url: Option<Url>,
    data_source_creator: Box<dyn DataSourceCreatingStrategy>,
    factory_binder: WebBundleParserFactoryBinder,

    connection: RefCell<Option<Connection>>,
    integrity_block_callback: RefCell<Option<ParseIntegrityBlockCallback>>,
    metadata_callback: RefCell<Option<ParseMetadataCallback>>,
    response_callbacks: RefCell<BTreeMap<usize, ParseResponseCallback>>,
    close_callback: RefCell<Option<Box<dyn FnOnce()>>>,
    response_callback_next_id: Cell<usize>,
}

/// Parses (Signed) Web Bundles with a `WebBundleParser` created by the
/// `WebBundleParserFactory` that the binder binds.
///
/// Every parsing method tries to reestablish the connection to the parser, if
/// necessary, before it returns an error.
pub struct MojoWebBundleParser {
    inner: Rc<Inner>,
}

/// `MojoWebBundleParser::GetFileStrategy`.
pub fn get_file_strategy(
    queue: TaskQueue,
    file: Box<dyn BundleFile>,
) -> Box<dyn DataSourceCreatingStrategy> {
    Box::new(FileDataSourceStrategy::new(queue, file))
}

fn reply_integrity_block_error(callback: ParseIntegrityBlockCallback, error: String) {
    callback(
        None,
        Some(BundleIntegrityBlockParseError {
            r#type: BundleParseErrorType::kParserInternalError,
            message: error,
        }),
    );
}

fn reply_metadata_error(callback: ParseMetadataCallback, error: String) {
    callback(
        None,
        Some(BundleMetadataParseError {
            r#type: BundleParseErrorType::kParserInternalError,
            message: error,
        }),
    );
}

fn reply_response_error(callback: ParseResponseCallback, error: String) {
    callback(
        None,
        Some(BundleResponseParseError {
            r#type: BundleParseErrorType::kParserInternalError,
            message: error,
        }),
    );
}

impl MojoWebBundleParser {
    /// `MojoWebBundleParser::is_connected`: true while there is a connection
    /// to a `WebBundleParser`.
    pub fn is_connected(&self) -> bool {
        self.inner.connection.borrow().is_some()
    }

    /// `MojoWebBundleParser(base_url, data_source_creator, factory_binder)`.
    pub fn new(
        queue: TaskQueue,
        base_url: Option<Url>,
        data_source_creator: Box<dyn DataSourceCreatingStrategy>,
        factory_binder: WebBundleParserFactoryBinder,
    ) -> Self {
        Self {
            inner: Rc::new(Inner {
                queue,
                base_url,
                data_source_creator,
                factory_binder,
                connection: RefCell::new(None),
                integrity_block_callback: RefCell::new(None),
                metadata_callback: RefCell::new(None),
                response_callbacks: RefCell::new(BTreeMap::new()),
                close_callback: RefCell::new(None),
                response_callback_next_id: Cell::new(0),
            }),
        }
    }

    /// `ParseIntegrityBlock`. Fails when it is called before the previous call
    /// has finished.
    pub fn parse_integrity_block(&self, callback: ParseIntegrityBlockCallback) {
        let inner = &self.inner;
        // This method is designed to be called once. So, allowing only once
        // simultaneous request is fine enough.
        let pending = inner.integrity_block_callback.borrow().is_some();
        if pending {
            reply_integrity_block_error(callback, CONNECTION_ERROR.to_string());
            return;
        }

        let parser = match inner.connect_if_necessary() {
            Ok(parser) => parser,
            Err(error) => {
                reply_integrity_block_error(callback, error);
                return;
            }
        };

        // The callback is stored before the call, so that a reply that arrives
        // at once finds it.
        *inner.integrity_block_callback.borrow_mut() = Some(callback);
        let weak = Rc::downgrade(inner);
        parser.call(move |parser| {
            parser.parse_integrity_block(Box::new(move |block, error| {
                if let Some(inner) = weak.upgrade() {
                    inner.on_integrity_block_parsed(block, error);
                }
            }));
        });
    }

    /// `ParseMetadata`. If `offset` is set, parsing starts there. Fails when it
    /// is called before the previous call has finished.
    pub fn parse_metadata(&self, offset: Option<u64>, callback: ParseMetadataCallback) {
        let inner = &self.inner;
        // This method is designed to be called once. So, allowing only once
        // simultaneous request is fine enough.
        let pending = inner.metadata_callback.borrow().is_some();
        if pending {
            reply_metadata_error(callback, CONNECTION_ERROR.to_string());
            return;
        }

        let parser = match inner.connect_if_necessary() {
            Ok(parser) => parser,
            Err(error) => {
                reply_metadata_error(callback, error);
                return;
            }
        };

        *inner.metadata_callback.borrow_mut() = Some(callback);
        let weak = Rc::downgrade(inner);
        parser.call(move |parser| {
            parser.parse_metadata(
                offset,
                Box::new(move |metadata, error| {
                    if let Some(inner) = weak.upgrade() {
                        inner.on_metadata_parsed(metadata, error);
                    }
                }),
            );
        });
    }

    /// `ParseResponse`. Several requests may be in flight. If the id of the next
    /// request is still in use after the counter wraps around, the new request
    /// fails with [`CONNECTION_ERROR`].
    pub fn parse_response(
        &self,
        response_offset: u64,
        response_length: u64,
        callback: ParseResponseCallback,
    ) {
        let inner = &self.inner;
        let next_id = inner.response_callback_next_id.get();
        let in_use = inner.response_callbacks.borrow().contains_key(&next_id);
        if in_use {
            reply_response_error(callback, CONNECTION_ERROR.to_string());
            return;
        }

        let parser = match inner.connect_if_necessary() {
            Ok(parser) => parser,
            Err(error) => {
                reply_response_error(callback, error);
                return;
            }
        };

        let callback_id = next_id;
        inner.response_callback_next_id.set(next_id.wrapping_add(1));
        inner
            .response_callbacks
            .borrow_mut()
            .insert(callback_id, callback);
        let weak = Rc::downgrade(inner);
        parser.call(move |parser| {
            parser.parse_response(
                response_offset,
                response_length,
                Box::new(move |response, error| {
                    if let Some(inner) = weak.upgrade() {
                        inner.on_response_parsed(callback_id, response, error);
                    }
                }),
            );
        });
    }

    /// `Close`. Closes the data source, and runs `callback` when it is closed.
    /// The callback does not run if this object is dropped first.
    pub fn close(&self, callback: Box<dyn FnOnce()>) {
        self.inner.close(callback);
    }
}

impl Inner {
    /// `ConnectIfNecessary`. Returns the parser of the connection.
    fn connect_if_necessary(self: &Rc<Self>) -> Result<Rc<Remote<dyn WebBundleParser>>, String> {
        if let Some(connection) = self.connection.borrow().as_ref() {
            return Ok(Rc::clone(&connection.parser));
        }

        self.data_source_creator.expect_ready()?;

        let factory = self.get_factory();
        let data_source = self
            .data_source_creator
            .create_data_source(&self.queue, &factory);
        let (parser_pending, parser_receiver) = bindings::pipe::<dyn WebBundleParser>(&self.queue);
        let base_url = self.base_url.clone();
        factory.call(move |binder| {
            binder.get_parser_for_data_source(parser_receiver, base_url, data_source);
        });

        let parser = Rc::new(parser_pending.bind());
        let weak = Rc::downgrade(self);
        parser.set_disconnect_handler(move || {
            if let Some(inner) = weak.upgrade() {
                inner.on_disconnect();
            }
        });
        *self.connection.borrow_mut() = Some(Connection {
            _factory: factory,
            parser: Rc::clone(&parser),
        });
        Ok(parser)
    }

    /// `GetFactory`: binds a new factory. The C++ keeps the factory in the
    /// connection, and the connection is made only when there is none.
    fn get_factory(&self) -> Rc<Remote<dyn WebBundleParserFactory>> {
        let (factory_pending, factory_receiver) =
            bindings::pipe::<dyn WebBundleParserFactory>(&self.queue);
        (self.factory_binder)(factory_receiver);
        Rc::new(factory_pending.bind())
    }

    /// `OnDisconnect`. Replies to every call in flight with [`CONNECTION_ERROR`].
    fn on_disconnect(self: &Rc<Self>) {
        // The connection is dropped first. Any of the callbacks below can drop
        // the object, so no borrow is held while they run.
        let connection = self.connection.borrow_mut().take();
        assert!(connection.is_some(), "CHECK(connection_)");
        drop(connection);

        let integrity_block_callback = self.integrity_block_callback.borrow_mut().take();
        let metadata_callback = self.metadata_callback.borrow_mut().take();
        let response_callbacks = std::mem::take(&mut *self.response_callbacks.borrow_mut());
        let close_callback = self.close_callback.borrow_mut().take();

        if let Some(callback) = integrity_block_callback {
            reply_integrity_block_error(callback, CONNECTION_ERROR.to_string());
        }
        if let Some(callback) = metadata_callback {
            reply_metadata_error(callback, CONNECTION_ERROR.to_string());
        }
        for (_, callback) in response_callbacks {
            reply_response_error(callback, CONNECTION_ERROR.to_string());
        }
        if let Some(callback) = close_callback {
            callback();
        }
    }

    fn on_integrity_block_parsed(
        &self,
        block: Option<BundleIntegrityBlock>,
        error: Option<BundleIntegrityBlockParseError>,
    ) {
        let callback = self.integrity_block_callback.borrow_mut().take();
        debug_assert!(callback.is_some(), "DCHECK(!integrity_block_callback_)");
        if let Some(callback) = callback {
            callback(block, error);
        }
    }

    fn on_metadata_parsed(
        &self,
        metadata: Option<BundleMetadata>,
        error: Option<BundleMetadataParseError>,
    ) {
        let callback = self.metadata_callback.borrow_mut().take();
        debug_assert!(callback.is_some(), "DCHECK(!metadata_callback_)");
        if let Some(callback) = callback {
            callback(metadata, error);
        }
    }

    fn on_response_parsed(
        &self,
        callback_id: usize,
        response: Option<BundleResponse>,
        error: Option<BundleResponseParseError>,
    ) {
        let callback = self.response_callbacks.borrow_mut().remove(&callback_id);
        let Some(callback) = callback else {
            panic!("CHECK(it != response_callbacks_.end())");
        };
        callback(response, error);
    }

    /// `Close`.
    fn close(self: &Rc<Self>, callback: Box<dyn FnOnce()>) {
        // The previous callback, if any, is dropped after the borrow ends.
        let previous = self.close_callback.replace(Some(callback));
        drop(previous);

        let parser = self
            .connection
            .borrow()
            .as_ref()
            .map(|connection| Rc::clone(&connection.parser));
        match parser {
            Some(parser) => {
                let weak = Rc::downgrade(self);
                parser.call(move |parser| {
                    parser.close(Box::new(move || {
                        if let Some(inner) = weak.upgrade() {
                            inner.close_data_source_creator();
                        }
                    }));
                });
            }
            None => self.close_data_source_creator(),
        }
    }

    fn close_data_source_creator(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.data_source_creator.close(Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                inner.reply_closed();
            }
        }));
    }

    fn reply_closed(&self) {
        let callback = self.close_callback.borrow_mut().take();
        let Some(callback) = callback else {
            panic!("CHECK(!close_callback_.is_null())");
        };
        callback();
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Weak;

    use chromium_mojom::bindings::{Handle, PendingReceiver, Receiver, ReceiverSet};

    use super::*;

    /// The error of the fake parser and of the fake data source.
    const FAKE_ERROR: &str = "fake parser error";

    /// A slot that a callback fills, and a test reads.
    struct Pending<T>(Rc<RefCell<Option<T>>>);

    impl<T> Clone for Pending<T> {
        fn clone(&self) -> Self {
            Self(Rc::clone(&self.0))
        }
    }

    impl<T> Pending<T> {
        fn new() -> Self {
            Self(Rc::new(RefCell::new(None)))
        }
        fn set(&self, value: T) {
            let previous = self.0.replace(Some(value));
            drop(previous);
        }
        fn take(&self) -> Option<T> {
            self.0.borrow_mut().take()
        }
        fn is_ready(&self) -> bool {
            self.0.borrow().is_some()
        }
    }

    type IntegrityResult = (
        Option<BundleIntegrityBlock>,
        Option<BundleIntegrityBlockParseError>,
    );
    type MetadataResult = (Option<BundleMetadata>, Option<BundleMetadataParseError>);
    type ResponseResult = (Option<BundleResponse>, Option<BundleResponseParseError>);

    fn integrity_callback(slot: &Pending<IntegrityResult>) -> ParseIntegrityBlockCallback {
        let slot = slot.clone();
        Box::new(
            move |block: Option<BundleIntegrityBlock>,
                  error: Option<BundleIntegrityBlockParseError>| {
                slot.set((block, error));
            },
        )
    }

    fn metadata_callback(slot: &Pending<MetadataResult>) -> ParseMetadataCallback {
        let slot = slot.clone();
        Box::new(
            move |metadata: Option<BundleMetadata>, error: Option<BundleMetadataParseError>| {
                slot.set((metadata, error));
            },
        )
    }

    fn response_callback(slot: &Pending<ResponseResult>) -> ParseResponseCallback {
        let slot = slot.clone();
        Box::new(
            move |response: Option<BundleResponse>, error: Option<BundleResponseParseError>| {
                slot.set((response, error));
            },
        )
    }

    fn close_callback(slot: &Pending<()>) -> Box<dyn FnOnce()> {
        let slot = slot.clone();
        Box::new(move || slot.set(()))
    }

    /// A [`BundleFile`] that stands for a file that is open, or that is not.
    struct FakeFile {
        valid: bool,
        error: String,
    }

    impl BundleFile for FakeFile {
        fn is_valid(&self) -> bool {
            self.valid
        }
        fn error_to_string(&self) -> String {
            self.error.clone()
        }
        fn duplicate(&self) -> ReadOnlyFile {
            ReadOnlyFile {
                fd: Handle(1),
                r#async: false,
            }
        }
        fn close(&mut self) {
            self.valid = false;
        }
    }

    /// `base::File` of a file that exists.
    fn open_file() -> Box<dyn BundleFile> {
        Box::new(FakeFile {
            valid: true,
            error: String::new(),
        })
    }

    /// `base::File` of a file that does not exist.
    fn missing_file() -> Box<dyn BundleFile> {
        Box::new(FakeFile {
            valid: false,
            error: "FILE_ERROR_NOT_FOUND".to_string(),
        })
    }

    /// `MockDataSource`: with `hold_reads`, `Read()` keeps its callbacks pending
    /// instead of replying.
    /// A read callback of the fake data source.
    type ReadCallback = Box<dyn FnOnce(Option<Vec<u8>>)>;

    struct DataSourceState {
        hold_reads: bool,
        pending_reads: RefCell<Vec<ReadCallback>>,
        is_closed: Cell<bool>,
    }

    /// The data source that a pipe serves. It holds the state through an `Rc`,
    /// and the test holds the same state.
    struct DataSourceTarget(Rc<DataSourceState>);

    impl BundleDataSource for DataSourceTarget {
        fn read(&self, _offset: u64, _length: u64, callback: Box<dyn FnOnce(Option<Vec<u8>>)>) {
            if self.0.hold_reads {
                self.0.pending_reads.borrow_mut().push(callback);
                return;
            }
            callback(None);
        }
        fn length(&self, callback: Box<dyn FnOnce(i64)>) {
            callback(0);
        }
        fn is_random_access_context(&self, callback: Box<dyn FnOnce(bool)>) {
            callback(false);
        }
        fn close(&self, callback: Box<dyn FnOnce()>) {
            self.0.is_closed.set(true);
            callback();
        }
    }

    /// `TestDataSourceCreatingStrategy`: makes a data source that is not a file.
    struct TestStrategy {
        queue: TaskQueue,
        hold_reads: bool,
        state: RefCell<Option<Rc<DataSourceState>>>,
        receiver: RefCell<Option<Receiver<dyn BundleDataSource>>>,
        is_closed: Cell<bool>,
    }

    impl TestStrategy {
        fn new(queue: TaskQueue, hold_reads: bool) -> Rc<Self> {
            Rc::new(Self {
                queue,
                hold_reads,
                state: RefCell::new(None),
                receiver: RefCell::new(None),
                is_closed: Cell::new(false),
            })
        }

        fn is_strategy_closed(&self) -> bool {
            self.is_closed.get()
        }

        fn is_data_source_closed(&self) -> bool {
            match self.state.borrow().as_ref() {
                Some(state) => state.is_closed.get(),
                None => true,
            }
        }

        fn has_pending_reads(&self) -> bool {
            match self.state.borrow().as_ref() {
                Some(state) => !state.pending_reads.borrow().is_empty(),
                None => false,
            }
        }
    }

    impl DataSourceCreatingStrategy for Rc<TestStrategy> {
        fn expect_ready(&self) -> Result<(), String> {
            Ok(())
        }

        fn create_data_source(
            &self,
            queue: &TaskQueue,
            _factory: &Remote<dyn WebBundleParserFactory>,
        ) -> PendingRemote<dyn BundleDataSource> {
            let (remote, receiver) = bindings::pipe::<dyn BundleDataSource>(queue);
            let state = Rc::new(DataSourceState {
                hold_reads: self.hold_reads,
                pending_reads: RefCell::new(Vec::new()),
                is_closed: Cell::new(false),
            });
            let target: Rc<dyn BundleDataSource> = Rc::new(DataSourceTarget(Rc::clone(&state)));
            let receiver = receiver.bind(target);
            *self.state.borrow_mut() = Some(state);
            *self.receiver.borrow_mut() = Some(receiver);
            remote
        }

        fn close(&self, callback: Box<dyn FnOnce()>) {
            self.is_closed.set(true);
            self.queue.post(callback);
        }
    }

    /// `MockFactory::MockParser`. It does what the parser does in the tests: it
    /// fails a response whose data cannot be read, and, when it is closed,
    /// fails the responses in flight, closes the data source, and then replies.
    struct MockParser {
        data_source: Remote<dyn BundleDataSource>,
        integrity_block_called: Cell<bool>,
        metadata_called: Cell<bool>,
        response_called: Cell<bool>,
        integrity_block_callback: RefCell<Option<ParseIntegrityBlockCallback>>,
        metadata_callback: RefCell<Option<ParseMetadataCallback>>,
        response_callbacks: RefCell<BTreeMap<u64, ParseResponseCallback>>,
        next_response_id: Cell<u64>,
    }

    impl MockParser {
        fn new(data_source: Remote<dyn BundleDataSource>) -> Rc<Self> {
            Rc::new(Self {
                data_source,
                integrity_block_called: Cell::new(false),
                metadata_called: Cell::new(false),
                response_called: Cell::new(false),
                integrity_block_callback: RefCell::new(None),
                metadata_callback: RefCell::new(None),
                response_callbacks: RefCell::new(BTreeMap::new()),
                next_response_id: Cell::new(0),
            })
        }

        fn fail_response(&self, id: u64) {
            let callback = self.response_callbacks.borrow_mut().remove(&id);
            if let Some(callback) = callback {
                reply_response_error(callback, FAKE_ERROR.to_string());
            }
        }
    }

    /// The target that a parser pipe serves. It holds the parser through an
    /// `Rc`, and the factory holds the receiver, so that no cycle forms.
    struct ParserTarget(Rc<MockParser>);

    impl WebBundleParser for ParserTarget {
        fn parse_integrity_block(&self, callback: ParseIntegrityBlockCallback) {
            self.0.integrity_block_called.set(true);
            let previous = self.0.integrity_block_callback.replace(Some(callback));
            drop(previous);
        }

        fn parse_metadata(&self, _offset: Option<u64>, callback: ParseMetadataCallback) {
            self.0.metadata_called.set(true);
            let previous = self.0.metadata_callback.replace(Some(callback));
            drop(previous);
        }

        fn parse_response(
            &self,
            response_offset: u64,
            response_length: u64,
            callback: ParseResponseCallback,
        ) {
            self.0.response_called.set(true);
            let id = self.0.next_response_id.get();
            self.0.next_response_id.set(id + 1);
            self.0.response_callbacks.borrow_mut().insert(id, callback);
            let weak = Rc::downgrade(&self.0);
            self.0.data_source.call(move |data_source| {
                data_source.read(
                    response_offset,
                    response_length,
                    Box::new(move |buffer: Option<Vec<u8>>| {
                        if buffer.is_none() {
                            if let Some(parser) = weak.upgrade() {
                                parser.fail_response(id);
                            }
                        }
                    }),
                );
            });
        }

        fn close(&self, callback: Box<dyn FnOnce()>) {
            let pending = std::mem::take(&mut *self.0.response_callbacks.borrow_mut());
            for (_, response) in pending {
                reply_response_error(response, FAKE_ERROR.to_string());
            }
            self.0
                .data_source
                .call(move |data_source| data_source.close(callback));
        }
    }

    /// `MockFactory`: binds the factory pipes, and creates a [`MockParser`] for
    /// each data source.
    struct MockFactory {
        receivers: ReceiverSet<dyn WebBundleParserFactory>,
        parser: RefCell<Option<Rc<MockParser>>>,
        parser_receiver: RefCell<Option<Receiver<dyn WebBundleParser>>>,
    }

    /// The target that a factory pipe serves.
    struct FactoryTarget(Weak<MockFactory>);

    impl WebBundleParserFactory for FactoryTarget {
        fn get_parser_for_data_source(
            &self,
            receiver: PendingReceiver<dyn WebBundleParser>,
            _base_url: Option<Url>,
            data_source: PendingRemote<dyn BundleDataSource>,
        ) {
            let Some(factory) = self.0.upgrade() else {
                return;
            };
            let parser = MockParser::new(data_source.bind());
            let target: Rc<dyn WebBundleParser> = Rc::new(ParserTarget(Rc::clone(&parser)));
            let receiver = receiver.bind(target);
            let previous_receiver = factory.parser_receiver.replace(Some(receiver));
            drop(previous_receiver);
            let previous = factory.parser.replace(Some(parser));
            drop(previous);
        }

        fn bind_file_data_source(
            &self,
            receiver: PendingReceiver<dyn BundleDataSource>,
            file: ReadOnlyFile,
        ) {
            // The mock does not serve files. The receiver is dropped, which
            // closes the pipe. The file is a plain value here, so it is
            // released by letting it go out of scope.
            drop(receiver);
            let _ = file;
        }
    }

    impl MockFactory {
        fn new() -> Rc<Self> {
            Rc::new(Self {
                receivers: ReceiverSet::default(),
                parser: RefCell::new(None),
                parser_receiver: RefCell::new(None),
            })
        }

        /// `GetFactoryBinder`: the binder that adds a receiver to this factory.
        fn binder(self: &Rc<Self>) -> WebBundleParserFactoryBinder {
            let factory = Rc::clone(self);
            Rc::new(
                move |receiver: PendingReceiver<dyn WebBundleParserFactory>| {
                    let target: Rc<dyn WebBundleParserFactory> =
                        Rc::new(FactoryTarget(Rc::downgrade(&factory)));
                    factory.receivers.add(target, receiver);
                },
            )
        }

        fn is_bound(&self) -> bool {
            !self.receivers.is_empty()
        }

        fn created_parser(&self) -> Option<Rc<MockParser>> {
            self.parser.borrow().as_ref().map(Rc::clone)
        }

        /// `MockParser::Disconnect`: closes the parser pipe.
        fn disconnect_parser(&self) {
            let receiver = self.parser_receiver.borrow_mut().take();
            drop(receiver);
        }
    }

    /// `MojoWebBundleParserTest`. A `FileDataSourceStrategy` over a fake file,
    /// with a fake factory.
    fn file_parser(
        queue: &TaskQueue,
        factory: &Rc<MockFactory>,
        file: Box<dyn BundleFile>,
    ) -> MojoWebBundleParser {
        MojoWebBundleParser::new(
            queue.clone(),
            None,
            get_file_strategy(queue.clone(), file),
            factory.binder(),
        )
    }

    #[test]
    fn open_invalid_file() {
        let queue = TaskQueue::default();
        let factory = MockFactory::new();
        let parser = file_parser(&queue, &factory, missing_file());

        let metadata = Pending::new();
        parser.parse_metadata(None, metadata_callback(&metadata));
        let (metadata_value, metadata_error) = metadata.take().expect("metadata parsed");
        assert!(metadata_value.is_none());
        let metadata_error = metadata_error.expect("error");
        assert_eq!(metadata_error.message, "FILE_ERROR_NOT_FOUND");

        let response = Pending::new();
        parser.parse_response(0, 0, response_callback(&response));
        let (response_value, response_error) = response.take().expect("response parsed");
        assert!(response_value.is_none());
        let response_error = response_error.expect("error");
        assert_eq!(response_error.message, "FILE_ERROR_NOT_FOUND");

        // The factory is never bound, since the file is not ready.
        assert!(!factory.is_bound());
    }

    #[test]
    fn use_mock_factory() {
        let queue = TaskQueue::default();
        let factory = MockFactory::new();
        assert!(factory.created_parser().is_none());

        let parser = file_parser(&queue, &factory, open_file());

        // The factory is bound, and the parser created, on the first call to a
        // parsing function.
        assert!(!factory.is_bound());

        let integrity = Pending::new();
        parser.parse_integrity_block(integrity_callback(&integrity));
        queue.run_until_idle();
        let created = factory.created_parser().expect("parser created");
        assert!(created.integrity_block_called.get());
        assert!(!created.metadata_called.get());
        assert!(!created.response_called.get());

        let metadata = Pending::new();
        parser.parse_metadata(None, metadata_callback(&metadata));
        queue.run_until_idle();
        assert!(created.metadata_called.get());
        assert!(created.integrity_block_called.get());
        assert!(!created.response_called.get());

        let response = Pending::new();
        parser.parse_response(0, 0, response_callback(&response));
        queue.run_until_idle();
        assert!(created.response_called.get());
        assert!(created.integrity_block_called.get());
        assert!(created.metadata_called.get());
    }

    #[test]
    fn connection_error() {
        let queue = TaskQueue::default();
        let factory = MockFactory::new();

        // The integrity block callback deletes the parser, as in C++. The parser
        // is kept in a slot so that the callback can take it out.
        let parser_slot: Rc<RefCell<Option<MojoWebBundleParser>>> = Rc::new(RefCell::new(Some(
            file_parser(&queue, &factory, open_file()),
        )));

        let integrity = Pending::new();
        let integrity_in_callback = integrity.clone();
        let slot_in_callback = Rc::clone(&parser_slot);
        let callback: ParseIntegrityBlockCallback = Box::new(
            move |block: Option<BundleIntegrityBlock>,
                  error: Option<BundleIntegrityBlockParseError>| {
                // Deletes the parser synchronously from this callback.
                let parser = slot_in_callback.borrow_mut().take();
                drop(parser);
                integrity_in_callback.set((block, error));
            },
        );
        {
            let slot = parser_slot.borrow();
            let parser = slot.as_ref().expect("parser");
            parser.parse_integrity_block(callback);
        }
        queue.run_until_idle();
        let created = factory.created_parser().expect("parser created");
        assert!(created.integrity_block_called.get());

        let metadata = Pending::new();
        let response = Pending::new();
        {
            let slot = parser_slot.borrow();
            let parser = slot.as_ref().expect("parser");
            parser.parse_metadata(None, metadata_callback(&metadata));
        }
        queue.run_until_idle();
        assert!(created.metadata_called.get());
        {
            let slot = parser_slot.borrow();
            let parser = slot.as_ref().expect("parser");
            parser.parse_response(0, 0, response_callback(&response));
        }
        queue.run_until_idle();
        assert!(created.response_called.get());

        assert!(!integrity.is_ready());
        assert!(!metadata.is_ready());
        assert!(!response.is_ready());

        factory.disconnect_parser();
        queue.run_until_idle();

        let (integrity_block, integrity_error) = integrity.take().expect("integrity replied");
        assert!(integrity_block.is_none());
        let integrity_error = integrity_error.expect("error");
        assert_eq!(
            integrity_error.r#type,
            BundleParseErrorType::kParserInternalError
        );
        assert_eq!(integrity_error.message, CONNECTION_ERROR);

        let (metadata_value, metadata_error) = metadata.take().expect("metadata replied");
        assert!(metadata_value.is_none());
        let metadata_error = metadata_error.expect("error");
        assert_eq!(
            metadata_error.r#type,
            BundleParseErrorType::kParserInternalError
        );
        assert_eq!(metadata_error.message, CONNECTION_ERROR);

        let (response_value, response_error) = response.take().expect("response replied");
        assert!(response_value.is_none());
        let response_error = response_error.expect("error");
        assert_eq!(
            response_error.r#type,
            BundleParseErrorType::kParserInternalError
        );
        assert_eq!(response_error.message, CONNECTION_ERROR);
    }

    #[test]
    fn close() {
        let queue = TaskQueue::default();
        let factory = MockFactory::new();
        let strategy = TestStrategy::new(queue.clone(), false);
        let parser = MojoWebBundleParser::new(
            queue.clone(),
            None,
            Box::new(Rc::clone(&strategy)),
            factory.binder(),
        );

        assert!(!strategy.is_strategy_closed());
        assert!(strategy.is_data_source_closed());

        let response = Pending::new();
        parser.parse_response(0, 0, response_callback(&response));
        queue.run_until_idle();
        assert!(response.is_ready());

        assert!(!strategy.is_strategy_closed());
        assert!(!strategy.is_data_source_closed());

        let closed = Pending::new();
        parser.close(close_callback(&closed));
        queue.run_until_idle();
        assert!(closed.is_ready());

        // Check that parser has closed the data source.
        assert!(strategy.is_strategy_closed());
        assert!(strategy.is_data_source_closed());
    }

    #[test]
    fn close_with_read_in_flight() {
        let queue = TaskQueue::default();
        let factory = MockFactory::new();
        let strategy = TestStrategy::new(queue.clone(), true);
        let parser = MojoWebBundleParser::new(
            queue.clone(),
            None,
            Box::new(Rc::clone(&strategy)),
            factory.binder(),
        );

        let response = Pending::new();
        parser.parse_response(0, 1, response_callback(&response));
        queue.run_until_idle();
        assert!(strategy.has_pending_reads());

        let closed = Pending::new();
        parser.close(close_callback(&closed));
        queue.run_until_idle();
        assert!(closed.is_ready());
        assert!(strategy.is_strategy_closed());
        assert!(strategy.is_data_source_closed());

        // The response is answered by the time the parser is closed, even though
        // the data source never answers its read.
        let (response_value, response_error) = response.take().expect("response answered");
        assert!(response_value.is_none());
        let response_error = response_error.expect("error");
        assert_eq!(
            response_error.r#type,
            BundleParseErrorType::kParserInternalError
        );
    }
}
