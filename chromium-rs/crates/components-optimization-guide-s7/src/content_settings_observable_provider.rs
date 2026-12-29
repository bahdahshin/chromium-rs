// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/browser/content_settings_observable_provider.h`
//! and `content_settings_observable_provider.cc`.
//!
//! `ObservableProvider` is the base of the providers that tell their observers
//! when a setting changes. The C++ class is abstract: it implements the
//! `ProviderInterface` methods only through its subclasses. Here it is a plain
//! struct, which a provider holds.
//!
//! The observers are held weakly, as `base::ObserverList` holds them in C++ too:
//! an observer that is dropped is skipped, and it does not need to be removed.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::thread::{self, ThreadId};

use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;
use components_content_settings_s1::content_settings_observer::Observer;
use components_content_settings_s1::content_settings_pattern::ContentSettingsPattern;
use components_content_settings_s1::content_settings_type_set::ContentSettingsTypeSet;

/// `content_settings::ObservableProvider`.
pub struct ObservableProvider {
    /// `thread_checker_`: the thread that the provider was made on.
    thread: ThreadId,
    /// `observer_list_`, in the order the observers were added. The observers
    /// are weak, as `base::ObserverList` holds them. This is a list of its own
    /// because `chromium_base::observers::ObserverList` has no way to remove
    /// every observer, which `RemoveAllObservers()` needs.
    observer_list: RefCell<Vec<Weak<RefCell<dyn Observer>>>>,
}

impl Drop for ObservableProvider {
    /// The C++ list checks that it is empty when it is destroyed.
    fn drop(&mut self) {
        debug_assert!(self
            .observer_list
            .borrow()
            .iter()
            .all(|o| o.strong_count() == 0));
    }
}

impl Default for ObservableProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl ObservableProvider {
    /// `ObservableProvider()`.
    pub fn new() -> Self {
        Self {
            thread: thread::current().id(),
            observer_list: RefCell::new(Vec::new()),
        }
    }

    /// `AddObserver(observer)`. Adding an observer again has no effect.
    pub fn add_observer(&self, observer: &Rc<RefCell<dyn Observer>>) {
        if !self.has_observer(observer) {
            self.observer_list
                .borrow_mut()
                .push(Rc::downgrade(observer));
        }
    }

    fn has_observer(&self, observer: &Rc<RefCell<dyn Observer>>) -> bool {
        self.observer_list
            .borrow()
            .iter()
            .any(|o| std::ptr::addr_eq(o.as_ptr(), Rc::as_ptr(observer)))
    }

    /// `RemoveObserver(observer)`.
    pub fn remove_observer(&self, observer: &Rc<RefCell<dyn Observer>>) {
        self.observer_list
            .borrow_mut()
            .retain(|o| !std::ptr::addr_eq(o.as_ptr(), Rc::as_ptr(observer)));
    }

    /// `NotifyObservers(primary_pattern, secondary_pattern, content_type)`:
    /// calls `OnContentSettingChanged` of every observer, with the type as a
    /// one-type set.
    pub fn notify_observers(
        &self,
        primary_pattern: &ContentSettingsPattern,
        secondary_pattern: &ContentSettingsPattern,
        content_type: ContentSettingsType,
    ) {
        debug_assert!(primary_pattern.is_valid(), "pattern: {}", primary_pattern);
        debug_assert!(
            secondary_pattern.is_valid(),
            "pattern: {}",
            secondary_pattern
        );
        let type_set = ContentSettingsTypeSet::new(content_type);
        // Observers added during the calls are called too, and ones removed
        // meanwhile are not, as in C++. The list is copied, so that no borrow
        // of it is held while an observer runs.
        let mut index = 0;
        loop {
            let observer = {
                let list = self.observer_list.borrow();
                let Some(weak) = list.get(index) else {
                    break;
                };
                weak.upgrade()
            };
            index += 1;
            if let Some(observer) = observer {
                observer.borrow_mut().on_content_setting_changed(
                    primary_pattern,
                    secondary_pattern,
                    type_set,
                );
            }
        }
    }

    /// `RemoveAllObservers()`.
    pub fn remove_all_observers(&self) {
        self.observer_list.borrow_mut().clear();
    }

    /// `CalledOnValidThread()`: whether the caller is on the thread of the
    /// provider.
    pub fn called_on_valid_thread(&self) -> bool {
        thread::current().id() == self.thread
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType as Type;
    use std::cell::Cell;

    /// An observer that overrides the `ContentSettingsTypeSet` method.
    struct TypeSetObserver {
        callback: Box<dyn FnMut(ContentSettingsTypeSet)>,
    }

    impl Observer for TypeSetObserver {
        fn on_content_setting_changed(
            &mut self,
            _primary_pattern: &ContentSettingsPattern,
            _secondary_pattern: &ContentSettingsPattern,
            content_type_set: ContentSettingsTypeSet,
        ) {
            (self.callback)(content_type_set);
        }
    }

    /// An observer that overrides the deprecated `ContentSettingsType` method.
    struct DeprecatedObserver {
        callback: Box<dyn FnMut(Type)>,
    }

    impl Observer for DeprecatedObserver {
        fn on_content_setting_changed_for_type(
            &mut self,
            _primary_pattern: &ContentSettingsPattern,
            _secondary_pattern: &ContentSettingsPattern,
            content_type: Type,
        ) {
            (self.callback)(content_type);
        }
    }

    type Slot = Rc<RefCell<Option<Rc<RefCell<dyn Observer>>>>>;

    #[test]
    fn observer_self_destroys_during_notify_observers() {
        let provider = ObservableProvider::new();
        let modern_slot: Slot = Rc::new(RefCell::new(None));
        let modern_calls = Rc::new(Cell::new(0));
        let modern: Rc<RefCell<dyn Observer>> = Rc::new(RefCell::new(TypeSetObserver {
            callback: {
                let slot = modern_slot.clone();
                let calls = modern_calls.clone();
                Box::new(move |set| {
                    assert!(set.contains(Type::COOKIES));
                    calls.set(calls.get() + 1);
                    // The observer removes itself, as the C++ test resets its
                    // unique_ptr.
                    slot.borrow_mut().take();
                })
            },
        }));
        provider.add_observer(&modern);
        *modern_slot.borrow_mut() = Some(modern);

        let deprecated_slot: Slot = Rc::new(RefCell::new(None));
        let deprecated_calls = Rc::new(Cell::new(0));
        let deprecated: Rc<RefCell<dyn Observer>> = Rc::new(RefCell::new(DeprecatedObserver {
            callback: {
                let slot = deprecated_slot.clone();
                let calls = deprecated_calls.clone();
                Box::new(move |content_type| {
                    assert_eq!(content_type, Type::COOKIES);
                    calls.set(calls.get() + 1);
                    slot.borrow_mut().take();
                })
            },
        }));
        provider.add_observer(&deprecated);
        *deprecated_slot.borrow_mut() = Some(deprecated);

        let trailing_modern_calls = Rc::new(Cell::new(0));
        let trailing_modern: Rc<RefCell<dyn Observer>> = Rc::new(RefCell::new(TypeSetObserver {
            callback: {
                let calls = trailing_modern_calls.clone();
                Box::new(move |set| {
                    assert!(set.contains(Type::COOKIES));
                    calls.set(calls.get() + 1);
                })
            },
        }));
        provider.add_observer(&trailing_modern);

        let trailing_deprecated_calls = Rc::new(Cell::new(0));
        let trailing_deprecated: Rc<RefCell<dyn Observer>> =
            Rc::new(RefCell::new(DeprecatedObserver {
                callback: {
                    let calls = trailing_deprecated_calls.clone();
                    Box::new(move |content_type| {
                        assert_eq!(content_type, Type::COOKIES);
                        calls.set(calls.get() + 1);
                    })
                },
            }));
        provider.add_observer(&trailing_deprecated);

        provider.notify_observers(
            &ContentSettingsPattern::wildcard(),
            &ContentSettingsPattern::wildcard(),
            Type::COOKIES,
        );
        assert_eq!(modern_calls.get(), 1);
        assert_eq!(deprecated_calls.get(), 1);
        assert_eq!(trailing_modern_calls.get(), 1);
        assert_eq!(trailing_deprecated_calls.get(), 1);
        assert!(modern_slot.borrow().is_none());
        assert!(deprecated_slot.borrow().is_none());
    }

    #[test]
    fn default_implementation_forwards_default_type_to_deprecated_overload() {
        let provider = ObservableProvider::new();
        let modern_calls = Rc::new(Cell::new(0));
        let modern: Rc<RefCell<dyn Observer>> = Rc::new(RefCell::new(TypeSetObserver {
            callback: {
                let calls = modern_calls.clone();
                Box::new(move |set| {
                    assert!(set.contains_all_types());
                    calls.set(calls.get() + 1);
                })
            },
        }));
        provider.add_observer(&modern);

        let deprecated_calls = Rc::new(Cell::new(0));
        let deprecated: Rc<RefCell<dyn Observer>> = Rc::new(RefCell::new(DeprecatedObserver {
            callback: {
                let calls = deprecated_calls.clone();
                Box::new(move |content_type| {
                    assert_eq!(content_type, Type::DEFAULT);
                    calls.set(calls.get() + 1);
                })
            },
        }));
        provider.add_observer(&deprecated);

        provider.notify_observers(
            &ContentSettingsPattern::wildcard(),
            &ContentSettingsPattern::wildcard(),
            Type::DEFAULT,
        );
        assert_eq!(modern_calls.get(), 1);
        assert_eq!(deprecated_calls.get(), 1);

        provider.remove_all_observers();
        assert!(provider.called_on_valid_thread());
    }
}
