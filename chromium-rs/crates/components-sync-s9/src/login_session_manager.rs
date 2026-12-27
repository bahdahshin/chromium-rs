// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `remoting/host/linux/login_session_manager.h` and `.cc`.
//!
//! A wrapper on the `org.freedesktop.login1` interfaces of systemd, through the
//! GDBus connection of `remoting-host-s9`. The D-Bus names and the signatures
//! come from the generated interface modules of `remoting-host-s10` and
//! `remoting-host-s2`.

use std::rc::{Rc, Weak};

use remoting_base_s1::loggable::{Location, Loggable};
use remoting_host_s10::linux::dbus_interfaces::org_freedesktop_login1_manager::{
    GetSession, ListSessions, SessionNew, SessionRemoved,
};
use remoting_host_s10::linux::dbus_interfaces::org_freedesktop_login1_session::{
    Class, Id, Name, Remote, Service, State, Terminate, Type, User,
};
use remoting_host_s2::linux::dbus_interfaces::org_freedesktop_dbus_properties::get_all;
use remoting_host_s4::linux::gvariant_ref::{Boxed, GVariantRef, ObjectPath, ObjectPathCStr};
use remoting_host_s9::linux::gdbus_connection_ref::{
    CallOptions, CallTarget, GDBusConnectionRef, SignalSubscription,
};

/// The location of the call, for the errors that this file makes.
fn here() -> Location {
    Location::new(file!(), line!())
}

/// `kDbusName`.
const DBUS_NAME: &str = "org.freedesktop.login1";

/// `kDbusPath`.
const DBUS_PATH: &str = "/org/freedesktop/login1";

/// `kDbusPath` as an object path. The constant is valid, so it is never
/// `None`.
fn dbus_path() -> Option<ObjectPathCStr<'static>> {
    ObjectPathCStr::try_from(DBUS_PATH).ok()
}

/// A session of the `ListSessions` reply: `(susso)` in D-Bus.
type SessionTuple = (String, u32, String, String, ObjectPath);

/// `LoginSessionManager::SessionInfo`: the information about a session object.
#[derive(Clone, Debug)]
pub struct SessionInfo {
    /// The D-Bus object path of the session.
    pub object_path: ObjectPath,
    /// The session ID.
    pub session_id: String,
    /// The session class. Typical values are "user", "greeter", "lock-screen".
    pub session_class: String,
    /// The session type. Typical values are "x11", "wayland", "tty",
    /// "unspecified".
    pub session_type: String,
    /// The username of the user.
    pub username: String,
    /// The UID of the user. This is `uid_t`, which is `u32` on Linux.
    pub uid: u32,
    /// Whether the session is remote.
    pub is_remote: bool,
    /// The PAM service name of the session (e.g. "chrome-remote-desktop").
    pub service: String,
    /// The session state (e.g. "active", "online", "closing").
    pub state: String,
}

/// `GetSessionInfoCallback`.
pub type GetSessionInfoCallback = Box<dyn FnOnce(Result<SessionInfo, Loggable>)>;

/// `ListSessionsCallback`.
pub type ListSessionsCallback = Box<dyn FnOnce(Result<Vec<SessionInfo>, Loggable>)>;

/// `TerminateSessionCallback`.
pub type TerminateSessionCallback = Box<dyn FnOnce(Result<(), Loggable>)>;

/// `SessionNewCallback` and `SessionRemovedCallback`: called with the session ID
/// and the object path.
pub type SessionSignalCallback = Rc<dyn Fn(String, ObjectPath)>;

/// The state that the callbacks of a manager reach through a `Weak`.
struct Shared {
    connection: GDBusConnectionRef,
}

/// `LoginSessionManager`: manages the systemd login sessions. It requires that
/// the process runs as root.
pub struct LoginSessionManager {
    shared: Rc<Shared>,
}

/// `GetSessionInfoByPath`, on shared state.
fn get_session_info_by_path(
    shared: &Rc<Shared>,
    session_object_path: &ObjectPath,
    callback: GetSessionInfoCallback,
) {
    let path_for_result = session_object_path.clone();
    let weak = Rc::downgrade(shared);
    let target = CallTarget {
        bus_name: Some(DBUS_NAME),
        object_path: ObjectPathCStr::from(session_object_path),
        interface_name: get_all::INTERFACE_NAME,
        method_name: get_all::METHOD_NAME,
    };
    shared.connection.call::<(String,), (GVariantRef,)>(
        target,
        &(Id::INTERFACE_NAME.to_owned(),),
        Box::new(move |result: Result<(GVariantRef,), Loggable>| {
            // The C++ binds a WeakPtr to the manager: when the manager is gone,
            // the callback is dropped without running.
            if weak.upgrade().is_some() {
                on_get_session_properties_result(path_for_result, callback, result);
            }
        }),
        CallOptions::default(),
    );
}

/// `GetProperty<T>`: the value of a property of a `a{sv}` dictionary.
fn get_property<T: remoting_host_s4::linux::gvariant_ref::FromGVariant>(
    properties: &GVariantRef,
    property_name: &str,
) -> Result<T, Loggable> {
    let Some(property_variant) = properties.look_up(&property_name.to_owned()) else {
        return Err(Loggable::new(
            here(),
            format!("Property not found: {property_name}"),
        ));
    };
    let unboxed: Boxed<T> = property_variant.into_value::<Boxed<T>>()?;
    Ok(unboxed.value)
}

/// `OnGetSessionPathResult`.
fn on_get_session_path_result(
    shared: &Weak<Shared>,
    callback: GetSessionInfoCallback,
    result: Result<(ObjectPath,), Loggable>,
) {
    // The C++ binds a WeakPtr to the manager, which is checked before the method
    // runs. When the manager is gone, the callback is dropped without running.
    let Some(shared) = shared.upgrade() else {
        return;
    };
    let (session_path,) = match result {
        Ok(reply) => reply,
        Err(error) => {
            callback(Err(error));
            return;
        }
    };
    get_session_info_by_path(&shared, &session_path, callback);
}

/// `OnGetSessionPropertiesResult`.
fn on_get_session_properties_result(
    session_path: ObjectPath,
    callback: GetSessionInfoCallback,
    result: Result<(GVariantRef,), Loggable>,
) {
    let properties = match result {
        Ok((properties,)) => properties,
        Err(error) => {
            callback(Err(error));
            return;
        }
    };
    // See:
    // https://man7.org/linux/man-pages/man5/org.freedesktop.login1.5.html#SESSION_OBJECTS
    let info = (|| -> Result<SessionInfo, Loggable> {
        Ok(SessionInfo {
            object_path: session_path,
            session_id: get_property::<String>(&properties, Id::PROPERTY_NAME)?,
            session_class: get_property::<String>(&properties, Class::PROPERTY_NAME)?,
            session_type: get_property::<String>(&properties, Type::PROPERTY_NAME)?,
            username: get_property::<String>(&properties, Name::PROPERTY_NAME)?,
            uid: get_property::<(u32, ObjectPath)>(&properties, User::PROPERTY_NAME)?.0,
            is_remote: get_property::<bool>(&properties, Remote::PROPERTY_NAME)?,
            service: get_property::<String>(&properties, Service::PROPERTY_NAME)?,
            state: get_property::<String>(&properties, State::PROPERTY_NAME)?,
        })
    })();
    callback(info);
}

impl LoginSessionManager {
    /// `LoginSessionManager::LoginSessionManager`. `connection` is an initialized
    /// system bus connection.
    pub fn new(connection: GDBusConnectionRef) -> Self {
        debug_assert!(connection.is_initialized());
        Self {
            shared: Rc::new(Shared { connection }),
        }
    }

    /// `GetSessionInfo`: the information of the session with `session_id`.
    pub fn get_session_info(&self, session_id: &str, callback: GetSessionInfoCallback) {
        let Some(path) = dbus_path() else {
            callback(Err(Loggable::new(here(), "invalid D-Bus path".into())));
            return;
        };
        let weak = Rc::downgrade(&self.shared);
        self.shared.connection.call::<(String,), (ObjectPath,)>(
            CallTarget {
                bus_name: Some(DBUS_NAME),
                object_path: path,
                interface_name: GetSession::INTERFACE_NAME,
                method_name: GetSession::METHOD_NAME,
            },
            &(session_id.to_owned(),),
            Box::new(move |result: Result<(ObjectPath,), Loggable>| {
                on_get_session_path_result(&weak, callback, result);
            }),
            CallOptions::default(),
        );
    }

    /// `GetSessionInfoByPath`: the information of the session at
    /// `session_object_path`.
    pub fn get_session_info_by_path(
        &self,
        session_object_path: &ObjectPath,
        callback: GetSessionInfoCallback,
    ) {
        get_session_info_by_path(&self.shared, session_object_path, callback);
    }

    /// `ListUserSessions`: the sessions of the user `username`.
    pub fn list_user_sessions(&self, username: &str, callback: ListSessionsCallback) {
        let Some(path) = dbus_path() else {
            callback(Err(Loggable::new(here(), "invalid D-Bus path".into())));
            return;
        };
        let weak = Rc::downgrade(&self.shared);
        let username = username.to_owned();
        self.shared.connection.call::<(), (Vec<SessionTuple>,)>(
            CallTarget {
                bus_name: Some(DBUS_NAME),
                object_path: path,
                interface_name: ListSessions::INTERFACE_NAME,
                method_name: ListSessions::METHOD_NAME,
            },
            &(),
            Box::new(move |result: Result<(Vec<SessionTuple>,), Loggable>| {
                on_list_sessions_result(&weak, username, callback, result);
            }),
            CallOptions::default(),
        );
    }

    /// `TerminateSession`: terminates the session at `session_object_path`.
    pub fn terminate_session(
        &self,
        session_object_path: &ObjectPath,
        callback: TerminateSessionCallback,
    ) {
        let weak = Rc::downgrade(&self.shared);
        self.shared.connection.call::<(), ()>(
            CallTarget {
                bus_name: Some(DBUS_NAME),
                object_path: ObjectPathCStr::from(session_object_path),
                interface_name: Terminate::INTERFACE_NAME,
                method_name: Terminate::METHOD_NAME,
            },
            &(),
            Box::new(move |result: Result<(), Loggable>| {
                // As in the C++, the callback is dropped if the manager is gone.
                if weak.upgrade().is_some() {
                    callback(result);
                }
            }),
            CallOptions::default(),
        );
    }

    /// `SubscribeSessionNew`: subscribes to the `SessionNew` signals.
    pub fn subscribe_session_new(
        &self,
        callback: SessionSignalCallback,
    ) -> Box<SignalSubscription> {
        self.shared
            .connection
            .signal_subscribe::<(String, ObjectPath)>(
                Some(DBUS_NAME),
                dbus_path(),
                Some(SessionNew::INTERFACE_NAME),
                Some(SessionNew::SIGNAL_NAME),
                Rc::new(move |(session_id, object_path): (String, ObjectPath)| {
                    callback(session_id, object_path);
                }),
            )
    }

    /// `SubscribeSessionRemoved`: subscribes to the `SessionRemoved` signals.
    pub fn subscribe_session_removed(
        &self,
        callback: SessionSignalCallback,
    ) -> Box<SignalSubscription> {
        self.shared
            .connection
            .signal_subscribe::<(String, ObjectPath)>(
                Some(DBUS_NAME),
                dbus_path(),
                Some(SessionRemoved::INTERFACE_NAME),
                Some(SessionRemoved::SIGNAL_NAME),
                Rc::new(move |(session_id, object_path): (String, ObjectPath)| {
                    callback(session_id, object_path);
                }),
            )
    }
}

/// `OnListSessionsResult`.
fn on_list_sessions_result(
    shared: &Weak<Shared>,
    username: String,
    callback: ListSessionsCallback,
    result: Result<(Vec<SessionTuple>,), Loggable>,
) {
    // As in `on_get_session_path_result`, nothing runs once the manager is gone.
    let Some(shared) = shared.upgrade() else {
        return;
    };
    let (sessions,) = match result {
        Ok(reply) => reply,
        Err(error) => {
            callback(Err(error));
            return;
        }
    };
    let matching_paths: Vec<ObjectPath> = sessions
        .into_iter()
        .filter(|(_, _, user_name, _, _)| *user_name == username)
        .map(|(_, _, _, _, object_path)| object_path)
        .collect();
    if matching_paths.is_empty() {
        callback(Ok(Vec::new()));
        return;
    }
    // The C++ BarrierCallback: the reply is given when all the lookups finished.
    // The failures are logged there, and skipped.
    let barrier = Rc::new(std::cell::RefCell::new(BarrierState {
        remaining: matching_paths.len(),
        results: Vec::new(),
        callback: Some(callback),
    }));
    for path in &matching_paths {
        let barrier = barrier.clone();
        get_session_info_by_path(
            &shared,
            path,
            Box::new(move |result: Result<SessionInfo, Loggable>| {
                let finished = {
                    let mut state = barrier.borrow_mut();
                    state.results.push(result);
                    state.remaining -= 1;
                    if state.remaining == 0 {
                        state
                            .callback
                            .take()
                            .map(|callback| (callback, std::mem::take(&mut state.results)))
                    } else {
                        None
                    }
                };
                if let Some((callback, results)) = finished {
                    let session_infos: Vec<SessionInfo> =
                        results.into_iter().filter_map(Result::ok).collect();
                    callback(Ok(session_infos));
                }
            }),
        );
    }
}

/// The state of the barrier that collects the lookups of `ListUserSessions`.
struct BarrierState {
    remaining: usize,
    results: Vec<Result<SessionInfo, Loggable>>,
    callback: Option<ListSessionsCallback>,
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use remoting_host_s4::linux::gvariant_ref::GVariantRef;
    use remoting_host_s9::linux::gdbus_connection_ref::{
        GDBusConnectionBackend, GDBusConnectionRef, GDBusFdList, RawCall, RawReplyCallback,
        RawSignal,
    };

    use super::*;

    /// A backend that keeps the reply of each call, so that a test decides when
    /// the reply arrives.
    #[derive(Default)]
    struct PendingCalls {
        replies: RefCell<Vec<RawReplyCallback>>,
    }

    impl GDBusConnectionBackend for PendingCalls {
        fn unique_name(&self) -> Option<String> {
            None
        }

        fn call(&self, _request: RawCall, on_complete: RawReplyCallback) {
            self.replies.borrow_mut().push(on_complete);
        }

        fn signal_subscribe(
            &self,
            _sender: Option<&str>,
            _object_path: Option<&str>,
            _interface_name: Option<&str>,
            _signal_name: Option<&str>,
            _on_signal: Rc<dyn Fn(RawSignal)>,
        ) -> u32 {
            0
        }

        fn signal_unsubscribe(&self, _subscription_id: u32) {}
    }

    /// Starts `TerminateSession` on `manager`, and returns the reply of the call
    /// and whether the callback ran.
    fn start_terminate(
        manager: &LoginSessionManager,
        backend: &PendingCalls,
    ) -> (RawReplyCallback, Rc<Cell<bool>>) {
        let session = ObjectPath::try_from_string("/org/freedesktop/login1/session/_32".into())
            .expect("the path is valid");
        let ran = Rc::new(Cell::new(false));
        let ran_for_callback = ran.clone();
        manager.terminate_session(
            &session,
            Box::new(move |result: Result<(), Loggable>| {
                assert!(result.is_ok());
                ran_for_callback.set(true);
            }),
        );
        let reply = backend
            .replies
            .borrow_mut()
            .pop()
            .expect("the call was made");
        (reply, ran)
    }

    #[test]
    fn terminate_callback_runs_while_the_manager_is_alive() {
        let queue = TaskQueue::default();
        let backend = Rc::new(PendingCalls::default());
        let connection = GDBusConnectionRef::from_backend(backend.clone(), queue.clone());
        let manager = LoginSessionManager::new(connection);
        let (reply, ran) = start_terminate(&manager, &backend);
        reply(Ok((
            GVariantRef::new_tuple(Vec::new()),
            GDBusFdList::default(),
        )));
        queue.run_until_idle();
        assert!(ran.get());
    }

    #[test]
    fn terminate_callback_is_dropped_after_the_manager_is_destroyed() {
        let queue = TaskQueue::default();
        let backend = Rc::new(PendingCalls::default());
        let connection = GDBusConnectionRef::from_backend(backend.clone(), queue.clone());
        let manager = LoginSessionManager::new(connection);
        let (reply, ran) = start_terminate(&manager, &backend);
        drop(manager);
        reply(Ok((
            GVariantRef::new_tuple(Vec::new()),
            GDBusFdList::default(),
        )));
        queue.run_until_idle();
        assert!(!ran.get());
    }
}
