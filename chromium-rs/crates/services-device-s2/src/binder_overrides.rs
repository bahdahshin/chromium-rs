// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/binder_overrides.h` and `binder_overrides.cc`.
//!
//! Each C++ function returns a process-wide `RepeatingCallback` slot, which
//! starts out null. Here each slot is a thread-local `RefCell` holding an
//! `Option<Rc<dyn Fn(PendingReceiver<T>)>>`. Thread-local, because the slots
//! hold `Rc` callbacks that do not cross threads. Use [`with_slot`] to read or
//! replace a slot.

use std::cell::RefCell;
use std::rc::Rc;
use std::thread::LocalKey;

use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::services::device::public::mojom::geolocation_context::GeolocationContext;
use chromium_mojom::services::device::public::mojom::haptics::HapticsService;
use chromium_mojom::services::device::public::mojom::pressure_manager::PressureManager;
use chromium_mojom::services::device::public::mojom::time_zone_monitor::TimeZoneMonitor;
use chromium_mojom::services::device::public::mojom::usb_manager::UsbDeviceManager;

/// `base::RepeatingCallback<void(mojo::PendingReceiver<T>)>`, which may be null.
pub type Binder<T> = Option<Rc<dyn Fn(PendingReceiver<T>)>>;

/// `GeolocationContextBinder`.
pub type GeolocationContextBinder = Binder<dyn GeolocationContext>;
/// `HapticsServiceBinder`.
pub type HapticsServiceBinder = Binder<dyn HapticsService>;
/// `PressureManagerBinder`.
pub type PressureManagerBinder = Binder<dyn PressureManager>;
/// `TimeZoneMonitorBinder`.
pub type TimeZoneMonitorBinder = Binder<dyn TimeZoneMonitor>;
/// `UsbDeviceManagerBinder`.
pub type UsbDeviceManagerBinder = Binder<dyn UsbDeviceManager>;

thread_local! {
    static GEOLOCATION_CONTEXT_BINDER: RefCell<GeolocationContextBinder> =
        const { RefCell::new(None) };
    static HAPTICS_SERVICE_BINDER: RefCell<HapticsServiceBinder> =
        const { RefCell::new(None) };
    static PRESSURE_MANAGER_BINDER: RefCell<PressureManagerBinder> =
        const { RefCell::new(None) };
    static TIME_ZONE_MONITOR_BINDER: RefCell<TimeZoneMonitorBinder> =
        const { RefCell::new(None) };
    static USB_DEVICE_MANAGER_BINDER: RefCell<UsbDeviceManagerBinder> =
        const { RefCell::new(None) };
}

/// Gives access to the slot, as the C++ returns a reference to it.
pub fn with_slot<B, R>(slot: &'static LocalKey<RefCell<B>>, f: impl FnOnce(&mut B) -> R) -> R {
    slot.with(|cell| f(&mut cell.borrow_mut()))
}

/// `GetGeolocationContextBinderOverride()`.
pub fn geolocation_context_binder_override() -> &'static LocalKey<RefCell<GeolocationContextBinder>>
{
    &GEOLOCATION_CONTEXT_BINDER
}

/// `GetHapticsServiceBinderOverride()`.
pub fn haptics_service_binder_override() -> &'static LocalKey<RefCell<HapticsServiceBinder>> {
    &HAPTICS_SERVICE_BINDER
}

/// `GetPressureManagerBinderOverride()`.
pub fn pressure_manager_binder_override() -> &'static LocalKey<RefCell<PressureManagerBinder>> {
    &PRESSURE_MANAGER_BINDER
}

/// `GetTimeZoneMonitorBinderOverride()`.
pub fn time_zone_monitor_binder_override() -> &'static LocalKey<RefCell<TimeZoneMonitorBinder>> {
    &TIME_ZONE_MONITOR_BINDER
}

/// `GetUsbDeviceManagerBinderOverride()`.
pub fn usb_device_manager_binder_override() -> &'static LocalKey<RefCell<UsbDeviceManagerBinder>> {
    &USB_DEVICE_MANAGER_BINDER
}

// `GetNFCProviderBinderOverride()` is compiled for Android only, and is not
// ported. See lib.rs.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_start_null_and_keep_what_is_set() {
        with_slot(geolocation_context_binder_override(), |slot| {
            assert!(slot.is_none());
        });
        with_slot(usb_device_manager_binder_override(), |slot| {
            assert!(slot.is_none());
            *slot = Some(Rc::new(|_receiver| {}));
        });
        with_slot(usb_device_manager_binder_override(), |slot| {
            assert!(slot.is_some());
            *slot = None;
        });
    }
}
