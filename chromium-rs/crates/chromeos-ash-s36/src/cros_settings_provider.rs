// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/settings/cros_settings_provider.{h,cc}`.
//!
//! `CrosSettingsProvider` is an abstract class in C++. Here it is the trait
//! [`CrosSettingsProvider`]. The state that the C++ base class keeps, the
//! notify callback, is [`CrosSettingsProviderBase`], which each provider holds
//! and exposes through [`CrosSettingsProvider::base`].

use std::rc::Rc;

use chromium_base::value::Value;

/// `CrosSettingsProvider::NotifyObserversCallback`: called with the path of a
/// changed setting.
pub type NotifyObserversCallback = Rc<dyn Fn(&str)>;

/// `CrosSettingsProvider::TrustedStatus`: the result of a trusted check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustedStatus {
    /// The trusted values were populated in the cache and can be accessed
    /// until the next iteration of the message loop.
    Trusted,
    /// Either a store or a load operation is in progress. The callback of
    /// `prepare_trusted_values` is invoked once the verification has finished.
    TemporarilyUntrusted,
    /// The verification of the trusted store has failed permanently.
    PermanentlyUntrusted,
}

/// The data members of the C++ base class.
#[derive(Default)]
pub struct CrosSettingsProviderBase {
    /// `notify_cb_`. `None` is the null callback of C++.
    notify_cb: Option<NotifyObserversCallback>,
}

impl CrosSettingsProviderBase {
    /// The constructor of the C++ class: `CrosSettingsProvider(notify_cb)`.
    pub fn new(notify_cb: Option<NotifyObserversCallback>) -> Self {
        Self { notify_cb }
    }

    /// `NotifyObservers(path)`: does nothing when there is no callback.
    pub fn notify_observers(&self, path: &str) {
        if let Some(notify_cb) = &self.notify_cb {
            notify_cb(path);
        }
    }

    /// `SetNotifyObserversCallback(notify_cb)`: replaces the callback.
    pub fn set_notify_observers_callback(&mut self, notify_cb: Option<NotifyObserversCallback>) {
        self.notify_cb = notify_cb;
    }
}

/// `CrosSettingsProvider`: a source of ChromeOS settings.
pub trait CrosSettingsProvider {
    /// The base class state of the provider.
    fn base(&self) -> &CrosSettingsProviderBase;

    /// The base class state of the provider, mutable.
    fn base_mut(&mut self) -> &mut CrosSettingsProviderBase;

    /// `Get(path)`: the value of the setting at `path`, or `None` when the
    /// provider has no value for it.
    fn get(&self, path: &str) -> Option<&Value>;

    /// `PrepareTrustedValues(callback)`. When a provider needs to read from a
    /// trusted store, it takes `callback` out of the option and calls it once
    /// the trusted values are there; the caller then asks again.
    fn prepare_trusted_values(&mut self, callback: &mut Option<Box<dyn FnOnce()>>)
        -> TrustedStatus;

    /// `HandlesSetting(path)`: whether the provider serves the setting at
    /// `path`, or a setting under its prefix.
    fn handles_setting(&self, path: &str) -> bool;

    /// `SetNotifyObserversCallback(notify_cb)`.
    fn set_notify_observers_callback(&mut self, notify_cb: Option<NotifyObserversCallback>) {
        self.base_mut().set_notify_observers_callback(notify_cb);
    }

    /// `NotifyObservers(path)`: for the provider itself, to report a change.
    fn notify_observers(&self, path: &str) {
        self.base().notify_observers(path);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A provider with no settings. It only keeps the base class.
    struct EmptyProvider {
        base: CrosSettingsProviderBase,
    }

    impl CrosSettingsProvider for EmptyProvider {
        fn base(&self) -> &CrosSettingsProviderBase {
            &self.base
        }

        fn base_mut(&mut self) -> &mut CrosSettingsProviderBase {
            &mut self.base
        }

        fn get(&self, _path: &str) -> Option<&Value> {
            None
        }

        fn prepare_trusted_values(
            &mut self,
            _callback: &mut Option<Box<dyn FnOnce()>>,
        ) -> TrustedStatus {
            TrustedStatus::Trusted
        }

        fn handles_setting(&self, _path: &str) -> bool {
            false
        }
    }

    #[test]
    fn notify_without_callback_does_nothing() {
        let provider = EmptyProvider {
            base: CrosSettingsProviderBase::new(None),
        };
        provider.notify_observers("cros.a");
    }

    #[test]
    fn notify_calls_the_callback_with_the_path() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&seen);
        let provider = EmptyProvider {
            base: CrosSettingsProviderBase::new(Some(Rc::new(move |path: &str| {
                sink.borrow_mut().push(path.to_owned());
            }))),
        };
        provider.notify_observers("cros.a");
        provider.notify_observers("cros.b");
        assert_eq!(*seen.borrow(), ["cros.a".to_owned(), "cros.b".to_owned()]);
    }

    #[test]
    fn set_callback_replaces_and_can_clear() {
        let first = Rc::new(RefCell::new(0));
        let second = Rc::new(RefCell::new(0));
        let f = Rc::clone(&first);
        let s = Rc::clone(&second);
        let mut provider = EmptyProvider {
            base: CrosSettingsProviderBase::new(Some(Rc::new(move |_: &str| {
                *f.borrow_mut() += 1;
            }))),
        };
        provider.set_notify_observers_callback(Some(Rc::new(move |_: &str| {
            *s.borrow_mut() += 1;
        })));
        provider.notify_observers("cros.a");
        assert_eq!((*first.borrow(), *second.borrow()), (0, 1));
        provider.set_notify_observers_callback(None);
        provider.notify_observers("cros.a");
        assert_eq!((*first.borrow(), *second.borrow()), (0, 1));
    }

    #[test]
    fn trusted_status_values_are_distinct() {
        assert_ne!(TrustedStatus::Trusted, TrustedStatus::TemporarilyUntrusted);
        assert_ne!(
            TrustedStatus::TemporarilyUntrusted,
            TrustedStatus::PermanentlyUntrusted
        );
    }
}
