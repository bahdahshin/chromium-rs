// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_education/common/feature_promo/feature_promo_precondition.h`
//! and `feature_promo_precondition.cc`.
//!
//! A [`FeaturePromoPrecondition`] says whether a promo is allowed. A
//! [`FeaturePromoPreconditionList`] checks several of them in order. Each
//! precondition can keep cached data in typed data collections, which later
//! preconditions of the same list can read.
//!
//! ## Differences from the C++
//!
//! - The C++ base class `FeaturePromoPreconditionBase` is the struct
//!   [`FeaturePromoPreconditionBase`], which the concrete preconditions hold.
//!   Its methods are inherent methods, and the concrete types forward the
//!   trait methods to it.
//! - The C++ variadic `InitCache` is [`FeaturePromoPreconditionBase::init_cache`],
//!   one call for each identifier. Each cached value starts as `T::default()`.
//! - The identifier macros of the header are replaced by
//!   `ui_base_s3::unique_identifier_value!` with [`PreconditionIdentifier`] as
//!   the type.
//! - The `CHECK(!callback.is_null())` calls are not needed, because a Rust
//!   closure cannot be null.
//! - [`ForwardingFeaturePromoPrecondition`] holds its source as a shared
//!   reference that [`ForwardingFeaturePromoPrecondition::invalidate`] clears.
//!   The C++ `raw_ptr` is not needed.

use std::cell::{Cell, RefMut};
use std::fmt;

use components_user_education_s1::feature_promo_result::{Failure, FeaturePromoResult};

use crate::typed_data::UntypedIdentifier;
use crate::typed_data_collection::{OwnedTypedDataCollection, UnownedTypedDataCollection};
use ui_base_s3::typed_identifier::TypedIdentifier;

ui_base_s3::unique_identifier_type!(
    /// `FeaturePromoPrecondition::PreconditionIdentifier`: identifies a kind of
    /// precondition.
    pub PreconditionIdentifier
);

/// `FeaturePromoPrecondition::CachedDataIdentifier`: the identifier of cached
/// data.
pub type CachedDataIdentifier = UntypedIdentifier;

/// Represents a single precondition for promos. Concrete preconditions implement
/// this trait.
pub trait FeaturePromoPrecondition {
    /// Returns a unique identifier for different types of preconditions.
    fn get_identifier(&self) -> PreconditionIdentifier;

    /// Gets a description of the precondition.
    fn get_description(&self) -> &str;

    /// Gets whether the precondition is met and promos are allowed. If not,
    /// returns the relevant failure.
    ///
    /// When preconditions are checked together, `data` holds all the information
    /// that earlier preconditions computed. A precondition cannot read data that
    /// a later precondition computes.
    fn check_precondition(&self, data: &mut UnownedTypedDataCollection) -> FeaturePromoResult;

    /// Extracts the cached data of this precondition into `to_add_to`. Later calls
    /// to this object may fail. The cached data reflects the most recent call of
    /// [`FeaturePromoPrecondition::check_precondition`], so that should be called
    /// first.
    fn extract_cached_data(&mut self, _to_add_to: &mut OwnedTypedDataCollection) {}
}

/// Same as [`FeaturePromoPrecondition`], but stores the identifier and the
/// description, and optional cached data.
pub struct FeaturePromoPreconditionBase {
    identifier: PreconditionIdentifier,
    description: String,
    // Mutable in the C++, so that data can be cached while it is retrieved. Here
    // it is only read through `&self`, and its entries use interior mutability.
    data: OwnedTypedDataCollection,
}

impl FeaturePromoPreconditionBase {
    /// `FeaturePromoPreconditionBase(identifier, description)`.
    pub fn new(identifier: PreconditionIdentifier, description: String) -> Self {
        Self {
            identifier,
            description,
            data: OwnedTypedDataCollection::new(),
        }
    }

    /// `GetIdentifier()`.
    pub fn get_identifier(&self) -> PreconditionIdentifier {
        self.identifier
    }

    /// `GetDescription()`.
    pub fn get_description(&self) -> &str {
        &self.description
    }

    /// `ExtractCachedData(to_add_to)`: moves the cached data to `to_add_to`.
    pub fn extract_cached_data(&mut self, to_add_to: &mut OwnedTypedDataCollection) {
        to_add_to.append(std::mem::take(&mut self.data));
    }

    /// `InitCache(id...)`: creates the cached data for `id`, starting from
    /// `T::default()`. Call this for each identifier, or use
    /// [`Self::init_cached_data`] for a given value.
    ///
    /// # Panics
    ///
    /// Panics if `id` is already in the cache.
    pub fn init_cache<T: Default + 'static>(
        &mut self,
        id: TypedIdentifier<CachedDataIdentifier, T>,
    ) {
        self.data.emplace(id, T::default());
    }

    /// `InitCachedData(id, args...)`: creates the cached data for `id` with
    /// `value`.
    ///
    /// # Panics
    ///
    /// Panics if `id` is already in the cache.
    pub fn init_cached_data<T: 'static>(
        &mut self,
        id: TypedIdentifier<CachedDataIdentifier, T>,
        value: T,
    ) {
        self.data.emplace(id, value);
    }

    /// `GetCachedDataForComputation(data, id)`: the cached value for `id`, which
    /// must have been set up by [`Self::init_cache`] or
    /// [`Self::init_cached_data`]. The value is also made available to the later
    /// preconditions of the list through `data`.
    ///
    /// # Panics
    ///
    /// Panics if the cached data for `id` is not present, for example after
    /// [`Self::extract_cached_data`].
    pub fn get_cached_data_for_computation<'d, T: 'static>(
        &self,
        data: &'d mut UnownedTypedDataCollection,
        id: TypedIdentifier<CachedDataIdentifier, T>,
    ) -> RefMut<'d, T> {
        data.add_from(id.identifier(), &self.data);
        data.index_mut(id)
    }
}

/// Represents a precondition whose allowed state is updated as it changes.
pub struct CachingFeaturePromoPrecondition {
    base: FeaturePromoPreconditionBase,
    check_result: FeaturePromoResult,
}

impl CachingFeaturePromoPrecondition {
    /// `CachingFeaturePromoPrecondition(identifier, description, initial_state)`.
    pub fn new(
        identifier: PreconditionIdentifier,
        description: String,
        initial_state: FeaturePromoResult,
    ) -> Self {
        Self {
            base: FeaturePromoPreconditionBase::new(identifier, description),
            check_result: initial_state,
        }
    }

    /// `set_check_result_for_testing(check_result)`.
    pub fn set_check_result_for_testing(&mut self, check_result: FeaturePromoResult) {
        self.set_check_result(check_result);
    }

    /// `set_check_result(check_result)`: called by the code that owns the
    /// precondition, to update the allowed state.
    pub fn set_check_result(&mut self, check_result: FeaturePromoResult) {
        self.check_result = check_result;
    }

    /// The cached data of the base precondition.
    pub fn base(&self) -> &FeaturePromoPreconditionBase {
        &self.base
    }

    /// The cached data of the base precondition, for setting up the cache.
    pub fn base_mut(&mut self) -> &mut FeaturePromoPreconditionBase {
        &mut self.base
    }
}

impl FeaturePromoPrecondition for CachingFeaturePromoPrecondition {
    fn get_identifier(&self) -> PreconditionIdentifier {
        self.base.get_identifier()
    }

    fn get_description(&self) -> &str {
        self.base.get_description()
    }

    fn check_precondition(&self, _data: &mut UnownedTypedDataCollection) -> FeaturePromoResult {
        self.check_result
    }

    fn extract_cached_data(&mut self, to_add_to: &mut OwnedTypedDataCollection) {
        self.base.extract_cached_data(to_add_to);
    }
}

/// `CallbackFeaturePromoPrecondition::SimpleCallback`: the allowed state, without
/// data.
pub type SimpleCallback = Box<dyn Fn() -> FeaturePromoResult>;

/// `CallbackFeaturePromoPrecondition::CallbackWithData`: the allowed state, with
/// the data of the earlier preconditions.
pub type CallbackWithData = Box<dyn Fn(&mut UnownedTypedDataCollection) -> FeaturePromoResult>;

/// Represents a precondition that forwards its allowed state from another source
/// of truth, by a callback.
pub struct CallbackFeaturePromoPrecondition {
    base: FeaturePromoPreconditionBase,
    check_result_callback: CallbackWithData,
}

impl CallbackFeaturePromoPrecondition {
    /// `CallbackFeaturePromoPrecondition(identifier, description, SimpleCallback)`.
    pub fn new(
        identifier: PreconditionIdentifier,
        description: String,
        check_result_callback: SimpleCallback,
    ) -> Self {
        Self::new_with_data(
            identifier,
            description,
            Box::new(move |_data: &mut UnownedTypedDataCollection| check_result_callback()),
        )
    }

    /// `CallbackFeaturePromoPrecondition(identifier, description, CallbackWithData)`.
    pub fn new_with_data(
        identifier: PreconditionIdentifier,
        description: String,
        check_result_callback: CallbackWithData,
    ) -> Self {
        Self {
            base: FeaturePromoPreconditionBase::new(identifier, description),
            check_result_callback,
        }
    }
}

impl FeaturePromoPrecondition for CallbackFeaturePromoPrecondition {
    fn get_identifier(&self) -> PreconditionIdentifier {
        self.base.get_identifier()
    }

    fn get_description(&self) -> &str {
        self.base.get_description()
    }

    fn check_precondition(&self, data: &mut UnownedTypedDataCollection) -> FeaturePromoResult {
        (self.check_result_callback)(data)
    }

    fn extract_cached_data(&mut self, to_add_to: &mut OwnedTypedDataCollection) {
        self.base.extract_cached_data(to_add_to);
    }
}

/// Represents a precondition that forwards all of its information from another,
/// longer-lived, source precondition.
pub struct ForwardingFeaturePromoPrecondition<'a> {
    // The source precondition. If it is invalidated, this is cleared, and later
    // calls to `check_precondition` return an error.
    source: Cell<Option<&'a dyn FeaturePromoPrecondition>>,
    // Keeps the identifier even after `invalidate`.
    cached_identifier: PreconditionIdentifier,
    // Keeps the description even after `invalidate`.
    cached_description: String,
}

impl<'a> ForwardingFeaturePromoPrecondition<'a> {
    /// `ForwardingFeaturePromoPrecondition(source)`.
    pub fn new(source: &'a dyn FeaturePromoPrecondition) -> Self {
        Self {
            source: Cell::new(Some(source)),
            cached_identifier: source.get_identifier(),
            cached_description: source.get_description().to_string(),
        }
    }

    /// `Invalidate()`: clears the reference to the source, so that
    /// `check_precondition` returns an error from now on.
    pub fn invalidate(&self) {
        self.source.set(None);
    }
}

impl FeaturePromoPrecondition for ForwardingFeaturePromoPrecondition<'_> {
    fn get_identifier(&self) -> PreconditionIdentifier {
        match self.source.get() {
            Some(source) => source.get_identifier(),
            None => self.cached_identifier,
        }
    }

    fn get_description(&self) -> &str {
        match self.source.get() {
            Some(source) => source.get_description(),
            None => &self.cached_description,
        }
    }

    fn check_precondition(&self, data: &mut UnownedTypedDataCollection) -> FeaturePromoResult {
        match self.source.get() {
            Some(source) => source.check_precondition(data),
            None => FeaturePromoResult::from(Failure::Error),
        }
    }
}

/// Result of checking a [`FeaturePromoPreconditionList`].
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct CheckResult {
    // The result of the check; success if no precondition failed.
    result: FeaturePromoResult,
    // The precondition that failed, or a null identifier if none did.
    failed_precondition: PreconditionIdentifier,
}

impl CheckResult {
    /// `CheckResult(result, failed_precondition)`.
    pub fn new(result: FeaturePromoResult, failed_precondition: PreconditionIdentifier) -> Self {
        Self {
            result,
            failed_precondition,
        }
    }

    /// `result()`.
    pub fn result(&self) -> FeaturePromoResult {
        self.result
    }

    /// `failure()`: the failure of the first precondition that did not pass.
    pub fn failure(&self) -> Option<Failure> {
        self.result.failure()
    }

    /// `failed_precondition()`.
    pub fn failed_precondition(&self) -> PreconditionIdentifier {
        self.failed_precondition
    }

    /// `explicit operator bool()`: whether all the preconditions passed.
    pub fn is_success(&self) -> bool {
        self.result.is_success()
    }

    /// `operator!()`: whether a precondition failed.
    pub fn is_failure(&self) -> bool {
        !self.is_success()
    }
}

impl fmt::Debug for CheckResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CheckResult")
            .field("result", &self.result)
            .field("failed_precondition", &self.failed_precondition.get_name())
            .finish()
    }
}

/// An ordered list of preconditions, which are checked by
/// [`FeaturePromoPreconditionList::check_preconditions`]. The list owns the
/// preconditions.
///
/// Preconditions are created for each list. State that must last longer than a
/// list needs a forwarding or callback precondition.
#[derive(Default)]
pub struct FeaturePromoPreconditionList<'a> {
    preconditions: Vec<Box<dyn FeaturePromoPrecondition + 'a>>,
}

impl<'a> FeaturePromoPreconditionList<'a> {
    /// `FeaturePromoPreconditionList(preconditions...)`: an empty list, to which
    /// preconditions are added with [`Self::add_precondition`].
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddPrecondition(precondition)`.
    pub fn add_precondition(&mut self, precondition: Box<dyn FeaturePromoPrecondition + 'a>) {
        self.preconditions.push(precondition);
    }

    /// `AppendAll(other)`: appends the preconditions of `other` to this list.
    pub fn append_all(&mut self, other: FeaturePromoPreconditionList<'a>) {
        self.preconditions.extend(other.preconditions);
    }

    /// `CheckPreconditions(computed_data)`: checks all the preconditions, in order.
    /// Returns the result and the identifier of the first precondition that does
    /// not pass, or a success if all pass.
    pub fn check_preconditions(
        &self,
        computed_data: &mut UnownedTypedDataCollection,
    ) -> CheckResult {
        for precondition in &self.preconditions {
            let result = precondition.check_precondition(computed_data);
            if !result.is_success() {
                return CheckResult::new(result, precondition.get_identifier());
            }
        }
        CheckResult::new(
            FeaturePromoResult::success(),
            PreconditionIdentifier::default(),
        )
    }

    /// `ExtractCachedData(to_add_to)`: extracts the cached data of all the
    /// preconditions into `to_add_to`.
    pub fn extract_cached_data(&mut self, to_add_to: &mut OwnedTypedDataCollection) {
        for precondition in &mut self.preconditions {
            precondition.extract_cached_data(to_add_to);
        }
    }
}

#[cfg(test)]
#[path = "feature_promo_precondition_unittest.rs"]
mod unittest;
