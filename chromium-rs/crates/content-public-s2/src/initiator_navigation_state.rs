// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/initiator_navigation_state.h`.
//!
//! The C++ class is an abstract, reference-counted base class with no
//! members. Its subclasses are in the embedder, so here it is a marker trait.
//! Holders use `Rc<dyn InitiatorNavigationState>`, which replaces
//! `scoped_refptr`.

/// `content::InitiatorNavigationState`: state of the page that started a
/// navigation. Implementations are provided by the embedder.
pub trait InitiatorNavigationState {}
