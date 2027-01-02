// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/fuchsia_component_support/annotations_manager.{h,cc}`.
//!
//! The C++ uses the FIDL types of `fuchsia.element`, a `fidl::BindingSet` and
//! a VMO for large values. None of these is in the crate. The types are
//! plain Rust types here. A value of at most 128 bytes that is UTF-8 is text,
//! and any other value is kept as its bytes, which is what the VMO holds. The
//! `AnnotationController` is a client handle, and its bindings are
//! `Rc<RefCell<..>>` values that the manager keeps. The calls run at once, so
//! the `RunLoop` of the C++ tests is not needed.

use std::cell::Cell;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

/// `fuchsia::element::AnnotationKey`. The derived order compares the namespace
/// first, then the value, as `AnnotationKeyCompare` does.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct AnnotationKey {
    pub namespace: String,
    pub value: String,
}

/// `fuchsia::element::AnnotationValue`: text, or the bytes of a buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnnotationValue {
    Text(String),
    Buffer(Vec<u8>),
}

/// `fuchsia::element::Annotation`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Annotation {
    pub key: AnnotationKey,
    pub value: AnnotationValue,
}

/// `fuchsia::element::UpdateAnnotationsError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateAnnotationsError {
    InvalidArgs,
}

/// The reason a binding is closed. The C++ passes `ZX_ERR_BAD_STATE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingCloseReason {
    BadState,
}

/// Longest text value kept as text. A longer value is kept as a buffer.
const ARBITRARY_TEXT_BUFFER_THRESHOLD: usize = 128;

/// `UpdateAnnotationsCallback`.
pub type UpdateAnnotationsCallback = Box<dyn FnOnce(Result<(), UpdateAnnotationsError>)>;
/// `GetAnnotationsCallback`.
pub type GetAnnotationsCallback = Box<dyn FnOnce(Vec<Annotation>)>;
/// `WatchAnnotationsCallback`.
pub type WatchAnnotationsCallback = Box<dyn FnOnce(Vec<Annotation>)>;

/// Constructs an Annotation with the specified `value` set, either directly as
/// `text`, or in a buffer, depending on its size. The value is bytes, as the C++
/// `std::string_view` is: a buffer keeps the bytes as they are. FIDL text is
/// UTF-8, so a short value that is not UTF-8 is kept in a buffer as well. The C++
/// keeps such a value as text, and FIDL rejects it when it encodes the message.
pub fn make_annotation(key: &str, value: impl AsRef<[u8]>) -> Annotation {
    let bytes = value.as_ref();
    let text = if bytes.len() <= ARBITRARY_TEXT_BUFFER_THRESHOLD {
        std::str::from_utf8(bytes).ok()
    } else {
        None
    };
    let value = match text {
        Some(text) => AnnotationValue::Text(text.to_owned()),
        None => AnnotationValue::Buffer(bytes.to_vec()),
    };
    Annotation {
        key: AnnotationKey {
            namespace: "global".to_owned(),
            value: key.to_owned(),
        },
        value,
    }
}

/// `MakeBoolAnnotation`: the text "true" or "false".
pub fn make_bool_annotation(key: &str, value: bool) -> Annotation {
    make_annotation(key, if value { "true" } else { "false" })
}

/// `MakeIntAnnotation`: the decimal text of `value`.
pub fn make_int_annotation(key: &str, value: i32) -> Annotation {
    make_annotation(key, value.to_string())
}

/// The state that the manager and its controllers share.
struct State {
    /// Holds all currently-active annotations.
    annotations: BTreeMap<AnnotationKey, AnnotationValue>,
    /// Bindings to active clients of this instance, with their ids.
    bindings: Vec<(u64, Rc<RefCell<ControllerImpl>>)>,
    next_binding_id: u64,
}

/// `AnnotationsManager::ControllerImpl`: one binding of an `AnnotationController`.
struct ControllerImpl {
    id: u64,
    manager: Weak<RefCell<State>>,
    /// Initially true so that the first call to WatchAnnotations() will return
    /// results immediately.
    have_changes: bool,
    on_annotations_changed: Option<WatchAnnotationsCallback>,
    /// Set when the binding is closed by the manager. The client end shares it,
    /// since the binding itself is gone after it is closed.
    close_reason: Rc<Cell<Option<BindingCloseReason>>>,
}

impl ControllerImpl {
    /// `WatchAnnotations`: the pending callback, or an immediate answer.
    fn watch(this: &Rc<RefCell<Self>>, callback: WatchAnnotationsCallback) {
        let mut imp = this.borrow_mut();
        if imp.have_changes {
            imp.have_changes = false;
            let manager = imp.manager.upgrade();
            drop(imp);
            if let Some(manager) = manager {
                callback(AnnotationsManager::from_state(manager).get_annotations());
            }
            return;
        }

        if imp.on_annotations_changed.is_some() {
            let id = imp.id;
            let manager = imp.manager.upgrade();
            imp.close_reason.set(Some(BindingCloseReason::BadState));
            drop(imp);
            if let Some(manager) = manager {
                AnnotationsManager::from_state(manager).close_binding(id);
            }
            // The new callback is dropped with the closed binding.
            drop(callback);
            return;
        }

        imp.on_annotations_changed = Some(callback);
    }

    /// `OnAnnotationsChanged`.
    fn on_annotations_changed(this: &Rc<RefCell<Self>>) {
        let pending = {
            let mut imp = this.borrow_mut();
            imp.have_changes = true;
            imp.on_annotations_changed.take()
        };
        if let Some(callback) = pending {
            Self::watch(this, callback);
        }
    }
}

/// Manages annotations associated with a session Element, or View.
pub struct AnnotationsManager {
    state: Rc<RefCell<State>>,
}

impl Default for AnnotationsManager {
    fn default() -> Self {
        Self::new()
    }
}

impl AnnotationsManager {
    pub fn new() -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                annotations: BTreeMap::new(),
                bindings: Vec::new(),
                next_binding_id: 0,
            })),
        }
    }

    fn from_state(state: Rc<RefCell<State>>) -> Self {
        Self { state }
    }

    /// Sets, updates, or deletes one or more Annotations.
    /// Returns false if the supplied inputs are invalid according to the
    /// `fuchsia.element.AnnotationController.UpdateAnnotations()` API
    /// specification, e.g. if `to_update` contains duplicate entries.
    pub fn update_annotations(
        &self,
        to_set: Vec<Annotation>,
        to_delete: Vec<AnnotationKey>,
    ) -> bool {
        let (ok, notify) = {
            let mut state = self.state.borrow_mut();
            let mut changed: BTreeSet<AnnotationKey> = BTreeSet::new();
            let mut ok = true;
            for key in to_delete {
                state.annotations.remove(&key);
                if !changed.insert(key) {
                    ok = false;
                    break;
                }
            }
            if ok {
                for annotation in to_set {
                    state
                        .annotations
                        .insert(annotation.key.clone(), annotation.value);
                    if !changed.insert(annotation.key) {
                        ok = false;
                        break;
                    }
                }
            }
            // A refused update does not tell the bindings.
            let notify = if ok && !changed.is_empty() {
                state
                    .bindings
                    .iter()
                    .map(|(_, binding)| Rc::clone(binding))
                    .collect()
            } else {
                Vec::new()
            };
            (ok, notify)
        };

        // The bindings are told after the state is released, since a callback may
        // call back into the manager.
        for binding in notify {
            ControllerImpl::on_annotations_changed(&binding);
        }

        ok
    }

    /// Returns a copy of the current set of Annotations.
    pub fn get_annotations(&self) -> Vec<Annotation> {
        self.state
            .borrow()
            .annotations
            .iter()
            .map(|(key, value)| Annotation {
                key: key.clone(),
                value: value.clone(),
            })
            .collect()
    }

    /// Connects a new `AnnotationController` client to this manager, and
    /// returns the client end.
    pub fn connect(&self) -> AnnotationControllerClient {
        let mut state = self.state.borrow_mut();
        let id = state.next_binding_id;
        state.next_binding_id += 1;
        let close_reason = Rc::new(Cell::new(None));
        let binding = Rc::new(RefCell::new(ControllerImpl {
            id,
            manager: Rc::downgrade(&self.state),
            have_changes: true,
            on_annotations_changed: None,
            close_reason: Rc::clone(&close_reason),
        }));
        let client = AnnotationControllerClient {
            binding: Rc::downgrade(&binding),
            close_reason: Rc::clone(&close_reason),
        };
        state.bindings.push((id, binding));
        client
    }

    /// Removes the binding `id`. The binding's client sees the close reason.
    fn close_binding(&self, id: u64) {
        let mut state = self.state.borrow_mut();
        let Some(position) = state
            .bindings
            .iter()
            .position(|(binding_id, _)| *binding_id == id)
        else {
            return;
        };
        let (_, binding) = state.bindings.remove(position);
        drop(state);
        drop(binding);
    }
}

/// The client end of one `AnnotationController` binding. After the manager
/// closes the binding, the calls do nothing, and the callbacks are dropped
/// without running, as in FIDL.
pub struct AnnotationControllerClient {
    binding: Weak<RefCell<ControllerImpl>>,
    close_reason: Rc<Cell<Option<BindingCloseReason>>>,
}

impl AnnotationControllerClient {
    /// `UpdateAnnotations`: the callback gets `Err(InvalidArgs)` when the
    /// manager refuses the inputs.
    pub fn update_annotations(
        &self,
        annotations_to_set: Vec<Annotation>,
        annotations_to_delete: Vec<AnnotationKey>,
        callback: UpdateAnnotationsCallback,
    ) {
        let Some(binding) = self.binding.upgrade() else {
            drop(callback);
            return;
        };
        let manager = binding.borrow().manager.upgrade();
        drop(binding);
        let Some(manager) = manager else {
            drop(callback);
            return;
        };
        if AnnotationsManager::from_state(manager)
            .update_annotations(annotations_to_set, annotations_to_delete)
        {
            callback(Ok(()));
        } else {
            callback(Err(UpdateAnnotationsError::InvalidArgs));
        }
    }

    /// `GetAnnotations`.
    pub fn get_annotations(&self, callback: GetAnnotationsCallback) {
        let Some(binding) = self.binding.upgrade() else {
            drop(callback);
            return;
        };
        let manager = binding.borrow().manager.upgrade();
        drop(binding);
        match manager {
            Some(manager) => callback(AnnotationsManager::from_state(manager).get_annotations()),
            None => drop(callback),
        }
    }

    /// `WatchAnnotations`: a hanging get. The callback runs at once if there
    /// are changes since the last answer, and otherwise when the annotations
    /// change. A second watch while one is pending closes the binding.
    pub fn watch_annotations(&self, callback: WatchAnnotationsCallback) {
        let Some(binding) = self.binding.upgrade() else {
            drop(callback);
            return;
        };
        ControllerImpl::watch(&binding, callback);
    }

    /// The reason the manager closed this binding, if it did.
    pub fn close_reason(&self) -> Option<BindingCloseReason> {
        self.close_reason.get()
    }
}

#[cfg(test)]
mod tests;
