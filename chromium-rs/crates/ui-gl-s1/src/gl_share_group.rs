// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_share_group.h` and `.cc`: a group of GL contexts that share an ID
//! namespace.
//!
//! C++ keeps raw pointers to the contexts, to avoid a reference cycle. Here the
//! group keeps weak pointers, and each context is known by a number that
//! [`GlContext`](crate::gl_context::GlContext) assigns. `GetContext` and
//! `SetSharedContext` take and return that number, instead of a pointer.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use crate::gl_context::GlContext;

/// A group of GL contexts that share an ID namespace.
#[derive(Debug, Default)]
pub struct GlShareGroup {
    contexts: BTreeMap<usize, Weak<GlContext>>,
    shared_context: Option<usize>,
}

impl GlShareGroup {
    /// The default constructor of the C++ class. It returns a shared pointer,
    /// because the group is reference counted in C++.
    pub fn new() -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self::default()))
    }

    /// Adds the context with `context_id`. Only the context constructor calls
    /// this.
    pub fn add_context(&mut self, context_id: usize, context: Weak<GlContext>) {
        self.contexts.insert(context_id, context);
    }

    /// Removes the context with `context_id`, and clears the shared context
    /// when it is that one. Only the context destructor calls this.
    pub fn remove_context(&mut self, context_id: usize) {
        self.contexts.remove(&context_id);
        if self.shared_context == Some(context_id) {
            self.shared_context = None;
        }
    }

    /// Returns the handle of any initialized context in the group, or `None`
    /// when there is none.
    pub fn get_handle(&self) -> Option<usize> {
        self.get_context().and_then(|context| context.get_handle())
    }

    /// Returns any initialized context in the group, or `None` when there is
    /// none. A context is initialized when it has a handle.
    pub fn get_context(&self) -> Option<Rc<GlContext>> {
        self.contexts
            .values()
            .filter_map(Weak::upgrade)
            .find(|context| context.get_handle().is_some())
    }

    /// Sets the shared context to the one with `context_id`. Used for context
    /// virtualization. C++ checks that the context is in the group. Here the
    /// check is left to the caller.
    pub fn set_shared_context(&mut self, context_id: usize) {
        self.shared_context = Some(context_id);
    }

    /// The number of the shared context, or `None` when there is none.
    pub fn shared_context(&self) -> Option<usize> {
        self.shared_context
    }

    /// The number of contexts in the group.
    pub fn len(&self) -> usize {
        self.contexts.len()
    }

    /// Returns `true` when the group has no contexts.
    pub fn is_empty(&self) -> bool {
        self.contexts.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_group_is_empty_and_has_no_shared_context() {
        let group = GlShareGroup::new();
        assert!(group.borrow().is_empty());
        assert_eq!(group.borrow().shared_context(), None);
        assert_eq!(group.borrow().get_handle(), None);
        assert!(group.borrow().get_context().is_none());
    }

    #[test]
    fn setting_a_shared_context_is_cleared_when_it_is_removed() {
        let mut group = GlShareGroup::default();
        group.set_shared_context(3);
        assert_eq!(group.shared_context(), Some(3));
        group.remove_context(3);
        assert_eq!(group.shared_context(), None);
    }
}
