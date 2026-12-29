// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/renderer_factory_selector.h` and `.cc`.
//!
//! `RendererFactorySelector` holds the factories of the renderer types, and
//! chooses one of them. A base factory is used when no conditional factory
//! applies. A conditional factory applies when its callback returns true.
//!
//! The C++ holds `unique_ptr<RendererFactory>` of any type. Here the factories
//! are one type `F`. To mix types, use `Box<dyn RendererFactory<...>>` as `F`,
//! with the associated types fixed.

use crate::renderer::RendererType;
use std::collections::BTreeMap;

/// `ConditionalFactoryCB`: returns true when its factory should be used.
pub type ConditionalFactoryCb = Box<dyn Fn() -> bool>;

/// The C++ `RendererFactorySelector`.
pub struct RendererFactorySelector<F> {
    base_renderer_type: Option<RendererType>,
    // A map, to avoid duplicate entries for the same `RendererType`.
    conditional_factories: BTreeMap<RendererType, ConditionalFactoryCb>,
    factories: BTreeMap<RendererType, F>,
}

impl<F> Default for RendererFactorySelector<F> {
    fn default() -> Self {
        Self {
            base_renderer_type: None,
            conditional_factories: BTreeMap::new(),
            factories: BTreeMap::new(),
        }
    }
}

impl<F> RendererFactorySelector<F> {
    /// `RendererFactorySelector::AddBaseFactory`: adds the base factory, which is
    /// used when no signal selects another factory. At most one base factory is
    /// allowed.
    pub fn add_base_factory(&mut self, renderer_type: RendererType, factory: F) {
        debug_assert!(
            self.base_renderer_type.is_none(),
            "At most one base factory!"
        );
        self.add_factory(renderer_type, factory);
        self.set_base_renderer_type(renderer_type);
    }

    /// `RendererFactorySelector::AddConditionalFactory`: adds a factory that is
    /// used while `callback` returns true. At most one conditional factory is
    /// allowed for a given type.
    pub fn add_conditional_factory(
        &mut self,
        renderer_type: RendererType,
        factory: F,
        callback: ConditionalFactoryCb,
    ) {
        debug_assert!(
            !self.conditional_factories.contains_key(&renderer_type),
            "At most one conditional factory for a given type!"
        );
        self.conditional_factories.insert(renderer_type, callback);
        self.add_factory(renderer_type, factory);
    }

    /// `RendererFactorySelector::AddFactory`: adds a factory for a type. A
    /// factory of that type must not exist yet.
    pub fn add_factory(&mut self, renderer_type: RendererType, factory: F) {
        debug_assert!(
            !self.factories.contains_key(&renderer_type),
            "a factory of this type exists already"
        );
        self.factories.insert(renderer_type, factory);
    }

    /// `RendererFactorySelector::SetBaseRendererType`: sets the type of the base
    /// factory, which is returned when no signal selects another factory. A
    /// factory of `renderer_type` must have been added.
    pub fn set_base_renderer_type(&mut self, renderer_type: RendererType) {
        debug_assert!(
            self.factories.contains_key(&renderer_type),
            "no factory of this type"
        );
        self.base_renderer_type = Some(renderer_type);
    }

    /// `RendererFactorySelector::GetCurrentRendererType`: the type of the
    /// renderer that `get_current_factory` would return.
    ///
    /// Returns `None` when `set_base_renderer_type` has not been called. The C++
    /// `value()` of the base type fails a `CHECK` there.
    pub fn get_current_renderer_type(&self) -> Option<RendererType> {
        for (renderer_type, callback) in &self.conditional_factories {
            if callback() {
                return Some(*renderer_type);
            }
        }
        self.base_renderer_type
    }

    /// `RendererFactorySelector::GetCurrentFactory`: the factory of the current
    /// type. Returns `None` if there is no base type, or if no factory of the
    /// current type was added.
    pub fn get_current_factory(&mut self) -> Option<&mut F> {
        let current_renderer_type = self.get_current_renderer_type()?;
        self.factories.get_mut(&current_renderer_type)
    }
}

#[cfg(test)]
#[path = "renderer_factory_selector_tests.rs"]
mod tests;
