// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/prefs/pref_member.h` and `pref_member.cc`.
//!
//! `PrefMember<T>` keeps a copy of a preference, updated when the preference
//! changes. In C++ the copy lives in a ref-counted `Internal` that can be moved
//! to another sequence. This port runs on one sequence, so `Internal` is a plain
//! struct, and `MoveToSequence` and the posting to another sequence are not
//! ported.
//!
//! The C++ template specializations are the [`PrefMemberValue`] impls. The
//! `LanguageTag` specialization is not ported, since `base::i18n::LanguageTag`
//! is not in the crates.
//!
//! The observer is the `Rc<MemberCore<T>>`, so that the service can compare
//! its identity when the member is removed.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromium_base::value::{List, Value};
use components_prefs_s1::pref_observer::PrefObserver;

use crate::pref_service::PrefService;
use crate::value_conv::value_to_file_path;

/// `CopyStringView`: a `std::string` with the contents of `view`.
/// A callback that receives the name of the changed pref.
type NamedObserver = Rc<dyn Fn(&str)>;

fn copy_string_view(view: &str) -> String {
    view.to_string()
}

/// `PrefMemberVectorStringUpdate`: the strings of a list value. Gives `None`
/// unless the value is a list of strings.
pub fn pref_member_vector_string_update(value: &Value) -> Option<Vec<String>> {
    let Value::List(items) = value else {
        return None;
    };
    let mut local_vector = Vec::with_capacity(items.len());
    for item in items {
        match item {
            Value::String(text) => local_vector.push(text.clone()),
            _ => return None,
        }
    }
    Some(local_vector)
}

/// The value types that a `PrefMember` can hold. Each has the C++
/// `UpdateValueInternal` and `UpdatePref` specialization.
pub trait PrefMemberValue: Clone + Default + 'static {
    /// `UpdateValueInternal`: the value that `value` stands for, or `None` if
    /// it does not have the right type.
    fn from_value(value: &Value) -> Option<Self>;

    /// `UpdatePref`: stores `value` in the preference `path`.
    fn update_pref(prefs: &PrefService, path: &str, value: &Self);
}

impl PrefMemberValue for bool {
    fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::Bool(flag) => Some(*flag),
            _ => None,
        }
    }

    fn update_pref(prefs: &PrefService, path: &str, value: &Self) {
        prefs.set_boolean(path, *value);
    }
}

impl PrefMemberValue for i32 {
    fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::Int(number) => Some(*number),
            _ => None,
        }
    }

    fn update_pref(prefs: &PrefService, path: &str, value: &Self) {
        prefs.set_integer(path, *value);
    }
}

impl PrefMemberValue for f64 {
    /// A double, or an int, which is read as a double.
    fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::Double(number) => Some(*number),
            Value::Int(number) => Some(f64::from(*number)),
            _ => None,
        }
    }

    fn update_pref(prefs: &PrefService, path: &str, value: &Self) {
        prefs.set_double(path, *value);
    }
}

impl PrefMemberValue for String {
    fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::String(text) => Some(text.clone()),
            _ => None,
        }
    }

    fn update_pref(prefs: &PrefService, path: &str, value: &Self) {
        prefs.set_string(path, value);
    }
}

impl PrefMemberValue for PathBuf {
    fn from_value(value: &Value) -> Option<Self> {
        value_to_file_path(value)
    }

    fn update_pref(prefs: &PrefService, path: &str, value: &Self) {
        prefs.set_file_path(path, value);
    }
}

impl PrefMemberValue for Vec<String> {
    fn from_value(value: &Value) -> Option<Self> {
        pref_member_vector_string_update(value)
    }

    fn update_pref(prefs: &PrefService, path: &str, value: &Self) {
        let mut list_value = List::new();
        for item in value {
            list_value.push(Value::String(item.clone()));
        }
        prefs.set_list(path, list_value);
    }
}

/// `PrefMemberBase::Internal`: the copy of the value, and what it says about
/// the preference.
struct Internal<T> {
    value: RefCell<T>,
    is_managed: Cell<bool>,
    is_user_modifiable: Cell<bool>,
    is_default_value: Cell<bool>,
}

impl<T: PrefMemberValue> Internal<T> {
    /// `PrefMemberBase::Internal::Internal`.
    fn new() -> Self {
        Self {
            value: RefCell::new(T::default()),
            is_managed: Cell::new(false),
            is_user_modifiable: Cell::new(false),
            is_default_value: Cell::new(false),
        }
    }

    /// `PrefMemberBase::Internal::UpdateValue`. The value is only stored when
    /// it has the right type. The flags are always set, as in C++.
    fn update_value(
        &self,
        value: &Value,
        is_managed: bool,
        is_user_modifiable: bool,
        is_default: bool,
    ) {
        let converted = T::from_value(value);
        debug_assert!(
            converted.is_some(),
            "the value does not have the member's type"
        );
        if let Some(converted) = converted {
            *self.value.borrow_mut() = converted;
        }
        self.is_managed.set(is_managed);
        self.is_user_modifiable.set(is_user_modifiable);
        self.is_default_value.set(is_default);
    }
}

/// `PrefMemberBase`: the part of a member that does not depend on the type. It
/// is also the observer that the service calls.
pub struct MemberCore<T: PrefMemberValue> {
    pref_name: RefCell<String>,
    observer: RefCell<Option<NamedObserver>>,
    prefs: RefCell<Option<Weak<PrefService>>>,
    setting_value: Cell<bool>,
    internal: RefCell<Option<Rc<Internal<T>>>>,
}

impl<T: PrefMemberValue> MemberCore<T> {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            pref_name: RefCell::new(String::new()),
            observer: RefCell::new(None),
            prefs: RefCell::new(None),
            setting_value: Cell::new(false),
            internal: RefCell::new(None),
        })
    }

    /// `PrefMemberBase::prefs`.
    fn prefs(&self) -> Option<Rc<PrefService>> {
        self.prefs.borrow().as_ref().and_then(Weak::upgrade)
    }

    /// `PrefMemberBase::Init(name, prefs, observer)` and `Init(name, prefs)`.
    ///
    /// # Panics
    ///
    /// Panics if `pref_name` is not registered in debug builds, as the C++
    /// `DCHECK` says.
    fn init(
        &self,
        pref_name: &str,
        prefs: &Rc<PrefService>,
        observer: Option<NamedObserver>,
        self_observer: Rc<dyn PrefObserver>,
    ) {
        *self.observer.borrow_mut() = observer;
        debug_assert!(
            self.pref_name.borrow().is_empty(),
            "Init is only called once"
        );
        *self.prefs.borrow_mut() = Some(Rc::downgrade(prefs));
        *self.pref_name.borrow_mut() = pref_name.to_string();
        debug_assert!(
            prefs.find_preference(pref_name).is_some(),
            "{pref_name} not registered."
        );
        prefs.add_pref_observer(pref_name, self_observer);
    }

    /// `PrefMemberBase::Destroy`: stops observing the preference.
    fn destroy(&self, self_observer: &Rc<dyn PrefObserver>) {
        let pref_name = self.pref_name.borrow().clone();
        if let Some(prefs) = self.prefs() {
            if !pref_name.is_empty() {
                prefs.remove_pref_observer(&pref_name, self_observer);
            }
        }
        *self.prefs.borrow_mut() = None;
    }

    /// `PrefMemberBase::VerifyValuePrefName`.
    fn verify_value_pref_name(&self) {
        debug_assert!(!self.pref_name.borrow().is_empty());
    }

    /// `PrefMemberBase::UpdateValueFromPref`: copies the preference into the
    /// internal state, and then calls `after`, if there is one.
    fn update_value_from_pref(&self, after: Option<Box<dyn FnOnce()>>) {
        self.verify_value_pref_name();
        let pref_name = self.pref_name.borrow().clone();
        let Some(prefs) = self.prefs() else {
            debug_assert!(false, "a member needs its service");
            return;
        };
        let Some(pref) = prefs.find_preference(&pref_name) else {
            debug_assert!(false, "{pref_name} is not registered");
            return;
        };
        let internal = self.internal();
        internal.update_value(
            &pref.get_value(),
            pref.is_managed(),
            pref.is_user_modifiable(),
            pref.is_default_value(),
        );
        if let Some(after) = after {
            after();
        }
    }

    /// `PrefMemberBase::internal()`, created when first needed.
    fn internal(&self) -> Rc<Internal<T>> {
        if let Some(internal) = self.internal.borrow().as_ref() {
            return internal.clone();
        }
        let internal = Rc::new(Internal::new());
        *self.internal.borrow_mut() = Some(internal.clone());
        internal
    }

    /// `PrefMemberBase::VerifyPref`: makes sure the internal state exists and
    /// is up to date with the preference.
    fn verify_pref(&self) {
        self.verify_value_pref_name();
        if self.internal.borrow().is_none() {
            self.update_value_from_pref(None);
        }
    }
}

impl<T: PrefMemberValue> PrefObserver for MemberCore<T> {
    /// `PrefMemberBase::OnServiceDestroyed`: stops observing. The service
    /// removes the observer itself, so nothing is removed here.
    fn on_service_destroyed(&self, _service: &dyn std::any::Any) {
        *self.prefs.borrow_mut() = None;
    }

    /// `PrefMemberBase::OnPreferenceChanged`: updates the copy, and calls the
    /// observer unless the change was made by this member.
    fn on_preference_changed(&self, _service: &dyn std::any::Any, pref_name: &str) {
        self.verify_value_pref_name();
        let observer = self.observer.borrow().clone();
        let after: Option<Box<dyn FnOnce()>> = match observer {
            Some(observer) if !self.setting_value.get() => {
                let name = copy_string_view(pref_name);
                Some(Box::new(move || observer(&name)))
            }
            _ => None,
        };
        self.update_value_from_pref(after);
    }
}

/// `PrefMember<ValueType>`: a copy of a preference, kept up to date.
pub struct PrefMember<T: PrefMemberValue> {
    core: Rc<MemberCore<T>>,
}

impl<T: PrefMemberValue> Default for PrefMember<T> {
    /// `PrefMember::PrefMember()`.
    fn default() -> Self {
        Self {
            core: MemberCore::new(),
        }
    }
}

impl<T: PrefMemberValue> Drop for PrefMember<T> {
    /// `PrefMemberBase::~PrefMemberBase`: calls `Destroy`.
    fn drop(&mut self) {
        self.destroy();
    }
}

impl<T: PrefMemberValue> PrefMember<T> {
    fn self_observer(&self) -> Rc<dyn PrefObserver> {
        self.core.clone()
    }

    /// `PrefMember::Init(name, prefs, NamedChangeCallback)`: `observer` is
    /// called with the name when the preference changes.
    pub fn init(&self, pref_name: &str, prefs: &Rc<PrefService>, observer: Option<NamedObserver>) {
        self.core
            .init(pref_name, prefs, observer, self.self_observer());
    }

    /// `PrefMember::Init(name, prefs, RepeatingClosure)`: `observer` is called
    /// when the preference changes.
    pub fn init_closure(
        &self,
        pref_name: &str,
        prefs: &Rc<PrefService>,
        observer: Option<Rc<dyn Fn()>>,
    ) {
        let named: Option<NamedObserver> =
            observer.map(|observer| -> Rc<dyn Fn(&str)> { Rc::new(move |_: &str| observer()) });
        self.init(pref_name, prefs, named);
    }

    /// `PrefMember::Destroy`.
    pub fn destroy(&self) {
        self.core.destroy(&self.self_observer());
    }

    /// `PrefMember::IsManaged`.
    pub fn is_managed(&self) -> bool {
        self.core.verify_pref();
        self.core.internal().is_managed.get()
    }

    /// `PrefMember::IsUserModifiable`.
    pub fn is_user_modifiable(&self) -> bool {
        self.core.verify_pref();
        self.core.internal().is_user_modifiable.get()
    }

    /// `PrefMember::IsDefaultValue`.
    pub fn is_default_value(&self) -> bool {
        self.core.verify_pref();
        self.core.internal().is_default_value.get()
    }

    /// `PrefMember::GetValue`, and `operator*`.
    pub fn get_value(&self) -> T {
        self.core.verify_pref();
        self.core.internal().value.borrow().clone()
    }

    /// `PrefMember::SetValue`: stores `value` in the preference. The observer
    /// is not called for this change.
    pub fn set_value(&self, value: &T) {
        self.core.verify_value_pref_name();
        self.core.setting_value.set(true);
        if let Some(prefs) = self.core.prefs() {
            let name = self.core.pref_name.borrow().clone();
            T::update_pref(&prefs, &name, value);
        }
        self.core.setting_value.set(false);
    }

    /// `PrefMember::GetPrefName`.
    pub fn get_pref_name(&self) -> String {
        self.core.pref_name.borrow().clone()
    }

    /// `PrefMemberBase::prefs`: the service, if it is still alive.
    pub fn prefs(&self) -> Option<Rc<PrefService>> {
        self.core.prefs()
    }
}

/// `BooleanPrefMember`.
pub type BooleanPrefMember = PrefMember<bool>;
/// `IntegerPrefMember`.
pub type IntegerPrefMember = PrefMember<i32>;
/// `DoublePrefMember`.
pub type DoublePrefMember = PrefMember<f64>;
/// `StringPrefMember`.
pub type StringPrefMember = PrefMember<String>;
/// `FilePathPrefMember`.
pub type FilePathPrefMember = PrefMember<PathBuf>;
/// `StringListPrefMember`.
pub type StringListPrefMember = PrefMember<Vec<String>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_string_update_needs_a_list_of_strings() {
        let list = Value::List(vec![Value::String("a".into()), Value::String("b".into())]);
        assert_eq!(
            Some(vec!["a".to_string(), "b".to_string()]),
            pref_member_vector_string_update(&list)
        );
        let mixed = Value::List(vec![Value::String("a".into()), Value::Int(1)]);
        assert_eq!(None, pref_member_vector_string_update(&mixed));
        assert_eq!(
            None,
            pref_member_vector_string_update(&Value::String("a".into()))
        );
    }

    #[test]
    fn copy_string_view_copies_the_contents() {
        assert_eq!("pref".to_string(), copy_string_view("pref"));
    }

    #[test]
    fn double_member_reads_ints_too() {
        assert_eq!(Some(2.0), f64::from_value(&Value::Int(2)));
        assert_eq!(None, f64::from_value(&Value::String("2".into())));
    }

    #[test]
    fn bool_member_rejects_other_types() {
        assert_eq!(Some(true), bool::from_value(&Value::Bool(true)));
        assert_eq!(None, bool::from_value(&Value::Int(1)));
    }
}
