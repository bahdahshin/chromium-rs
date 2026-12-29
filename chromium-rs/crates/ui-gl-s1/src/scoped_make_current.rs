// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/scoped_make_current.h` and `.cc`: makes a context current with a
//! surface, and restores the previous one when it goes out of scope.

use std::rc::Rc;

use crate::gl_context::{get_current_surface, GlContext, GlSurface};

/// Makes a context current with a surface. If that fails,
/// [`ScopedMakeCurrent::is_context_current`] returns `false`. When it goes out
/// of scope, it restores the previous context and surface. If there was no
/// previous context, it releases the context.
///
/// C++ asserts that restoring succeeds. Here a restore with no previous surface
/// does nothing, since there is no surface to make current.
pub struct ScopedMakeCurrent {
    previous_context: Option<Rc<GlContext>>,
    previous_surface: Option<Rc<dyn GlSurface>>,
    context: Rc<GlContext>,
    surface: Rc<dyn GlSurface>,
    is_context_current: bool,
}

impl ScopedMakeCurrent {
    /// Makes `context` current with `surface`. The previous context and surface
    /// are kept, to restore them later.
    pub fn new(context: Rc<GlContext>, surface: Rc<dyn GlSurface>) -> Self {
        let previous_context = GlContext::get_current();
        let previous_surface = get_current_surface();
        let is_context_current = context.make_current(&surface);
        Self {
            previous_context,
            previous_surface,
            context,
            surface,
            is_context_current,
        }
    }

    /// Returns whether the context is current.
    pub fn is_context_current(&self) -> bool {
        self.is_context_current
    }
}

impl Drop for ScopedMakeCurrent {
    fn drop(&mut self) {
        match (&self.previous_context, &self.previous_surface) {
            (Some(previous_context), Some(previous_surface)) => {
                previous_context.make_current(previous_surface);
            }
            (Some(_), None) => {}
            (None, _) => self.context.release_current(Some(&self.surface)),
        }
    }
}
