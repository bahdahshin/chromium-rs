// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/gnome_desktop_display_info_monitor.{h,cc}`.
//!
//! The C++ `GetLatestDisplayInfo()` returns a pointer into the object. Here
//! the info sits in a `RefCell`, so it is read with
//! `with_latest_display_info`, which passes it to a closure. The
//! `DesktopDisplayInfoMonitor` trait cannot be implemented for this type for
//! that reason.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::{CallbackList, Subscription};
use remoting_base_s1::constants::DEFAULT_DPI;
use remoting_host_s1::desktop_display_info::{DesktopDisplayInfo, DisplayGeometry, PixelType};
use remoting_host_s13::linux::gnome_display_config_monitor::{
    Subscription as GnomeSubscription, WeakGnomeDisplayConfigMonitor,
};
use remoting_host_s5::linux::gnome_display_config::{GnomeDisplayConfig, LayoutMode};

/// Shared state, which the GNOME callback reaches through a `Weak`.
struct Inner {
    /// `display_config_monitor_`. `None` when the C++ `WeakPtr` is empty.
    display_config_monitor: Option<WeakGnomeDisplayConfigMonitor>,
    /// `monitors_changed_subscription_`. Set while the monitor is started.
    monitors_changed_subscription: RefCell<Option<GnomeSubscription>>,
    /// `desktop_display_info_`.
    desktop_display_info: RefCell<Option<DesktopDisplayInfo>>,
    /// `callback_list_`.
    callback_list: CallbackList<()>,
}

/// Converts GNOME's display configuration into `DesktopDisplayInfo`.
pub struct GnomeDesktopDisplayInfoMonitor {
    inner: Rc<Inner>,
}

impl GnomeDesktopDisplayInfoMonitor {
    /// `display_config_monitor` may be `None`, as an empty `WeakPtr` is in C++.
    pub fn new(display_config_monitor: Option<WeakGnomeDisplayConfigMonitor>) -> Self {
        Self {
            inner: Rc::new(Inner {
                display_config_monitor,
                monitors_changed_subscription: RefCell::new(None),
                desktop_display_info: RefCell::new(None),
                callback_list: CallbackList::default(),
            }),
        }
    }

    /// `Start`: subscribes to the GNOME monitor, and gets the current
    /// configuration right away. Does nothing if already started.
    pub fn start(&mut self) {
        if self.is_started() {
            return;
        }
        let Some(monitor) = self
            .inner
            .display_config_monitor
            .as_ref()
            .and_then(WeakGnomeDisplayConfigMonitor::upgrade)
        else {
            return;
        };
        let weak: Weak<Inner> = Rc::downgrade(&self.inner);
        let subscription = monitor.add_callback(
            Rc::new(move |config: &GnomeDisplayConfig| {
                if let Some(inner) = weak.upgrade() {
                    on_gnome_display_config_received(&inner, config);
                }
            }),
            /*call_with_current_config=*/ true,
        );
        *self.inner.monitors_changed_subscription.borrow_mut() = Some(subscription);
    }

    /// `IsStarted`.
    pub fn is_started(&self) -> bool {
        self.inner.monitors_changed_subscription.borrow().is_some()
    }

    /// `GetLatestDisplayInfo`: calls `f` with the latest info, or with `None`
    /// before the first configuration arrived.
    pub fn with_latest_display_info<R>(
        &self,
        f: impl FnOnce(Option<&DesktopDisplayInfo>) -> R,
    ) -> R {
        let info = self.inner.desktop_display_info.borrow();
        f(info.as_ref())
    }

    /// `AddCallback`: `callback` runs after each new configuration. Dropping the
    /// subscription removes it.
    pub fn add_callback(&self, callback: Rc<dyn Fn()>) -> Subscription {
        self.inner.callback_list.add(move |_: &()| callback())
    }
}

/// `OnGnomeDisplayConfigReceived`.
fn on_gnome_display_config_received(inner: &Inner, config: &GnomeDisplayConfig) {
    let is_physical = config.layout_mode == LayoutMode::Physical;
    let mut info = DesktopDisplayInfo::default();
    info.set_pixel_type(Some(if is_physical {
        PixelType::Physical
    } else {
        PixelType::Logical
    }));
    for (name, monitor) in &config.monitors {
        let Some(current_mode) = monitor.get_current_mode() else {
            eprintln!("Monitor {name} ignored because it has no current mode");
            continue;
        };
        // The C++ computes an `int` from a double, then passes it as a
        // `uint32_t`: the Rust casts below truncate the same way.
        let (width, height) = if is_physical {
            (current_mode.width, current_mode.height)
        } else {
            (
                (f64::from(current_mode.width) / monitor.scale) as i32,
                (f64::from(current_mode.height) / monitor.scale) as i32,
            )
        };
        let dpi = (f64::from(DEFAULT_DPI) * monitor.scale) as u32;
        info.add_display(DisplayGeometry::new(
            GnomeDisplayConfig::get_screen_id(name),
            monitor.x,
            monitor.y,
            width as u32,
            height as u32,
            dpi,
            24,
            monitor.is_primary,
            name.clone(),
        ));
    }
    *inner.desktop_display_info.borrow_mut() = Some(info);
    inner.callback_list.notify(&());
}
