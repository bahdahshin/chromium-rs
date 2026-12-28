// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Mojo message pipes within one thread.
//!
//! A stand-in for `mojo/public/cpp/bindings`. `T` is a generated trait, such as
//! `dyn network::mojom::CookieManager`.
//!
//! - Calls are posted to the [`TaskQueue`] and arrive in order, never at once.
//! - Calls made before the receiver is bound wait for it.
//! - Dropping one end closes the pipe. The other end's disconnect handler runs
//!   after the calls that were made before.
//!
//! Difference from the C++: a reply callback runs as soon as the implementation
//! calls it. In C++ the reply is a message too, and arrives later.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::rc::Rc;

use chromium_base::task::TaskQueue;

type Call<T> = Box<dyn FnOnce(&T)>;
type Handler = Box<dyn FnOnce()>;
type ClosedHandler = Rc<dyn Fn(u64)>;

struct Pipe<T: ?Sized> {
    queue: TaskQueue,
    target: RefCell<Option<Rc<T>>>,
    calls: RefCell<VecDeque<Call<T>>>,
    remote_open: Cell<bool>,
    receiver_open: Cell<bool>,
    on_remote_closed: RefCell<Option<Handler>>,
    on_receiver_closed: RefCell<Option<Handler>>,
}

impl<T: ?Sized + 'static> Pipe<T> {
    fn post(self: &Rc<Self>, run: fn(&Rc<Self>)) {
        let pipe = self.clone();
        self.queue.post(move || run(&pipe));
    }

    fn deliver_one(self: &Rc<Self>) {
        // The borrows end before the call, which can use the pipe again.
        let Some(target) = self.target.borrow().clone() else {
            return;
        };
        let call = self.calls.borrow_mut().pop_front();
        if let Some(call) = call {
            call(&target);
        }
    }

    fn report_remote_closed(self: &Rc<Self>) {
        let ready = !self.remote_open.get()
            && self.receiver_open.get()
            && self.target.borrow().is_some()
            && self.calls.borrow().is_empty();
        let handler = if ready {
            self.on_remote_closed.take()
        } else {
            None
        };
        if let Some(handler) = handler {
            handler();
        }
    }

    fn report_receiver_closed(self: &Rc<Self>) {
        let ready = !self.receiver_open.get() && self.remote_open.get();
        let handler = if ready {
            self.on_receiver_closed.take()
        } else {
            None
        };
        if let Some(handler) = handler {
            handler();
        }
    }

    fn close_remote(self: &Rc<Self>) {
        self.remote_open.set(false);
        drop(self.on_receiver_closed.take());
        self.post(Self::report_remote_closed);
    }

    fn close_receiver(self: &Rc<Self>) {
        self.receiver_open.set(false);
        drop(self.on_remote_closed.take());
        drop(self.target.take());
        drop(self.calls.take());
        self.post(Self::report_receiver_closed);
    }
}

macro_rules! end {
    ($(#[$doc:meta])* $name:ident, $close:ident) => {
        $(#[$doc])*
        pub struct $name<T: ?Sized + 'static>(Option<Rc<Pipe<T>>>);

        impl<T: ?Sized + 'static> Drop for $name<T> {
            fn drop(&mut self) {
                if let Some(pipe) = self.0.take() {
                    pipe.$close();
                }
            }
        }
        impl<T: ?Sized + 'static> fmt::Debug for $name<T> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(stringify!($name))
            }
        }
    };
}

end!(
    /// `mojo::PendingRemote<T>`: the calling end, before it is bound.
    PendingRemote,
    close_remote
);
end!(
    /// `mojo::PendingReceiver<T>`: the implementing end, before it is bound.
    PendingReceiver,
    close_receiver
);
end!(
    /// `mojo::Remote<T>`: makes calls.
    Remote,
    close_remote
);
end!(
    /// `mojo::Receiver<T>`: passes calls on to an implementation.
    Receiver,
    close_receiver
);

/// Creates both ends of a pipe, like `InitWithNewPipeAndPassReceiver()`.
pub fn pipe<T: ?Sized + 'static>(queue: &TaskQueue) -> (PendingRemote<T>, PendingReceiver<T>) {
    let pipe = Rc::new(Pipe {
        queue: queue.clone(),
        target: RefCell::new(None),
        calls: RefCell::default(),
        remote_open: Cell::new(true),
        receiver_open: Cell::new(true),
        on_remote_closed: RefCell::new(None),
        on_receiver_closed: RefCell::new(None),
    });
    (
        PendingRemote(Some(pipe.clone())),
        PendingReceiver(Some(pipe)),
    )
}

impl<T: ?Sized + 'static> PendingRemote<T> {
    pub fn bind(mut self) -> Remote<T> {
        Remote(self.0.take())
    }
}

impl<T: ?Sized + 'static> PendingReceiver<T> {
    /// Starts delivering calls, first the ones that already wait.
    pub fn bind(mut self, target: Rc<T>) -> Receiver<T> {
        let pipe = self.0.take();
        if let Some(pipe) = &pipe {
            pipe.target.replace(Some(target));
            let waiting = pipe.calls.borrow().len();
            for _ in 0..waiting {
                pipe.post(Pipe::deliver_one);
            }
            pipe.post(Pipe::report_remote_closed);
        }
        Receiver(pipe)
    }
}

impl<T: ?Sized + 'static> Remote<T> {
    /// Posts a call: `remote.call(move |t| t.set_name(name))`. Does nothing if
    /// the other end is closed, so that a reply callback is dropped.
    pub fn call(&self, call: impl FnOnce(&T) + 'static) {
        if let Some(pipe) = self.0.as_ref().filter(|pipe| pipe.receiver_open.get()) {
            pipe.calls.borrow_mut().push_back(Box::new(call));
            pipe.post(Pipe::deliver_one);
        }
    }

    /// Whether the other end still exists.
    pub fn is_connected(&self) -> bool {
        self.0.as_ref().is_some_and(|pipe| pipe.receiver_open.get())
    }

    /// Runs `handler` once when the other end is dropped, also if it already is.
    pub fn set_disconnect_handler(&self, handler: impl FnOnce() + 'static) {
        if let Some(pipe) = &self.0 {
            pipe.on_receiver_closed.replace(Some(Box::new(handler)));
            pipe.post(Pipe::report_receiver_closed);
        }
    }

    /// `Unbind()`.
    pub fn unbind(mut self) -> PendingRemote<T> {
        PendingRemote(self.0.take())
    }
}

impl<T: ?Sized + 'static> Receiver<T> {
    pub fn set_disconnect_handler(&self, handler: impl FnOnce() + 'static) {
        if let Some(pipe) = &self.0 {
            pipe.on_remote_closed.replace(Some(Box::new(handler)));
            pipe.post(Pipe::report_remote_closed);
        }
    }
}

struct Set<E> {
    next: Cell<u64>,
    ends: RefCell<BTreeMap<u64, E>>,
    on_closed: RefCell<Option<ClosedHandler>>,
}

impl<E> Set<E> {
    fn insert(self: &Rc<Self>, end: E, watch: impl FnOnce(&E, Handler)) -> u64
    where
        E: 'static,
    {
        let id = self.next.get();
        self.next.set(id + 1);
        let set = Rc::downgrade(self);
        watch(
            &end,
            Box::new(move || {
                let Some(set) = set.upgrade() else { return };
                let end = set.ends.borrow_mut().remove(&id);
                drop(end);
                let handler = set.on_closed.borrow().clone();
                if let Some(handler) = handler {
                    handler(id);
                }
            }),
        );
        self.ends.borrow_mut().insert(id, end);
        id
    }
}

macro_rules! set {
    ($(#[$doc:meta])* $name:ident, $end:ident) => {
        $(#[$doc])*
        pub struct $name<T: ?Sized + 'static>(Rc<Set<$end<T>>>);

        impl<T: ?Sized + 'static> Default for $name<T> {
            fn default() -> Self {
                Self(Rc::new(Set {
                    next: Cell::new(1),
                    ends: RefCell::default(),
                    on_closed: RefCell::new(None),
                }))
            }
        }
        impl<T: ?Sized + 'static> $name<T> {
            /// Returns false if there is no such entry.
            pub fn remove(&self, id: u64) -> bool {
                let end = self.0.ends.borrow_mut().remove(&id);
                end.is_some()
            }
            pub fn clear(&self) {
                drop(self.0.ends.take());
            }
            pub fn len(&self) -> usize {
                self.0.ends.borrow().len()
            }
            pub fn is_empty(&self) -> bool {
                self.len() == 0
            }
            /// Runs with the id after an entry is removed because its other end
            /// closed.
            pub fn set_disconnect_handler(&self, handler: impl Fn(u64) + 'static) {
                self.0.on_closed.replace(Some(Rc::new(handler)));
            }
        }
    };
}

set!(
    /// `mojo::ReceiverSet<T>`. The id stands for `ReceiverId`.
    ReceiverSet,
    Receiver
);
set!(
    /// `mojo::RemoteSet<T>`. The id stands for `RemoteSetElementId`.
    RemoteSet,
    Remote
);

impl<T: ?Sized + 'static> ReceiverSet<T> {
    pub fn add(&self, target: Rc<T>, receiver: PendingReceiver<T>) -> u64 {
        self.0.insert(receiver.bind(target), |end, handler| {
            end.set_disconnect_handler(handler)
        })
    }
}

impl<T: ?Sized + 'static> RemoteSet<T> {
    pub fn add(&self, remote: PendingRemote<T>) -> u64 {
        self.0.insert(remote.bind(), |end, handler| {
            end.set_disconnect_handler(handler)
        })
    }
    /// Makes the same call on every remote, in the order they were added.
    pub fn call_all(&self, call: impl Fn(&T) + Clone + 'static) {
        for remote in self.0.ends.borrow().values() {
            remote.call(call.clone());
        }
    }
}

/// `mojo::ScopedHandle` and platform handles: a number that the caller assigns.
#[derive(Debug, PartialEq, Eq)]
pub struct Handle(pub u64);

/// `mojo::ScopedInterfaceEndpointHandle`: a number that the caller assigns.
#[derive(Debug, PartialEq, Eq)]
pub struct InterfaceEndpointHandle(pub u64);

#[derive(Default)]
struct DataPipe {
    data: RefCell<VecDeque<u8>>,
    capacity: usize,
    producer_open: Cell<bool>,
    consumer_open: Cell<bool>,
}

/// Why a data pipe cannot be used now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataPipeError {
    /// `MOJO_RESULT_SHOULD_WAIT`: empty, or full.
    ShouldWait,
    /// `MOJO_RESULT_FAILED_PRECONDITION`: the other end is closed.
    Closed,
}

/// The value of a `[Native]` struct, for example a `net::RedirectInfo` in a
/// `URLRequestRedirectInfo`.
///
/// This crate cannot name the C++ types, because their crates depend on this
/// one. The sender stores the value with [`NativeValue::new`], and the receiver
/// reads it with [`NativeValue::get`]. Copies share the value, and two are equal
/// if they share it. A default one is empty.
#[derive(Clone, Default)]
pub struct NativeValue(Option<Rc<dyn Any>>);

impl NativeValue {
    /// Stores `value`.
    pub fn new<T: 'static>(value: T) -> Self {
        Self(Some(Rc::new(value)))
    }

    /// The value, or `None` if it is empty or has another type.
    pub fn get<T: 'static>(&self) -> Option<&T> {
        self.0.as_deref()?.downcast_ref()
    }

    fn address(&self) -> usize {
        self.0
            .as_ref()
            .map_or(0, |value| Rc::as_ptr(value).cast::<()>().addr())
    }
}

impl fmt::Debug for NativeValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.0.is_some() {
            "NativeValue(..)"
        } else {
            "NativeValue(None)"
        })
    }
}

impl PartialEq for NativeValue {
    fn eq(&self, other: &Self) -> bool {
        self.address() == other.address()
    }
}

impl Eq for NativeValue {}

impl PartialOrd for NativeValue {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for NativeValue {
    fn cmp(&self, other: &Self) -> Ordering {
        self.address().cmp(&other.address())
    }
}

/// `mojo::ScopedDataPipeProducerHandle`.
pub struct DataPipeProducer(Rc<DataPipe>);
/// `mojo::ScopedDataPipeConsumerHandle`.
pub struct DataPipeConsumer(Rc<DataPipe>);

/// `mojo::CreateDataPipe()`.
pub fn data_pipe(capacity: usize) -> (DataPipeProducer, DataPipeConsumer) {
    let pipe = Rc::new(DataPipe {
        capacity,
        producer_open: Cell::new(true),
        consumer_open: Cell::new(true),
        ..DataPipe::default()
    });
    (DataPipeProducer(pipe.clone()), DataPipeConsumer(pipe))
}

impl DataPipeProducer {
    /// `HandleSignalsState::peer_closed()`: whether the consumer is gone.
    pub fn peer_closed(&self) -> bool {
        !self.0.consumer_open.get()
    }
    /// Writes as much as fits, and returns how much that is.
    pub fn write(&self, data: &[u8]) -> Result<usize, DataPipeError> {
        if !self.0.consumer_open.get() {
            return Err(DataPipeError::Closed);
        }
        let mut queue = self.0.data.borrow_mut();
        let len = data.len().min(self.0.capacity - queue.len());
        if len == 0 && !data.is_empty() {
            return Err(DataPipeError::ShouldWait);
        }
        queue.extend(data.iter().take(len));
        Ok(len)
    }
    /// Writes all of `data` or nothing, as `MOJO_WRITE_DATA_FLAG_ALL_OR_NONE`
    /// does. Returns `false`, for `MOJO_RESULT_OUT_OF_RANGE`, if it does not
    /// fit.
    pub fn write_all_or_none(&self, data: &[u8]) -> Result<bool, DataPipeError> {
        if !self.0.consumer_open.get() {
            return Err(DataPipeError::Closed);
        }
        let mut queue = self.0.data.borrow_mut();
        if data.len() > self.0.capacity - queue.len() {
            return Ok(false);
        }
        queue.extend(data);
        Ok(true)
    }
}

impl DataPipeConsumer {
    /// `HandleSignalsState::peer_closed()`: whether the producer is gone. Data
    /// that it wrote before can still be in the pipe.
    pub fn peer_closed(&self) -> bool {
        !self.0.producer_open.get()
    }
    /// Reads at most `max` bytes.
    pub fn read(&self, max: usize) -> Result<Vec<u8>, DataPipeError> {
        let mut queue = self.0.data.borrow_mut();
        if queue.is_empty() && max > 0 {
            return Err(if self.0.producer_open.get() {
                DataPipeError::ShouldWait
            } else {
                DataPipeError::Closed
            });
        }
        let len = max.min(queue.len());
        Ok(queue.drain(..len).collect())
    }
}

impl Drop for DataPipeProducer {
    fn drop(&mut self) {
        self.0.producer_open.set(false);
    }
}
impl Drop for DataPipeConsumer {
    fn drop(&mut self) {
        self.0.consumer_open.set(false);
    }
}
impl fmt::Debug for DataPipeProducer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DataPipeProducer")
    }
}
impl fmt::Debug for DataPipeConsumer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DataPipeConsumer")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    trait Echo {
        fn echo(&self, text: String, callback: Box<dyn FnOnce(String)>);
    }
    struct Impl;
    impl Echo for Impl {
        fn echo(&self, text: String, callback: Box<dyn FnOnce(String)>) {
            callback(text + "!");
        }
    }
    type Log = Rc<RefCell<Vec<String>>>;

    fn send(remote: &Remote<dyn Echo>, log: &Log, text: &str) {
        let (log, text) = (log.clone(), text.to_owned());
        remote.call(move |e| e.echo(text, Box::new(move |reply| log.borrow_mut().push(reply))));
    }
    fn note(log: &Log, text: &'static str) -> impl FnOnce() + 'static {
        let log = log.clone();
        move || log.borrow_mut().push(text.to_owned())
    }

    #[test]
    fn delivers_in_order_and_later() {
        let (queue, log) = (TaskQueue::default(), Log::default());
        let (remote, receiver) = pipe::<dyn Echo>(&queue);
        let remote = remote.bind();
        send(&remote, &log, "a");
        queue.run_until_idle();
        assert!(log.borrow().is_empty());
        let _receiver = receiver.bind(Rc::new(Impl));
        send(&remote, &log, "b");
        assert!(log.borrow().is_empty());
        queue.run_until_idle();
        assert_eq!(["a!", "b!"], log.borrow().as_slice());
    }

    #[test]
    fn remote_closing_arrives_after_the_calls() {
        let (queue, log) = (TaskQueue::default(), Log::default());
        let (remote, receiver) = pipe::<dyn Echo>(&queue);
        let remote = remote.bind();
        send(&remote, &log, "a");
        drop(remote);
        queue.run_until_idle();
        let receiver = receiver.bind(Rc::new(Impl));
        receiver.set_disconnect_handler(note(&log, "closed"));
        queue.run_until_idle();
        assert_eq!(["a!", "closed"], log.borrow().as_slice());
    }

    #[test]
    fn receiver_closing_drops_calls() {
        let (queue, log) = (TaskQueue::default(), Log::default());
        let (remote, receiver) = pipe::<dyn Echo>(&queue);
        let remote = remote.bind();
        remote.set_disconnect_handler(note(&log, "closed"));
        send(&remote, &log, "a");
        drop(receiver);
        assert!(!remote.is_connected());
        assert!(log.borrow().is_empty());
        send(&remote, &log, "b");
        queue.run_until_idle();
        assert_eq!(["closed"], log.borrow().as_slice());
    }

    #[test]
    fn sets_forget_closed_ends() {
        let (queue, log) = (TaskQueue::default(), Log::default());
        let set = ReceiverSet::<dyn Echo>::default();
        let (first, receiver) = pipe::<dyn Echo>(&queue);
        let id = set.add(Rc::new(Impl), receiver);
        let (second, receiver) = pipe::<dyn Echo>(&queue);
        set.add(Rc::new(Impl), receiver);
        let remotes = RemoteSet::<dyn Echo>::default();
        remotes.add(second);
        let first = first.bind();
        send(&first, &log, "a");
        let seen = log.clone();
        set.set_disconnect_handler(move |id| seen.borrow_mut().push(id.to_string()));
        drop(first);
        queue.run_until_idle();
        assert_eq!(["a!".to_owned(), id.to_string()], log.borrow().as_slice());
        assert_eq!(1, set.len());
        set.clear();
        queue.run_until_idle();
        assert!(set.is_empty() && remotes.is_empty());
    }

    #[test]
    fn data_pipe_limits_and_closing() {
        let (producer, consumer) = data_pipe(4);
        assert_eq!(Err(DataPipeError::ShouldWait), consumer.read(1));
        assert_eq!(Ok(4), producer.write(b"abcdef"));
        assert_eq!(Err(DataPipeError::ShouldWait), producer.write(b"g"));
        assert_eq!(Ok(b"abc".to_vec()), consumer.read(3));
        drop(producer);
        assert_eq!(Ok(b"d".to_vec()), consumer.read(3));
        assert_eq!(Err(DataPipeError::Closed), consumer.read(3));
        let (producer, consumer) = data_pipe(4);
        drop(consumer);
        assert_eq!(Err(DataPipeError::Closed), producer.write(b"a"));
    }

    #[test]
    fn native_value_keeps_its_type() {
        let value = NativeValue::new("a".to_owned());
        assert_eq!(Some("a"), value.get::<String>().map(String::as_str));
        assert_eq!(None, value.get::<u8>());
        assert_eq!(value, value.clone());
        assert_ne!(value, NativeValue::new("a".to_owned()));
        assert_eq!(NativeValue::default(), NativeValue::default());
        assert_eq!(None, NativeValue::default().get::<String>());
        // Empty values have no address of their own, and are still different.
        assert_ne!(NativeValue::new(()), NativeValue::default());
    }
}
