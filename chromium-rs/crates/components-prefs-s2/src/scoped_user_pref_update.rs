// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/prefs/scoped_user_pref_update.h` and `.cc`.
//!
//! C++ keeps a pointer into the user pref store and changes the value in place.
//! The store here only lends its value to a closure, so `Get` takes a closure
//! that receives the dictionary or list, and returns what it returns. The
//! change is still made in place, and reported when the update ends, as the
//! C++ destructor does.
//!
//! The C++ keeps the pointer for the whole update. Here each `get` looks the
//! value up again, which gives the same value unless something removed it in
//! between. In C++ that case would be a dangling pointer.

use chromium_base::value::{Dict, List, Value};
use components_prefs_s1::ValueType;

use crate::pref_service::PrefService;

/// `subtle::ScopedUserPrefUpdateBase`: a scope in which the user value of a
/// dictionary or a list can be changed. When the scope ends, a change that was
/// made is reported to the store.
pub struct ScopedUserPrefUpdateBase<'a> {
    service: &'a PrefService,
    path: String,
    /// Whether the user value was found, so that changes are reported.
    value_found: bool,
    /// Used when the user value is not there and cannot be made. It is never
    /// reported, as in C++.
    fallback_value: Option<Value>,
}

impl<'a> ScopedUserPrefUpdateBase<'a> {
    /// `ScopedUserPrefUpdateBase::ScopedUserPrefUpdateBase(PrefService&, string_view)`.
    pub fn new(service: &'a PrefService, path: &str) -> Self {
        Self {
            service,
            path: path.to_string(),
            value_found: false,
            fallback_value: None,
        }
    }

    /// `ScopedUserPrefUpdateBase::GetValueOfType`, with `visit` in place of the
    /// returned pointer. `visit` runs once, with the user value if it is there,
    /// else with a fallback of type `pref_type`.
    fn visit_value_of_type(&mut self, pref_type: ValueType, visit: &mut dyn FnMut(&mut Value)) {
        if self
            .service
            .get_mutable_user_pref(&self.path, pref_type, visit)
        {
            self.value_found = true;
            return;
        }
        // The user value is missing, and cannot be made. C++ dumps a crash
        // report here, and uses an empty value of the type that was asked for.
        let fallback = self.fallback_value.get_or_insert_with(|| {
            if pref_type == ValueType::Dict {
                Value::Dict(Dict::new())
            } else {
                Value::List(List::new())
            }
        });
        visit(fallback);
    }

    /// `ScopedUserPrefUpdateBase::Notify`: reports the change, if a user value
    /// was found.
    fn notify(&mut self) {
        if self.value_found {
            self.value_found = false;
            self.service.report_user_pref_changed(&self.path);
        }
    }
}

impl Drop for ScopedUserPrefUpdateBase<'_> {
    /// `ScopedUserPrefUpdateBase::~ScopedUserPrefUpdateBase`.
    fn drop(&mut self) {
        self.notify();
    }
}

/// `ScopedDictPrefUpdate`: changes a dictionary user pref.
pub struct ScopedDictPrefUpdate<'a> {
    base: ScopedUserPrefUpdateBase<'a>,
}

impl<'a> ScopedDictPrefUpdate<'a> {
    /// `ScopedDictPrefUpdate::ScopedDictPrefUpdate`.
    pub fn new(service: &'a PrefService, path: &str) -> Self {
        Self {
            base: ScopedUserPrefUpdateBase::new(service, path),
        }
    }

    /// `ScopedDictPrefUpdate::Get`, `operator*` and `operator->`: runs `f` on
    /// the dictionary, and returns what `f` returns.
    pub fn get<R>(&mut self, f: impl FnOnce(&mut Dict) -> R) -> R {
        let mut f = Some(f);
        let mut result = None;
        self.base
            .visit_value_of_type(ValueType::Dict, &mut |value| {
                if let (Value::Dict(dict), Some(f)) = (value, f.take()) {
                    result = Some(f(dict));
                }
            });
        match result {
            Some(result) => result,
            None => unreachable!("the visitor gets a dictionary"),
        }
    }
}

/// `ScopedListPrefUpdate`: changes a list user pref.
pub struct ScopedListPrefUpdate<'a> {
    base: ScopedUserPrefUpdateBase<'a>,
}

impl<'a> ScopedListPrefUpdate<'a> {
    /// `ScopedListPrefUpdate::ScopedListPrefUpdate`.
    pub fn new(service: &'a PrefService, path: &str) -> Self {
        Self {
            base: ScopedUserPrefUpdateBase::new(service, path),
        }
    }

    /// `ScopedListPrefUpdate::Get`, `operator*` and `operator->`: runs `f` on
    /// the list, and returns what `f` returns.
    pub fn get<R>(&mut self, f: impl FnOnce(&mut List) -> R) -> R {
        let mut f = Some(f);
        let mut result = None;
        self.base
            .visit_value_of_type(ValueType::List, &mut |value| {
                if let (Value::List(list), Some(f)) = (value, f.take()) {
                    result = Some(f(list));
                }
            });
        match result {
            Some(result) => result,
            None => unreachable!("the visitor gets a list"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pref_change_registrar::PrefChangeRegistrar;
    use crate::test_support::{make_service, register};
    use std::cell::Cell;
    use std::rc::{Rc, Weak};

    const DICT_PREF: &str = "dict_pref_name";
    const LIST_PREF: &str = "list_pref_name";
    const KEY: &str = "key";
    const VALUE: &str = "value";

    /// The service with a dictionary and a list pref, and a registrar that
    /// counts their changes.
    struct Fixture {
        service: Rc<PrefService>,
        dict_changes: Rc<Cell<u32>>,
        list_changes: Rc<Cell<u32>>,
        registrar: PrefChangeRegistrar,
    }

    fn fixture() -> Fixture {
        let (service, _store) = make_service(|registry| {
            register(registry, DICT_PREF, Value::Dict(Dict::new()));
            register(registry, LIST_PREF, Value::List(List::new()));
        });
        let registrar = PrefChangeRegistrar::default();
        registrar.init(&service);
        let dict_changes = Rc::new(Cell::new(0));
        let list_changes = Rc::new(Cell::new(0));
        let dict_count = dict_changes.clone();
        registrar.add_closure(
            DICT_PREF,
            Rc::new(move || dict_count.set(dict_count.get() + 1)),
        );
        let list_count = list_changes.clone();
        registrar.add_closure(
            LIST_PREF,
            Rc::new(move || list_count.set(list_count.get() + 1)),
        );
        Fixture {
            service,
            dict_changes,
            list_changes,
            registrar,
        }
    }

    #[test]
    fn dict_regular_use_reports_once_when_the_update_ends() {
        let f = fixture();
        {
            let mut update = ScopedDictPrefUpdate::new(&f.service, DICT_PREF);
            update.get(|dict| dict.insert(KEY.to_string(), Value::String(VALUE.to_string())));
            assert_eq!(0, f.dict_changes.get());
            assert_eq!(
                Dict::from([(KEY.to_string(), Value::String(VALUE.to_string()))]),
                f.service.get_dict(DICT_PREF)
            );
        }
        assert_eq!(1, f.dict_changes.get());
        assert_eq!(
            Dict::from([(KEY.to_string(), Value::String(VALUE.to_string()))]),
            f.service.get_dict(DICT_PREF)
        );
        assert!(f.registrar.is_observed(DICT_PREF));
    }

    #[test]
    fn dict_update_that_never_touches_the_value_reports_nothing() {
        let f = fixture();
        let old_value = f.service.get_dict(DICT_PREF);
        {
            let _update = ScopedDictPrefUpdate::new(&f.service, DICT_PREF);
        }
        assert_eq!(0, f.dict_changes.get());
        assert_eq!(old_value, f.service.get_dict(DICT_PREF));
    }

    #[test]
    fn dict_update_starts_from_the_default_value() {
        let (service, _store) = make_service(|registry| {
            register(
                registry,
                "mypref",
                Value::Dict(Dict::from([
                    ("firstkey".to_string(), Value::String("value".into())),
                    ("secondkey".to_string(), Value::String("value".into())),
                ])),
            );
        });
        assert_eq!(2, service.get_dict("mypref").len());
        let mut update = ScopedDictPrefUpdate::new(&service, "mypref");
        update.get(|dict| dict.insert("thirdkey".to_string(), Value::String("value".into())));
        drop(update);
        assert_eq!(3, service.get_dict("mypref").len());
    }

    #[test]
    fn list_regular_use_reports_once_when_the_update_ends() {
        let f = fixture();
        {
            let mut update = ScopedListPrefUpdate::new(&f.service, LIST_PREF);
            update.get(|list| list.push(Value::String(VALUE.to_string())));
            assert_eq!(0, f.list_changes.get());
        }
        assert_eq!(1, f.list_changes.get());
        assert_eq!(
            vec![Value::String(VALUE.to_string())],
            f.service.get_list(LIST_PREF)
        );
    }

    #[test]
    fn list_update_that_never_touches_the_value_reports_nothing() {
        let f = fixture();
        let old_value = f.service.get_list(LIST_PREF);
        {
            let _update = ScopedListPrefUpdate::new(&f.service, LIST_PREF);
        }
        assert_eq!(0, f.list_changes.get());
        assert_eq!(old_value, f.service.get_list(LIST_PREF));
    }

    #[test]
    fn list_update_starts_from_the_default_value() {
        let (service, _store) = make_service(|registry| {
            register(
                registry,
                "mypref",
                Value::List(vec![
                    Value::String("firstvalue".into()),
                    Value::String("secondvalue".into()),
                ]),
            );
        });
        assert_eq!(2, service.get_list("mypref").len());
        let mut update = ScopedListPrefUpdate::new(&service, "mypref");
        update.get(|list| list.push(Value::String("thirdvalue".into())));
        drop(update);
        assert_eq!(3, service.get_list("mypref").len());
    }

    #[test]
    fn a_change_observer_may_clear_the_pref_while_the_update_reports() {
        let (service, _store) = make_service(|registry| {
            register(registry, DICT_PREF, Value::Dict(Dict::new()));
        });
        let registrar = PrefChangeRegistrar::default();
        registrar.init(&service);
        let weak: Weak<PrefService> = Rc::downgrade(&service);
        registrar.add_closure(
            DICT_PREF,
            Rc::new(move || {
                if let Some(service) = weak.upgrade() {
                    service.clear_pref(DICT_PREF);
                }
            }),
        );
        {
            let mut update = ScopedDictPrefUpdate::new(&service, DICT_PREF);
            update.get(|dict| dict.insert(KEY.to_string(), Value::String(VALUE.to_string())));
        }
        assert_eq!(Dict::new(), service.get_dict(DICT_PREF));
    }

    #[test]
    fn fallback_is_used_when_the_user_value_cannot_be_made() {
        let (service, _store) = make_service(|registry| {
            register(registry, DICT_PREF, Value::Dict(Dict::new()));
        });
        let mut base = ScopedUserPrefUpdateBase::new(&service, "not.registered");
        let mut seen = false;
        base.visit_value_of_type(ValueType::Dict, &mut |value| {
            seen = matches!(value, Value::Dict(_));
        });
        assert!(seen);
        assert!(!base.value_found);
    }
}
