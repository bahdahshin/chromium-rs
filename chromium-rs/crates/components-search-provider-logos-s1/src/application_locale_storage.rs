// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/application_locale_storage/application_locale_storage.h` and
//! `.cc`: the locale that the application uses.
//!
//! The C++ class stores a `base::i18n::LanguageTag`. That type is not in any
//! crate, so the tag type is a parameter, [`LanguageTagType`]: a copyable
//! value that can be built from a known tag text such as `"und"`.

use std::rc::{Rc, Weak};

/// The tag type of [`ApplicationLocaleStorage`], standing in for
/// `base::i18n::LanguageTag`. `known_tag` gives the tag for a known BCP 47
/// text, as `base::i18n::GetKnownLanguageTag`.
pub trait LanguageTagType: Clone + PartialEq + std::fmt::Debug {
    /// `base::i18n::GetKnownLanguageTag(text)`.
    fn known_tag(text: &str) -> Self;
}

/// Callbacks for a change of the locale. A callback is held while its
/// [`Subscription`] is alive (`base::CallbackListSubscription`).
type LocaleChangedCallback<T> = Box<dyn Fn(&T)>;

/// `base::CallbackListSubscription`: removes the callback when dropped.
pub struct Subscription<T: LanguageTagType> {
    id: u64,
    callbacks: Weak<CallbackList<T>>,
}

/// The registered callbacks of one [`ApplicationLocaleStorage`].
struct CallbackList<T: LanguageTagType> {
    next_id: std::cell::Cell<u64>,
    callbacks: std::cell::RefCell<Vec<(u64, Rc<LocaleChangedCallback<T>>)>>,
}

impl<T: LanguageTagType> Drop for Subscription<T> {
    fn drop(&mut self) {
        if let Some(list) = self.callbacks.upgrade() {
            list.callbacks.borrow_mut().retain(|(id, _)| *id != self.id);
        }
    }
}

/// `ApplicationLocaleStorage`. Manages the locale used by the application.
/// Must be used from one thread.
pub struct ApplicationLocaleStorage<T: LanguageTagType> {
    locale: T,
    on_locale_changed_callback_list: Rc<CallbackList<T>>,
}

impl<T: LanguageTagType> Default for ApplicationLocaleStorage<T> {
    /// `ApplicationLocaleStorage::ApplicationLocaleStorage()`: the tag starts
    /// as `"und"`.
    fn default() -> Self {
        Self::new()
    }
}

impl<T: LanguageTagType> ApplicationLocaleStorage<T> {
    /// `ApplicationLocaleStorage::ApplicationLocaleStorage()`.
    pub fn new() -> Self {
        ApplicationLocaleStorage {
            locale: T::known_tag("und"),
            on_locale_changed_callback_list: Rc::new(CallbackList {
                next_id: std::cell::Cell::new(0),
                callbacks: std::cell::RefCell::new(Vec::new()),
            }),
        }
    }

    /// `ApplicationLocaleStorage::GetTag`: the current locale language tag.
    pub fn get_tag(&self) -> &T {
        &self.locale
    }

    /// `ApplicationLocaleStorage::SetTag`. Changes the locale language tag and
    /// calls the registered callbacks with the new tag, in the order they were
    /// registered.
    pub fn set_tag(&mut self, new_locale: T) {
        self.locale = new_locale;
        // Like `base::RepeatingCallbackList::Notify`: the callbacks run in the
        // order they were added, a callback removed during the notification is
        // not run, and a callback added during it is run by the same pass. The
        // ids only grow, so the next callback is the first one with a larger id
        // than the last one run. The list is not borrowed while a callback runs,
        // so a callback may add or drop subscriptions.
        let list = Rc::clone(&self.on_locale_changed_callback_list);
        let mut last_id: Option<u64> = None;
        loop {
            let next = list
                .callbacks
                .borrow()
                .iter()
                .find(|(id, _)| match last_id {
                    Some(last) => *id > last,
                    None => true,
                })
                .map(|(id, callback)| (*id, Rc::clone(callback)));
            let Some((id, callback)) = next else {
                break;
            };
            last_id = Some(id);
            callback(&self.locale);
        }
    }

    /// `ApplicationLocaleStorage::RegisterOnLocaleChangedCallback`. The
    /// callback is removed when the returned subscription is dropped.
    pub fn register_on_locale_changed_callback(
        &self,
        callback: impl Fn(&T) + 'static,
    ) -> Subscription<T> {
        let list = &self.on_locale_changed_callback_list;
        let id = list.next_id.get();
        list.next_id.set(id + 1);
        let callback: LocaleChangedCallback<T> = Box::new(callback);
        list.callbacks.borrow_mut().push((id, Rc::new(callback)));
        Subscription {
            id,
            callbacks: Rc::downgrade(list),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    /// A tag that is its text. `known_tag` gives the same tag for the same
    /// text, as `base::i18n::GetKnownLanguageTag` does for known tags.
    #[derive(Clone, Debug, PartialEq)]
    struct Tag(String);

    impl LanguageTagType for Tag {
        fn known_tag(text: &str) -> Self {
            Tag(text.to_string())
        }
    }

    #[test]
    fn get_tag_should_return_previous_set_tag() {
        let mut locale_storage = ApplicationLocaleStorage::<Tag>::new();
        locale_storage.set_tag(Tag::known_tag("pt-BR"));
        assert_eq!(locale_storage.get_tag(), &Tag::known_tag("pt-BR"));
    }

    #[test]
    fn set_tag_should_trigger_callback() {
        let history = Rc::new(RefCell::new(Vec::<Tag>::new()));
        let mut locale_storage = ApplicationLocaleStorage::<Tag>::new();
        {
            let history = Rc::clone(&history);
            let _subscription =
                locale_storage.register_on_locale_changed_callback(move |new_locale| {
                    history.borrow_mut().push(new_locale.clone());
                });
            locale_storage.set_tag(Tag::known_tag("ja"));
            locale_storage.set_tag(Tag::known_tag("fr"));
        }
        let history = history.borrow();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0], Tag::known_tag("ja"));
        assert_eq!(history[1], Tag::known_tag("fr"));
    }

    #[test]
    fn callback_removed_during_notify_is_not_run() {
        let calls = Rc::new(RefCell::new(Vec::<&'static str>::new()));
        let mut locale_storage = ApplicationLocaleStorage::<Tag>::new();
        let second_slot: Rc<RefCell<Option<Subscription<Tag>>>> = Rc::new(RefCell::new(None));
        let first_calls = Rc::clone(&calls);
        let first_slot = Rc::clone(&second_slot);
        let _first = locale_storage.register_on_locale_changed_callback(move |_| {
            first_calls.borrow_mut().push("first");
            // Dropping the second subscription removes its callback.
            let removed = first_slot.borrow_mut().take();
            drop(removed);
        });
        let second_calls = Rc::clone(&calls);
        *second_slot.borrow_mut() = Some(locale_storage.register_on_locale_changed_callback(
            move |_| {
                second_calls.borrow_mut().push("second");
            },
        ));
        locale_storage.set_tag(Tag::known_tag("ja"));
        assert_eq!(*calls.borrow(), vec!["first"]);
    }

    #[test]
    fn callbacks_run_in_the_order_they_were_added() {
        let calls = Rc::new(RefCell::new(Vec::<&'static str>::new()));
        let mut locale_storage = ApplicationLocaleStorage::<Tag>::new();
        let first_calls = Rc::clone(&calls);
        let _first = locale_storage.register_on_locale_changed_callback(move |_| {
            first_calls.borrow_mut().push("first");
        });
        let second_calls = Rc::clone(&calls);
        let _second = locale_storage.register_on_locale_changed_callback(move |_| {
            second_calls.borrow_mut().push("second");
        });
        locale_storage.set_tag(Tag::known_tag("fr"));
        assert_eq!(*calls.borrow(), vec!["first", "second"]);
    }
}
