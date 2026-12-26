// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/gdbus_connection_ref.h` and `.cc`.
//!
//! GDBus itself is GLib, which this port does not link. The libgio calls that
//! the wrapper makes are the traits [`GDBusConnectionBackend`] and
//! [`GBusProvider`]. The logic around them (argument and result conversion,
//! error context, property and signal wrappers, and the lifetime of signal
//! subscriptions) is ported here.

use std::os::fd::OwnedFd;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use remoting_base_s1::from_here;
use remoting_base_s1::loggable::Loggable;
use remoting_host_s2::linux::dbus_interfaces::org_freedesktop_dbus_properties as dbus_properties;
use remoting_host_s3::linux::gvariant_type::Type;
use remoting_host_s4::linux::gvariant_ref::{
    Boxed, FromGVariant, GVariantRef, ObjectPath, ObjectPathCStr, ToGVariant,
};

/// Callback to receive the connection created by one of the `create_for_*`
/// functions. `CreateCallback` in C++.
pub type CreateCallback = Box<dyn FnOnce(Result<GDBusConnectionRef, Loggable>)>;

/// Callback to receive the result of a method call. `CallCallback` in C++.
pub type CallCallback<R> = Box<dyn FnOnce(Result<R, Loggable>)>;

/// Callback to receive the result of a method call that returns one or more
/// file descriptors. `CallFdCallback` in C++.
pub type CallFdCallback<R> = Box<dyn FnOnce(Result<(R, GDBusFdList), Loggable>)>;

/// Callback to receive subscribed signal messages. `SignalCallback` in C++, a
/// repeating callback.
pub type SignalCallback<A> = Rc<dyn Fn(A)>;

/// Callback that also receives the source of the signal. `DetailedSignalCallback`
/// in C++.
pub type DetailedSignalCallback<A> = Rc<dyn Fn(String, ObjectPath, String, String, A)>;

/// The completion of a call, with the reply and its descriptors, as the backend
/// delivers it. The wrapper posts it to the task queue.
pub type RawReplyCallback = Box<dyn FnOnce(Result<(GVariantRef, GDBusFdList), String>)>;

/// The reply of a call, after the wrapper has checked it.
pub type ReplyCallback = Box<dyn FnOnce(Result<(GVariantRef, GDBusFdList), Loggable>)>;

/// The result of `g_bus_get()`.
pub type BusGetCallback = Box<dyn FnOnce(Result<Rc<dyn GDBusConnectionBackend>, String>)>;

/// `GBusType`: the bus that `g_bus_get()` connects to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GBusType {
    Session,
    System,
}

/// `GDBusCallFlags`. Only `G_DBUS_CALL_FLAGS_NONE` is used by the port's
/// callers, and the value is passed to the backend unchanged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GDBusCallFlags(pub u32);

impl GDBusCallFlags {
    /// `G_DBUS_CALL_FLAGS_NONE`.
    pub const NONE: Self = Self(0);
}

/// The file descriptors that a call sends or receives. `GDBusFdList` in C++,
/// as a list of owned descriptors. The conversion to and from a `GUnixFDList`
/// is done by the backend.
#[derive(Debug, Default)]
pub struct GDBusFdList {
    fds: Vec<OwnedFd>,
}

impl GDBusFdList {
    /// Creates a list of descriptors.
    pub fn new(fds: Vec<OwnedFd>) -> Self {
        Self { fds }
    }

    /// Returns the descriptors. The caller owns them.
    pub fn into_fds(self) -> Vec<OwnedFd> {
        self.fds
    }

    /// Returns true if the list has no descriptors.
    pub fn is_empty(&self) -> bool {
        self.fds.is_empty()
    }
}

/// Options of a method call. In C++ these are the `flags` and `timeout_msec`
/// parameters, which have default values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallOptions {
    /// See <https://docs.gtk.org/gio/flags.DBusCallFlags.html>.
    pub flags: GDBusCallFlags,
    /// Timeout in milliseconds. -1 uses the default, and `G_MAXINT` means no
    /// timeout.
    pub timeout_msec: i32,
}

impl Default for CallOptions {
    fn default() -> Self {
        Self {
            flags: GDBusCallFlags::NONE,
            timeout_msec: -1,
        }
    }
}

/// The method that a call invokes. The C++ overloads take these as separate
/// parameters.
#[derive(Clone, Copy, Debug)]
pub struct CallTarget<'a> {
    /// The owner of the object. `None` for a direct peer connection.
    pub bus_name: Option<&'a str>,
    /// The remote object.
    pub object_path: ObjectPathCStr<'a>,
    /// The interface of the method.
    pub interface_name: &'a str,
    /// The name of the method.
    pub method_name: &'a str,
}

/// The property that a `Get` or `Set` call reads or writes.
#[derive(Clone, Copy, Debug)]
pub struct PropertyTarget<'a> {
    /// The owner of the object. `None` for a direct peer connection.
    pub bus_name: Option<&'a str>,
    /// The remote object.
    pub object_path: ObjectPathCStr<'a>,
    /// The interface of the property.
    pub interface_name: &'a str,
    /// The name of the property.
    pub property_name: &'a str,
}

/// `GDBusConnectionRef::MethodSpec`: the static description of a method, as
/// the C++ generated headers declare it. The C++ checks the types at compile
/// time. Here the in and out types are checked at run time against the
/// arguments and the reply.
pub trait MethodSpec {
    /// `kInterfaceName`.
    const INTERFACE_NAME: &'static str;
    /// `kMethodName`.
    const METHOD_NAME: &'static str;
    /// `kInType`, a GVariant type string.
    const IN_TYPE: &'static str;
    /// `kOutType`, a GVariant type string.
    const OUT_TYPE: &'static str;
}

/// `GDBusConnectionRef::PropertySpec`: the static description of a property.
pub trait PropertySpec {
    /// `kInterfaceName`.
    const INTERFACE_NAME: &'static str;
    /// `kPropertyName`.
    const PROPERTY_NAME: &'static str;
    /// `kType`, a GVariant type string.
    const TYPE: &'static str;
    /// `kReadable`.
    const READABLE: bool;
    /// `kWritable`.
    const WRITABLE: bool;
}

/// `GDBusConnectionRef::SignalSpec`: the static description of a signal.
pub trait SignalSpec {
    /// `kInterfaceName`.
    const INTERFACE_NAME: &'static str;
    /// `kSignalName`.
    const SIGNAL_NAME: &'static str;
    /// `kType`, a GVariant type string.
    const TYPE: &'static str;
}

/// The method call that the backend receives.
pub struct RawCall {
    /// The owner of the object, or `None` for a direct peer connection.
    pub bus_name: Option<String>,
    /// The remote object.
    pub object_path: String,
    /// The interface of the method.
    pub interface_name: String,
    /// The name of the method.
    pub method_name: String,
    /// The arguments, a tuple.
    pub arguments: GVariantRef,
    /// The descriptors to send.
    pub fds: GDBusFdList,
    /// The call flags.
    pub flags: GDBusCallFlags,
    /// The timeout in milliseconds.
    pub timeout_msec: i32,
}

/// A signal that the backend delivers.
pub struct RawSignal {
    /// The unique bus name of the sender. Empty for a direct peer connection.
    pub sender: String,
    /// The object that was the source of the signal.
    pub object_path: String,
    /// The interface that was the source of the signal.
    pub interface_name: String,
    /// The name of the signal.
    pub signal_name: String,
    /// The arguments, a tuple.
    pub arguments: GVariantRef,
}

/// The calls of `GDBusConnection` that the wrapper makes.
///
/// The backend calls the completion closures on the thread that owns the
/// [`TaskQueue`] of the caller. The wrapper posts the user callbacks to that
/// queue.
pub trait GDBusConnectionBackend {
    /// `g_dbus_connection_get_unique_name()`.
    fn unique_name(&self) -> Option<String>;

    /// `g_dbus_connection_call_with_unix_fd_list()`. `on_complete` gets the
    /// reply and its descriptors, or the error message of the call.
    fn call(&self, request: RawCall, on_complete: RawReplyCallback);

    /// `g_dbus_connection_signal_subscribe()`. Returns the subscription id.
    /// `on_signal` is called for each matching signal, until the subscription
    /// is removed with [`Self::signal_unsubscribe`].
    fn signal_subscribe(
        &self,
        sender: Option<&str>,
        object_path: Option<&str>,
        interface_name: Option<&str>,
        signal_name: Option<&str>,
        on_signal: Rc<dyn Fn(RawSignal)>,
    ) -> u32;

    /// `g_dbus_connection_signal_unsubscribe()`. Drops the `on_signal` closure
    /// of the subscription.
    fn signal_unsubscribe(&self, subscription_id: u32);
}

/// `g_bus_get()`: connects to a bus.
pub trait GBusProvider {
    /// Calls `on_complete` with the connection, or with the error message.
    fn bus_get(&self, bus: GBusType, on_complete: BusGetCallback);
}

/// A wrapper around a GDBusConnection that provides Chromium-style async
/// callbacks, with GVariant values that are checked at run time.
///
/// Reply callbacks run as tasks on the [`TaskQueue`] that the connection was
/// created with. That queue is the port's default task runner of the caller.
#[derive(Clone)]
pub struct GDBusConnectionRef {
    connection: Option<Rc<dyn GDBusConnectionBackend>>,
    task_queue: TaskQueue,
}

impl Default for GDBusConnectionRef {
    /// A connection that is not initialized. The only valid operation on it is
    /// assigning a connection to it.
    fn default() -> Self {
        Self {
            connection: None,
            task_queue: TaskQueue::default(),
        }
    }
}

/// Represents an active signal subscription. Dropping it unsubscribes, and no
/// more signals are sent to the callback.
///
/// Must be dropped on the thread where it was created.
pub struct SignalSubscription {
    connection: GDBusConnectionRef,
    // Keeps the state alive. Posted signal tasks hold a `Weak` to it.
    _state: Rc<SignalSubscriptionState>,
    subscription_id: u32,
}

/// The state that the posted signal tasks reach through a `Weak`.
struct SignalSubscriptionState {
    callback: Rc<dyn Fn(String, ObjectPath, String, String, GVariantRef)>,
}

impl GDBusConnectionRef {
    /// Creates an instance from an existing connection. `explicit` in C++.
    pub fn from_backend(connection: Rc<dyn GDBusConnectionBackend>, task_queue: TaskQueue) -> Self {
        Self {
            connection: Some(connection),
            task_queue,
        }
    }

    /// Asynchronously tries to create an instance for the session bus and
    /// invokes `callback` with the result.
    pub fn create_for_session_bus(
        provider: &dyn GBusProvider,
        task_queue: TaskQueue,
        callback: CreateCallback,
    ) {
        Self::create_for_bus(provider, GBusType::Session, task_queue, callback);
    }

    /// Asynchronously tries to create an instance for the system bus and
    /// invokes `callback` with the result.
    pub fn create_for_system_bus(
        provider: &dyn GBusProvider,
        task_queue: TaskQueue,
        callback: CreateCallback,
    ) {
        Self::create_for_bus(provider, GBusType::System, task_queue, callback);
    }

    /// Returns whether this instance is initialized for use (not default
    /// constructed).
    pub fn is_initialized(&self) -> bool {
        self.connection.is_some()
    }

    /// Returns the underlying connection. `raw()` in C++, which returns the
    /// `GDBusConnection` pointer. `None` if the instance is not initialized.
    pub fn raw(&self) -> Option<&dyn GDBusConnectionBackend> {
        self.connection.as_deref()
    }

    /// Asynchronously invokes a method, checking the types at run time.
    ///
    /// The reply callback receives the reply, converted to `R`. A reply that
    /// can't be converted is an error, although the method was executed.
    /// `GVariantRef` as `R` accepts any reply.
    pub fn call<A: ToGVariant, R: FromGVariant + 'static>(
        &self,
        target: CallTarget<'_>,
        arguments: &A,
        callback: CallCallback<R>,
        options: CallOptions,
    ) {
        self.call_typed(
            target,
            None,
            arguments,
            GDBusFdList::default(),
            ignore_fds(callback),
            options,
        );
    }

    /// Variant of [`Self::call`] that can return one or more file descriptors
    /// in the reply.
    pub fn call_returning_fds<A: ToGVariant, R: FromGVariant + 'static>(
        &self,
        target: CallTarget<'_>,
        arguments: &A,
        callback: CallFdCallback<R>,
        options: CallOptions,
    ) {
        self.call_typed(
            target,
            None,
            arguments,
            GDBusFdList::default(),
            callback,
            options,
        );
    }

    /// Variant of [`Self::call`] that can send one or more file descriptors
    /// with the call.
    pub fn call_with_fds<A: ToGVariant, R: FromGVariant + 'static>(
        &self,
        target: CallTarget<'_>,
        arguments: &A,
        fds: GDBusFdList,
        callback: CallCallback<R>,
        options: CallOptions,
    ) {
        self.call_typed(target, None, arguments, fds, ignore_fds(callback), options);
    }

    /// Variant of [`Self::call`] that sends and receives file descriptors.
    pub fn call_with_fds_returning_fds<A: ToGVariant, R: FromGVariant + 'static>(
        &self,
        target: CallTarget<'_>,
        arguments: &A,
        fds: GDBusFdList,
        callback: CallFdCallback<R>,
        options: CallOptions,
    ) {
        self.call_typed(target, None, arguments, fds, callback, options);
    }

    /// Asynchronously retrieves a property value. The reply is converted to
    /// `V`.
    pub fn get_property<V: FromGVariant + 'static>(
        &self,
        property: PropertyTarget<'_>,
        callback: CallCallback<V>,
        options: CallOptions,
    ) {
        let arguments =
            match GVariantRef::from_value(&(property.interface_name, property.property_name)) {
                Ok(arguments) => arguments,
                Err(error) => {
                    self.post_error(
                        error.unexpected_with_context(
                            from_here!(),
                            "While checking D-Bus get-property args".to_string(),
                        ),
                        callback,
                    );
                    return;
                }
            };
        let target = CallTarget {
            bus_name: property.bus_name,
            object_path: property.object_path,
            interface_name: dbus_properties::INTERFACE_NAME,
            method_name: dbus_properties::get::METHOD_NAME,
        };
        let on_reply: CallCallback<GVariantRef> =
            Box::new(move |result: Result<GVariantRef, Loggable>| {
                let value = result
                    .map_err(|error| {
                        error.unexpected_with_context(
                            from_here!(),
                            "While getting D-Bus property value".to_string(),
                        )
                    })
                    .and_then(|reply| unbox_property_reply(&reply))
                    .and_then(|inner| {
                        inner.into_value::<V>().map_err(|error| {
                            error.unexpected_with_context(
                                from_here!(),
                                "While converting D-Bus property value".to_string(),
                            )
                        })
                    });
                callback(value);
            });
        self.call_typed(
            target,
            Some((
                dbus_properties::get::IN_TYPE,
                dbus_properties::get::OUT_TYPE,
            )),
            &arguments,
            GDBusFdList::default(),
            ignore_fds(on_reply),
            options,
        );
    }

    /// Asynchronously sets a property value. The value must be convertible to
    /// a GVariant. The reply callback runs once the property is set, or on an
    /// error.
    pub fn set_property<V: ToGVariant>(
        &self,
        property: PropertyTarget<'_>,
        value: &V,
        callback: CallCallback<()>,
        options: CallOptions,
    ) {
        let arguments = match GVariantRef::from_value(&(
            property.interface_name,
            property.property_name,
            Boxed { value },
        )) {
            Ok(arguments) => arguments,
            Err(error) => {
                self.post_error(
                    error.unexpected_with_context(
                        from_here!(),
                        "While checking D-Bus set-property args".to_string(),
                    ),
                    callback,
                );
                return;
            }
        };
        let target = CallTarget {
            bus_name: property.bus_name,
            object_path: property.object_path,
            interface_name: dbus_properties::INTERFACE_NAME,
            method_name: dbus_properties::set::METHOD_NAME,
        };
        let on_reply: CallCallback<()> = Box::new(move |result: Result<(), Loggable>| {
            callback(result.map_err(|error| {
                error.unexpected_with_context(
                    from_here!(),
                    "While setting D-Bus property value".to_string(),
                )
            }));
        });
        self.call_typed(
            target,
            Some((
                dbus_properties::set::IN_TYPE,
                dbus_properties::set::OUT_TYPE,
            )),
            &arguments,
            GDBusFdList::default(),
            ignore_fds(on_reply),
            options,
        );
    }

    /// Subscribes to matching signals from the sender. Only signals that are
    /// convertible to `A` are delivered.
    ///
    /// Returns a subscription. Dropping it cancels the subscription.
    pub fn signal_subscribe<A: FromGVariant + 'static>(
        &self,
        bus_name: Option<&str>,
        object_path: Option<ObjectPathCStr<'_>>,
        interface_name: Option<&str>,
        signal_name: Option<&str>,
        callback: SignalCallback<A>,
    ) -> Box<SignalSubscription> {
        self.signal_subscribe_detailed(
            bus_name,
            object_path,
            interface_name,
            signal_name,
            Rc::new(
                move |_sender: String,
                      _object_path: ObjectPath,
                      _interface_name: String,
                      _signal_name: String,
                      value: A| { callback(value) },
            ),
        )
    }

    /// Variant of [`Self::signal_subscribe`] that also gives the sender, the
    /// object and the interface of the signal to the callback.
    pub fn signal_subscribe_detailed<A: FromGVariant + 'static>(
        &self,
        bus_name: Option<&str>,
        object_path: Option<ObjectPathCStr<'_>>,
        interface_name: Option<&str>,
        signal_name: Option<&str>,
        callback: DetailedSignalCallback<A>,
    ) -> Box<SignalSubscription> {
        // Converts the arguments to `A`, and calls the callback only if they
        // match. A signal of another type is ignored.
        let wrapper: Rc<dyn Fn(String, ObjectPath, String, String, GVariantRef)> = Rc::new(
            move |sender: String,
                  object_path: ObjectPath,
                  interface_name: String,
                  signal_name: String,
                  arguments: GVariantRef| {
                if let Ok(value) = arguments.into_value::<A>() {
                    callback(sender, object_path, interface_name, signal_name, value);
                }
            },
        );
        Box::new(SignalSubscription::new(
            self.clone(),
            bus_name,
            object_path,
            interface_name,
            signal_name,
            wrapper,
        ))
    }

    /// Subscribes to the signals of `S`, as [`Self::signal_subscribe`].
    pub fn signal_subscribe_spec<S: SignalSpec, A: FromGVariant + 'static>(
        &self,
        bus_name: Option<&str>,
        object_path: Option<ObjectPathCStr<'_>>,
        callback: SignalCallback<A>,
    ) -> Box<SignalSubscription> {
        self.signal_subscribe(
            bus_name,
            object_path,
            Some(S::INTERFACE_NAME),
            Some(S::SIGNAL_NAME),
            callback,
        )
    }

    /// Subscribes to the signals of `S`, as [`Self::signal_subscribe_detailed`].
    pub fn signal_subscribe_spec_detailed<S: SignalSpec, A: FromGVariant + 'static>(
        &self,
        bus_name: Option<&str>,
        object_path: Option<ObjectPathCStr<'_>>,
        callback: DetailedSignalCallback<A>,
    ) -> Box<SignalSubscription> {
        self.signal_subscribe_detailed(
            bus_name,
            object_path,
            Some(S::INTERFACE_NAME),
            Some(S::SIGNAL_NAME),
            callback,
        )
    }

    /// Invokes the method `M`, as [`Self::call`]. The arguments must have the
    /// type `M::IN_TYPE` and the reply must have the type `M::OUT_TYPE`.
    pub fn call_method<M: MethodSpec, A: ToGVariant, R: FromGVariant + 'static>(
        &self,
        bus_name: Option<&str>,
        object_path: ObjectPathCStr<'_>,
        arguments: &A,
        callback: CallCallback<R>,
        options: CallOptions,
    ) {
        self.call_method_impl::<M, A, R>(
            bus_name,
            object_path,
            arguments,
            GDBusFdList::default(),
            ignore_fds(callback),
            options,
        );
    }

    /// Variant of [`Self::call_method`] that receives file descriptors.
    pub fn call_method_returning_fds<M: MethodSpec, A: ToGVariant, R: FromGVariant + 'static>(
        &self,
        bus_name: Option<&str>,
        object_path: ObjectPathCStr<'_>,
        arguments: &A,
        callback: CallFdCallback<R>,
        options: CallOptions,
    ) {
        self.call_method_impl::<M, A, R>(
            bus_name,
            object_path,
            arguments,
            GDBusFdList::default(),
            callback,
            options,
        );
    }

    /// Variant of [`Self::call_method`] that sends file descriptors.
    pub fn call_method_with_fds<M: MethodSpec, A: ToGVariant, R: FromGVariant + 'static>(
        &self,
        bus_name: Option<&str>,
        object_path: ObjectPathCStr<'_>,
        arguments: &A,
        fds: GDBusFdList,
        callback: CallCallback<R>,
        options: CallOptions,
    ) {
        self.call_method_impl::<M, A, R>(
            bus_name,
            object_path,
            arguments,
            fds,
            ignore_fds(callback),
            options,
        );
    }

    /// Variant of [`Self::call_method`] that sends and receives file
    /// descriptors.
    pub fn call_method_with_fds_returning_fds<
        M: MethodSpec,
        A: ToGVariant,
        R: FromGVariant + 'static,
    >(
        &self,
        bus_name: Option<&str>,
        object_path: ObjectPathCStr<'_>,
        arguments: &A,
        fds: GDBusFdList,
        callback: CallFdCallback<R>,
        options: CallOptions,
    ) {
        self.call_method_impl::<M, A, R>(bus_name, object_path, arguments, fds, callback, options);
    }

    /// Shared body of the `call_method` family.
    fn call_method_impl<M: MethodSpec, A: ToGVariant, R: FromGVariant + 'static>(
        &self,
        bus_name: Option<&str>,
        object_path: ObjectPathCStr<'_>,
        arguments: &A,
        fds: GDBusFdList,
        callback: CallFdCallback<R>,
        options: CallOptions,
    ) {
        let target = CallTarget {
            bus_name,
            object_path,
            interface_name: M::INTERFACE_NAME,
            method_name: M::METHOD_NAME,
        };
        self.call_typed(
            target,
            Some((M::IN_TYPE, M::OUT_TYPE)),
            arguments,
            fds,
            callback,
            options,
        );
    }

    /// Retrieves the property `P`, as [`Self::get_property`].
    pub fn get_property_spec<P: PropertySpec, V: FromGVariant + 'static>(
        &self,
        bus_name: Option<&str>,
        object_path: ObjectPathCStr<'_>,
        callback: CallCallback<V>,
        options: CallOptions,
    ) {
        if !P::READABLE {
            self.post_error(
                Loggable::new(
                    from_here!(),
                    "The D-Bus property is not readable.".to_string(),
                ),
                callback,
            );
            return;
        }
        self.get_property(
            PropertyTarget {
                bus_name,
                object_path,
                interface_name: P::INTERFACE_NAME,
                property_name: P::PROPERTY_NAME,
            },
            callback,
            options,
        );
    }

    /// Sets the property `P`, as [`Self::set_property`].
    pub fn set_property_spec<P: PropertySpec, V: ToGVariant>(
        &self,
        bus_name: Option<&str>,
        object_path: ObjectPathCStr<'_>,
        value: &V,
        callback: CallCallback<()>,
        options: CallOptions,
    ) {
        if !P::WRITABLE {
            self.post_error(
                Loggable::new(
                    from_here!(),
                    "The D-Bus property is not writable.".to_string(),
                ),
                callback,
            );
            return;
        }
        self.set_property(
            PropertyTarget {
                bus_name,
                object_path,
                interface_name: P::INTERFACE_NAME,
                property_name: P::PROPERTY_NAME,
            },
            value,
            callback,
            options,
        );
    }

    /// Creates the connection for `bus` and invokes `callback` with the result.
    fn create_for_bus(
        provider: &dyn GBusProvider,
        bus: GBusType,
        task_queue: TaskQueue,
        callback: CreateCallback,
    ) {
        let queue = task_queue.clone();
        provider.bus_get(
            bus,
            Box::new(
                move |result: Result<Rc<dyn GDBusConnectionBackend>, String>| {
                    let converted = match result {
                        Ok(connection) => Ok(GDBusConnectionRef::from_backend(connection, queue)),
                        Err(message) => Err(Loggable::new(
                            from_here!(),
                            format!("Failed to connect to bus: {message}"),
                        )),
                    };
                    task_queue.post(move || callback(converted));
                },
            ),
        );
    }

    /// Posts `callback` with `error` to the task queue, so that it runs
    /// asynchronously as it does for a reply.
    fn post_error<R: 'static>(&self, error: Loggable, callback: CallCallback<R>) {
        self.task_queue.post(move || callback(Err(error)));
    }

    /// The core of every call. Converts the arguments and the reply, and
    /// posts the reply callback to the task queue.
    fn call_typed<A: ToGVariant, R: FromGVariant + 'static>(
        &self,
        target: CallTarget<'_>,
        types: Option<(&'static str, &'static str)>,
        arguments: &A,
        fds: GDBusFdList,
        callback: CallFdCallback<R>,
        options: CallOptions,
    ) {
        // First check that the provided arguments can be converted to a GVariant
        // tuple.
        let arguments = match GVariantRef::from_value(arguments) {
            Ok(arguments) => arguments,
            Err(error) => {
                let error = error.unexpected_with_context(
                    from_here!(),
                    "While converting D-Bus call arguments".to_string(),
                );
                self.task_queue.post(move || callback(Err(error)));
                return;
            }
        };
        if let Some((expected, _)) = types {
            // A type that is a supertype of the arguments, such as "r", accepts them.
            if !arguments.get_type().is_subtype_of(&Type::new(expected)) {
                let error = Loggable::new(
                    from_here!(),
                    format!("The D-Bus call arguments are not of type {expected}."),
                );
                let error = error.unexpected_with_context(
                    from_here!(),
                    "While converting D-Bus call arguments".to_string(),
                );
                self.task_queue.post(move || callback(Err(error)));
                return;
            }
        }

        // Converts the reply to `R` when it arrives. This runs on the task
        // queue, as in C++.
        let on_reply: ReplyCallback = Box::new(
            move |result: Result<(GVariantRef, GDBusFdList), Loggable>| {
                let converted = result.and_then(|(reply, fds)| {
                    if let Some((_, expected)) = types {
                        if !reply.get_type().is_subtype_of(&Type::new(expected)) {
                            return Err(Loggable::new(
                                from_here!(),
                                format!("The D-Bus reply is not of type {expected}."),
                            )
                            .unexpected_with_context(
                                from_here!(),
                                "While converting D-Bus call return value".to_string(),
                            ));
                        }
                    }
                    match reply.into_value::<R>() {
                        Ok(value) => Ok((value, fds)),
                        Err(mut error) => {
                            error.add_context(
                                from_here!(),
                                "While converting D-Bus call return value".to_string(),
                            );
                            Err(error)
                        }
                    }
                });
                callback(converted);
            },
        );
        self.call_internal(target, arguments, fds, on_reply, options);
    }

    /// Invokes the method on the connection. The reply, or the error of the call,
    /// is posted to the task queue.
    fn call_internal(
        &self,
        target: CallTarget<'_>,
        arguments: GVariantRef,
        fds: GDBusFdList,
        callback: ReplyCallback,
        options: CallOptions,
    ) {
        let queue = self.task_queue.clone();
        let Some(connection) = self.connection.clone() else {
            queue.post(move || {
                callback(Err(Loggable::new(
                    from_here!(),
                    "The D-Bus connection is not initialized.".to_string(),
                )))
            });
            return;
        };
        let request = RawCall {
            bus_name: target.bus_name.map(str::to_string),
            object_path: target.object_path.as_str().to_string(),
            interface_name: target.interface_name.to_string(),
            method_name: target.method_name.to_string(),
            arguments,
            fds,
            flags: options.flags,
            timeout_msec: options.timeout_msec,
        };
        connection.call(
            request,
            Box::new(move |result: Result<(GVariantRef, GDBusFdList), String>| {
                let result = result.map_err(|message| {
                    Loggable::new(from_here!(), format!("Error invoking method: {message}"))
                });
                queue.post(move || callback(result));
            }),
        );
    }
}

/// Converts a callback without descriptors to one with them, which drops the
/// descriptors. `IgnoreFds` in C++.
fn ignore_fds<R: 'static>(callback: CallCallback<R>) -> CallFdCallback<R> {
    Box::new(move |result| callback(result.map(|(value, _fds)| value)))
}

/// Extracts the value of a `Get` reply of type `(v)`.
fn unbox_property_reply(reply: &GVariantRef) -> Result<GVariantRef, Loggable> {
    if reply.get_type() != Type::new("(v)") {
        return Err(Loggable::new(
            from_here!(),
            "The D-Bus reply is not of type (v).".to_string(),
        )
        .unexpected_with_context(
            from_here!(),
            "While converting D-Bus call return value".to_string(),
        ));
    }
    reply
        .get(0)
        .and_then(|variant| variant.get(0))
        .ok_or_else(|| {
            Loggable::new(
                from_here!(),
                "The D-Bus property reply is empty.".to_string(),
            )
        })
}

impl SignalSubscription {
    /// Subscribes to the signal with the given callback. The callback receives
    /// the arguments as a GVariant. The signals are posted to the task queue of
    /// the connection.
    fn new(
        connection: GDBusConnectionRef,
        sender: Option<&str>,
        object_path: Option<ObjectPathCStr<'_>>,
        interface_name: Option<&str>,
        signal_name: Option<&str>,
        callback: Rc<dyn Fn(String, ObjectPath, String, String, GVariantRef)>,
    ) -> Self {
        let state = Rc::new(SignalSubscriptionState { callback });
        let weak = Rc::downgrade(&state);
        let queue = connection.task_queue.clone();
        let on_signal: Rc<dyn Fn(RawSignal)> = Rc::new(move |signal: RawSignal| {
            // A path that is not valid is dropped here.
            let Ok(object_path) = ObjectPath::try_from_string(signal.object_path) else {
                return;
            };
            let weak = weak.clone();
            queue.post(move || {
                if let Some(state) = weak.upgrade() {
                    state.on_signal(
                        signal.sender,
                        object_path,
                        signal.interface_name,
                        signal.signal_name,
                        signal.arguments,
                    );
                }
            });
        });
        let subscription_id = match connection.raw() {
            Some(backend) => backend.signal_subscribe(
                sender,
                object_path.map(|path| path.as_str()),
                interface_name,
                signal_name,
                on_signal,
            ),
            None => 0,
        };
        Self {
            connection,
            _state: state,
            subscription_id,
        }
    }
}

impl SignalSubscriptionState {
    /// Called when a signal arrives. Invokes the provided callback.
    fn on_signal(
        &self,
        sender: String,
        object_path: ObjectPath,
        interface_name: String,
        signal_name: String,
        arguments: GVariantRef,
    ) {
        (self.callback)(sender, object_path, interface_name, signal_name, arguments);
    }
}

impl Drop for SignalSubscription {
    /// Unsubscribes from the signal.
    fn drop(&mut self) {
        if let Some(backend) = self.connection.raw() {
            backend.signal_unsubscribe(self.subscription_id);
        }
    }
}

#[cfg(test)]
mod tests;
