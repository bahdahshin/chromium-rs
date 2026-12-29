// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/floss/exported_callback_manager.h`.
//!
//! The manager exports callback objects to D-Bus. It parses the arguments of
//! each received method call with the readers of [`crate::floss_dbus_client`],
//! and forwards them to a method of the callback object.
//!
//! C++ uses a variadic template for the method arguments. Here the arguments of
//! a method are a tuple, read by [`ForwardArgs`], and the method is a closure
//! of `(&T, Args)`.
//!
//! The bus is [`ExportCallbackBus`]. The `dbus_s2` bus does not export methods
//! (its exported object has only `unregister`), so the caller implements the
//! trait over the `dbus_s1` [`ExportedObject`], which has `export_method`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use dbus_s1::exported_object::{MethodCallCallback, OnExportedCallback, ResponseSender};
use dbus_s1::libdbus::LibDbus;
use dbus_s1::message::{ErrorResponse, MessageReader, MethodCall, Response};
use dbus_s1::object_path::ObjectPath;

use crate::floss_dbus_client::{DBusRead, DBusType, FlossDBusClient};

/// `dbus::ExportedObject::ExportMethod`: the object that exports the methods of
/// a callback. The implementation is the `dbus_s1` exported object.
pub trait ExportMethodTarget<L: LibDbus + 'static> {
    /// Exports `method_name` on `interface_name`. `on_exported_callback` runs
    /// with the names and whether the export worked.
    fn export_method(
        self: Rc<Self>,
        interface_name: &str,
        method_name: &str,
        method_call_callback: MethodCallCallback<L>,
        on_exported_callback: OnExportedCallback,
    );
}

impl<L: LibDbus + 'static, B: dbus_s1::exported_object::ExportBus<L> + 'static>
    ExportMethodTarget<L> for dbus_s1::exported_object::ExportedObject<L, B>
{
    fn export_method(
        self: Rc<Self>,
        interface_name: &str,
        method_name: &str,
        method_call_callback: MethodCallCallback<L>,
        on_exported_callback: OnExportedCallback,
    ) {
        // The inherent method, not this trait method, which takes `Rc<Self>`.
        dbus_s1::exported_object::ExportedObject::<L, B>::export_method(
            &self,
            interface_name,
            method_name,
            method_call_callback,
            on_exported_callback,
        );
    }
}

/// The bus calls that the manager makes: `GetExportedObject` and
/// `UnregisterExportedObject`.
pub trait ExportCallbackBus<L: LibDbus + 'static> {
    /// `GetExportedObject`: the exported object for `object_path`, or None if
    /// there is none.
    fn get_exported_object(
        &self,
        object_path: &ObjectPath,
    ) -> Option<Rc<dyn ExportMethodTarget<L>>>;

    /// `UnregisterExportedObject`.
    fn unregister_exported_object(&self, object_path: &ObjectPath);
}

/// `MethodDelegate<T>`: parses the arguments of a call and forwards them to
/// the callback object. It is a repeating callback in C++, so it is an `Rc`.
pub type MethodDelegate<L, T> = Rc<dyn Fn(&MethodCall<L>, Weak<T>, ResponseSender<L>)>;

/// The arguments of a forwarded method, as a tuple. Each element is read in
/// order, as `ParseParamsAndForward` does.
pub trait ForwardArgs: Sized {
    /// Reads all arguments. On failure, returns the error message that the
    /// reply carries.
    fn parse<L: LibDbus + 'static>(reader: &mut MessageReader<L>) -> Result<Self, String>;
}

impl ForwardArgs for () {
    fn parse<L: LibDbus + 'static>(_reader: &mut MessageReader<L>) -> Result<Self, String> {
        Ok(())
    }
}

/// Reads parameter `index` (1-based), or returns the message that C++ builds
/// for a parameter that cannot be read.
fn parse_param<L: LibDbus + 'static, A: DBusRead + DBusType + Default>(
    reader: &mut MessageReader<L>,
    index: usize,
) -> Result<A, String> {
    let mut data = A::default();
    if A::read(reader, &mut data) {
        return Ok(data);
    }
    let type_info = A::dbus_type_info();
    let next_data_type = if reader.has_more_data() {
        format!("'{}'", reader.get_data_signature())
    } else {
        "none".to_string()
    };
    Err(format!(
        "Cannot parse the {index}th parameter, expected type signature '{}' ({}), got {next_data_type}",
        type_info.dbus_signature, type_info.type_name
    ))
}

macro_rules! impl_forward_args {
    ($($idx:literal $name:ident),+) => {
        impl<$($name: DBusRead + DBusType + Default),+> ForwardArgs for ($($name,)+) {
            fn parse<L: LibDbus + 'static>(reader: &mut MessageReader<L>) -> Result<Self, String> {
                Ok(( $( parse_param::<L, $name>(reader, $idx)?, )+ ))
            }
        }
    };
}

impl_forward_args!(1 A);
impl_forward_args!(1 A, 2 B);
impl_forward_args!(1 A, 2 B, 3 C);
impl_forward_args!(1 A, 2 B, 3 C, 4 D);
impl_forward_args!(1 A, 2 B, 3 C, 4 D, 5 E);
impl_forward_args!(1 A, 2 B, 3 C, 4 D, 5 E, 6 F);

/// `CallbackForwarder<T, Args...>`: a private helper that forwards a method
/// call to the callback object.
pub struct CallbackForwarder;

impl CallbackForwarder {
    /// `CallbackForwarder::Forward`: parses the call and runs `func` on the
    /// target, then replies. A call whose arguments do not parse gets an
    /// `InvalidParameters` error, and `func` does not run.
    ///
    /// The target is a weak pointer, so `func` is skipped when the object is
    /// gone. The reply is sent anyway, as in C++.
    pub fn forward<L, T, Args, F>(
        func: &F,
        method_call: &MethodCall<L>,
        target: Weak<T>,
        response_sender: ResponseSender<L>,
    ) where
        L: LibDbus + 'static,
        T: ?Sized,
        Args: ForwardArgs,
        F: Fn(&T, Args) + ?Sized,
    {
        let mut reader = MessageReader::new(Some(&**method_call));
        match Args::parse(&mut reader) {
            Ok(args) => {
                if let Some(target) = target.upgrade() {
                    func(&*target, args);
                }
                response_sender(Some(Response::from_method_call(method_call)));
            }
            Err(message) => {
                response_sender(Some(
                    ErrorResponse::from_method_call(
                        method_call,
                        FlossDBusClient::ERROR_INVALID_PARAMETERS,
                        &message,
                    )
                    .into_response(),
                ));
            }
        }
    }

    /// `CallbackForwarder::CreateForwarder`: a delegate that parses the
    /// arguments and forwards them to `func`.
    pub fn create_forwarder<L, T, Args, F>(func: F) -> MethodDelegate<L, T>
    where
        L: LibDbus + 'static,
        T: ?Sized + 'static,
        Args: ForwardArgs + 'static,
        F: Fn(&T, Args) + 'static,
    {
        Rc::new(
            move |method_call: &MethodCall<L>,
                  target: Weak<T>,
                  response_sender: ResponseSender<L>| {
                Self::forward::<L, T, Args, F>(&func, method_call, target, response_sender);
            },
        )
    }
}

/// `OnMethodExported`: a wrapper that runs the barrier closure.
pub fn on_method_exported(callback: &dyn Fn(), _interface: &str, _method: &str, _success: bool) {
    callback();
}

/// `base::BarrierClosure`: a closure that runs `done` after it has been called
/// `num_callbacks` times. With zero callbacks, `done` runs at once.
pub fn barrier_closure(num_callbacks: usize, done: Box<dyn FnOnce()>) -> Rc<dyn Fn()> {
    if num_callbacks == 0 {
        done();
        // ShouldNeverRun in C++: NOTREACHED.
        return Rc::new(|| panic!("NOTREACHED: the barrier of no callbacks runs"));
    }
    let left = Cell::new(num_callbacks);
    let done = RefCell::new(Some(done));
    Rc::new(move || {
        let remaining = left.get();
        debug_assert!(remaining > 0);
        left.set(remaining - 1);
        if remaining == 1 {
            let done = done.borrow_mut().take();
            if let Some(done) = done {
                done();
            }
        }
    })
}

/// `floss::ExportedCallbackManager<T>`: exports callback objects of type `T`
/// to D-Bus and forwards their method calls.
///
/// `T` is the trait of the callback, and it is `?Sized`. Callbacks are held
/// through `Weak<T>`, as the C++ code holds `WeakPtr<T>`.
pub struct ExportedCallbackManager<L: LibDbus + 'static, T: ?Sized + 'static> {
    bus: Option<Rc<dyn ExportCallbackBus<L>>>,
    interface_name: String,
    exported_callbacks: HashMap<String, Weak<T>>,
    methods: HashMap<String, MethodDelegate<L, T>>,
    // The C++ method handlers hold a WeakPtr to the manager, so they stop
    // answering when the manager is destroyed. This is that weak pointer.
    alive: Rc<()>,
}

impl<L: LibDbus + 'static, T: ?Sized + 'static> ExportedCallbackManager<L, T> {
    /// `ExportedCallbackManager(std::string interface_name)`: `interface_name`
    /// is the D-Bus interface of the exported callbacks.
    pub fn new(interface_name: impl Into<String>) -> Self {
        Self {
            bus: None,
            interface_name: interface_name.into(),
            exported_callbacks: HashMap::new(),
            methods: HashMap::new(),
            alive: Rc::new(()),
        }
    }

    /// `Init`: sets the bus. It must be called before any export.
    pub fn init(&mut self, bus: Rc<dyn ExportCallbackBus<L>>) {
        self.bus = Some(bus);
    }

    /// `AddMethod`: forwards the method `name` to `func`. A method that is
    /// added again replaces the old one.
    pub fn add_method<Args, F>(&mut self, name: impl Into<String>, func: F)
    where
        Args: ForwardArgs + 'static,
        F: Fn(&T, Args) + 'static,
    {
        let forwarder = CallbackForwarder::create_forwarder::<L, T, Args, F>(func);
        self.methods.insert(name.into(), forwarder);
    }

    /// `ExportCallback`: exports `exported_callback` at `callback_path`, with
    /// every method that was added. `on_exported_callback` runs once all of the
    /// methods are exported. Returns false if the path is already used or the
    /// object cannot be exported.
    ///
    /// # Panics
    ///
    /// Panics if `exported_callback` is already gone (the C++ `CHECK`), or if
    /// [`ExportedCallbackManager::init`] has not been called (the C++ `CHECK`).
    pub fn export_callback(
        &mut self,
        callback_path: &ObjectPath,
        exported_callback: Weak<T>,
        on_exported_callback: Box<dyn FnOnce()>,
    ) -> bool {
        assert!(
            exported_callback.upgrade().is_some(),
            "Callback ptr is not valid"
        );
        let Some(bus) = self.bus.clone() else {
            panic!("Called without Init");
        };

        if self.exported_callbacks.contains_key(callback_path.value()) {
            // LOG(ERROR): cannot export existing object path.
            return false;
        }

        self.exported_callbacks
            .insert(callback_path.value().to_string(), exported_callback.clone());

        let Some(exported_object) = bus.get_exported_object(callback_path) else {
            // LOG(ERROR): could not export the client callback.
            return false;
        };

        let export_complete = barrier_closure(self.methods.len(), on_exported_callback);

        // Catch all registered methods with OnMethodCall, which handles the
        // forwarding to the callback.
        for (name, method) in &self.methods {
            let alive = Rc::downgrade(&self.alive);
            let handler_name = name.clone();
            let handler_method = Rc::clone(method);
            let handler_callback = exported_callback.clone();
            let handler = MethodCallCallback::new(
                move |method_call: &MethodCall<L>, response_sender: ResponseSender<L>| {
                    Self::on_method_call(
                        &alive,
                        &handler_name,
                        &handler_method,
                        &handler_callback,
                        method_call,
                        response_sender,
                    );
                },
            );
            let barrier = Rc::clone(&export_complete);
            let on_exported: OnExportedCallback =
                Box::new(move |interface: &str, method: &str, success: bool| {
                    on_method_exported(&*barrier, interface, method, success);
                });
            Rc::clone(&exported_object).export_method(
                &self.interface_name,
                name,
                handler,
                on_exported,
            );
        }
        true
    }

    /// `UnexportCallback`: removes the object at `callback_path`. A path that is
    /// not exported is only logged.
    pub fn unexport_callback(&mut self, callback_path: &ObjectPath) {
        if !self.exported_callbacks.contains_key(callback_path.value()) {
            // LOG(WARNING): not yet exported.
            return;
        }
        if let Some(bus) = &self.bus {
            bus.unregister_exported_object(callback_path);
        }
        self.exported_callbacks.remove(callback_path.value());
    }

    /// `OnMethodCall`: forwards a call to the delegate, or replies that the
    /// callback does not exist.
    ///
    /// When the manager is gone, nothing is replied, as the C++ WeakPtr to the
    /// manager makes the handler do nothing.
    fn on_method_call(
        alive: &Weak<()>,
        method_name: &str,
        delegate: &MethodDelegate<L, T>,
        exported_callback: &Weak<T>,
        method_call: &MethodCall<L>,
        response_sender: ResponseSender<L>,
    ) {
        if alive.upgrade().is_none() {
            return;
        }

        if exported_callback.upgrade().is_none() {
            // LOG(WARNING): the callback no longer exists for this method.
            response_sender(Some(
                ErrorResponse::from_method_call(
                    method_call,
                    FlossDBusClient::ERROR_DOES_NOT_EXIST,
                    "Callback does not exist",
                )
                .into_response(),
            ));
            return;
        }

        debug_assert!(
            method_name == method_call.get_member(),
            "Method name from D-Bus does not match with the registered name"
        );
        delegate(method_call, exported_callback.clone(), response_sender);
    }
}

#[cfg(test)]
mod tests;
