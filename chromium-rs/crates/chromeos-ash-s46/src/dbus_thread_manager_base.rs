// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/dbus/init/dbus_thread_manager_base.{h,cc}`.
//!
//! Manages the D-Bus thread and the connection to the system bus. Whether the
//! real clients are used is decided once, at construction.
//!
//! The thread, the bus and the statistics are made by the [`DBusConnector`] that
//! the caller passes in, since they need the transport of the system.

/// The calls that the manager makes to set up and tear down D-Bus.
pub trait DBusConnector {
    /// The connection to the system bus.
    type Bus;

    /// `dbus::statistics::Initialize()`.
    fn initialize_statistics(&self);

    /// Starts the D-Bus thread, named "D-Bus thread", with an IO message pump.
    fn start_dbus_thread(&self);

    /// `dbus::Bus(SYSTEM, PRIVATE)` on the D-Bus thread.
    fn connect_system_bus(&self) -> Self::Bus;

    /// `Bus::ShutdownOnDBusThreadAndBlock()`.
    fn shut_down_system_bus(&self, bus: Self::Bus);

    /// Stops the D-Bus thread.
    fn stop_dbus_thread(&self);

    /// `dbus::statistics::Shutdown()`.
    fn shutdown_statistics(&self);
}

/// `GetUseRealClients()`: whether to use real D-Bus clients or the stubs.
///
/// `uses_real_dbus_clients_build` is the build flag USE_REAL_DBUS_CLIENTS.
/// `dbus_stub` is the value of the `dbus-stub` switch, or `None` if the switch is
/// not on the command line. Without the flag, the real clients are used on
/// ChromeOS unless the switch is on, and always when the switch says "never".
pub fn get_use_real_clients(
    uses_real_dbus_clients_build: bool,
    is_running_on_chromeos: bool,
    dbus_stub: Option<&str>,
) -> bool {
    if uses_real_dbus_clients_build {
        return true;
    }
    // The switch value is read as in the C++: the real clients are used on
    // ChromeOS when the switch is absent, and always when it says "never".
    (is_running_on_chromeos && dbus_stub.is_none()) || dbus_stub.unwrap_or("") == "never"
}

/// `chromeos::DBusThreadManagerBase`.
pub struct DBusThreadManagerBase<C: DBusConnector> {
    /// Whether to use real or fake D-Bus clients.
    use_real_clients: bool,
    connector: C,
    dbus_thread_started: bool,
    system_bus: Option<C::Bus>,
}

impl<C: DBusConnector> DBusThreadManagerBase<C> {
    /// `DBusThreadManagerBase()`: when the real clients are used, starts the
    /// thread and connects to the system bus.
    pub fn new(
        connector: C,
        uses_real_dbus_clients_build: bool,
        is_running_on_chromeos: bool,
        dbus_stub: Option<&str>,
    ) -> Self {
        let use_real_clients = get_use_real_clients(
            uses_real_dbus_clients_build,
            is_running_on_chromeos,
            dbus_stub,
        );
        connector.initialize_statistics();
        let mut dbus_thread_started = false;
        let mut system_bus = None;
        if use_real_clients {
            connector.start_dbus_thread();
            dbus_thread_started = true;
            system_bus = Some(connector.connect_system_bus());
        }
        Self {
            use_real_clients,
            connector,
            dbus_thread_started,
            system_bus,
        }
    }

    /// `IsUsingFakes()`: true if the clients are faked.
    pub fn is_using_fakes(&self) -> bool {
        !self.use_real_clients
    }

    /// `GetSystemBus()`: the system bus, or `None` when the clients are faked.
    pub fn get_system_bus(&self) -> Option<&C::Bus> {
        self.system_bus.as_ref()
    }
}

impl<C: DBusConnector> Drop for DBusThreadManagerBase<C> {
    /// `~DBusThreadManagerBase()`: shuts the bus down, then stops the thread, then
    /// shuts the statistics down.
    fn drop(&mut self) {
        if let Some(bus) = self.system_bus.take() {
            self.connector.shut_down_system_bus(bus);
        }
        if self.dbus_thread_started {
            self.connector.stop_dbus_thread();
        }
        self.connector.shutdown_statistics();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    /// A connector that records the calls, in order.
    #[derive(Clone, Default)]
    struct FakeConnector {
        calls: Rc<RefCell<Vec<&'static str>>>,
    }

    impl DBusConnector for FakeConnector {
        type Bus = &'static str;

        fn initialize_statistics(&self) {
            self.calls.borrow_mut().push("initialize_statistics");
        }
        fn start_dbus_thread(&self) {
            self.calls.borrow_mut().push("start_dbus_thread");
        }
        fn connect_system_bus(&self) -> Self::Bus {
            self.calls.borrow_mut().push("connect_system_bus");
            "system bus"
        }
        fn shut_down_system_bus(&self, _bus: Self::Bus) {
            self.calls.borrow_mut().push("shut_down_system_bus");
        }
        fn stop_dbus_thread(&self) {
            self.calls.borrow_mut().push("stop_dbus_thread");
        }
        fn shutdown_statistics(&self) {
            self.calls.borrow_mut().push("shutdown_statistics");
        }
    }

    #[test]
    fn real_clients_on_chromeos_start_the_thread_and_bus() {
        let connector = FakeConnector::default();
        let calls = Rc::clone(&connector.calls);
        {
            let manager = DBusThreadManagerBase::new(connector, false, true, None);
            assert!(!manager.is_using_fakes());
            assert_eq!(manager.get_system_bus(), Some(&"system bus"));
        }
        assert_eq!(
            *calls.borrow(),
            vec![
                "initialize_statistics",
                "start_dbus_thread",
                "connect_system_bus",
                "shut_down_system_bus",
                "stop_dbus_thread",
                "shutdown_statistics",
            ]
        );
    }

    #[test]
    fn fakes_off_chromeos_make_no_thread_and_no_bus() {
        let connector = FakeConnector::default();
        let calls = Rc::clone(&connector.calls);
        {
            let manager = DBusThreadManagerBase::new(connector, false, false, None);
            assert!(manager.is_using_fakes());
            assert_eq!(manager.get_system_bus(), None);
        }
        assert_eq!(
            *calls.borrow(),
            vec!["initialize_statistics", "shutdown_statistics"]
        );
    }

    #[test]
    fn stub_switch_turns_the_real_clients_off_on_chromeos() {
        assert!(!get_use_real_clients(false, true, Some("")));
        assert!(!get_use_real_clients(false, true, Some("yes")));
    }

    #[test]
    fn stub_switch_never_uses_the_real_clients() {
        assert!(get_use_real_clients(false, false, Some("never")));
        assert!(get_use_real_clients(false, true, Some("never")));
    }

    #[test]
    fn build_flag_always_uses_the_real_clients() {
        assert!(get_use_real_clients(true, false, Some("yes")));
        assert!(get_use_real_clients(true, false, None));
    }

    #[test]
    fn off_chromeos_without_switch_uses_fakes() {
        assert!(!get_use_real_clients(false, false, None));
    }
}
