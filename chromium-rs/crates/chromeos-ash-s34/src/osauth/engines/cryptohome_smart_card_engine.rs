// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/impl/engines/cryptohome_smart_card_engine.{h,cc}`.
//!
//! The C++ `NOTIMPLEMENTED()` calls write a log line and go on. This port does
//! the same, which is to do nothing. The C++ `CHECK(CryptohomeCore::Get())` in
//! `CreateEngine` has no global to check here: the factory holds the core.

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s10::common_types::{AshAuthFactor, AuthHubMode, AuthPurpose};
use chromeos_ash_s12::auth_factor_engine_factory::AuthFactorEngineFactory;
use chromeos_ash_s13::auth_factor_engine::{AuthFactorEngine, FactorEngineObserver};
use chromeos_ash_s16::user_context::UserContext;
use chromeos_ash_s2::auth_factor::AuthFactorRef;
use chromeos_ash_s26::cryptohome_core::CryptohomeCore;
use chromeos_ash_s30::cryptohome_based_engine::{CryptohomeBasedEngine, LookUpFactor};

/// `CryptohomeSmartCardEngine::LookUpFactor`: the smart card factor of the
/// user's context, if the user has one.
struct SmartCardLookUp;

impl LookUpFactor for SmartCardLookUp {
    fn look_up_factor(&self, context: &UserContext) -> Option<AuthFactorRef> {
        context
            .get_auth_factors_data()
            .find_smart_card_factor()
            .map(|factor| factor.r#ref().clone())
    }
}

/// `ash::CryptohomeSmartCardEngine`.
pub struct CryptohomeSmartCardEngine<C: CryptohomeCore + 'static> {
    /// The base class.
    base: CryptohomeBasedEngine<C>,
}

impl<C: CryptohomeCore + 'static> CryptohomeSmartCardEngine<C> {
    /// `CryptohomeSmartCardEngine(core)`: `core` is the cryptohome core, which
    /// must outlive the engine.
    pub fn new(core: Rc<RefCell<C>>) -> Self {
        CryptohomeSmartCardEngine {
            base: CryptohomeBasedEngine::new(
                core,
                AshAuthFactor::SmartCard,
                Rc::new(SmartCardLookUp),
            ),
        }
    }

    /// `OnAuthAttempt`: not implemented in the C++ either (`NOTIMPLEMENTED`),
    /// and no caller binds it. It does nothing.
    pub fn on_auth_attempt(
        &self,
        _context: Option<Box<UserContext>>,
        _error: Option<chromeos_ash_s21::authentication_error::AuthenticationError>,
    ) {
    }

    /// `OnAuthFactorUpdate`: not implemented in the C++ either
    /// (`NOTIMPLEMENTED`). It does nothing.
    pub fn on_auth_factor_update(&self, _factor: AuthFactorRef) {}
}

impl<C: CryptohomeCore + 'static> AuthFactorEngine for CryptohomeSmartCardEngine<C> {
    fn get_factor(&self) -> AshAuthFactor {
        self.base.get_factor()
    }

    fn initialize_common(
        &mut self,
        callback: chromeos_ash_s13::auth_factor_engine::CommonInitCallback,
    ) {
        self.base.initialize_common(callback);
    }

    fn shutdown_common(
        &mut self,
        callback: chromeos_ash_s13::auth_factor_engine::ShutdownCallback,
    ) {
        self.base.shutdown_common(callback);
    }

    fn start_auth_flow(
        &mut self,
        account: &components_user_manager_s1::account_id::AccountId,
        purpose: AuthPurpose,
        observer: Rc<dyn FactorEngineObserver>,
    ) {
        self.base.start_auth_flow(account, purpose, observer);
    }

    fn update_observer(&mut self, observer: Rc<dyn FactorEngineObserver>) {
        self.base.update_observer(observer);
    }

    fn clean_up(&mut self, callback: chromeos_ash_s13::auth_factor_engine::CleanupCallback) {
        self.base.clean_up(callback);
    }

    fn stop_auth_flow(&mut self, callback: chromeos_ash_s13::auth_factor_engine::ShutdownCallback) {
        self.base.stop_auth_flow(callback);
    }

    fn store_authentication_context(&mut self) -> chromeos_ash_s10::common_types::AuthProofToken {
        self.base.store_authentication_context()
    }

    fn set_usage_allowed(&mut self, usage: chromeos_ash_s13::auth_factor_engine::UsageAllowed) {
        self.base.set_usage_allowed(usage);
    }

    /// `IsDisabledByPolicy`: always false for the smart card.
    fn is_disabled_by_policy(&mut self) -> bool {
        false
    }

    /// `IsLockedOut`: always false for the smart card.
    fn is_locked_out(&mut self) -> bool {
        false
    }

    /// `IsFactorSpecificRestricted`: always false for the smart card.
    fn is_factor_specific_restricted(&mut self) -> bool {
        false
    }
}

/// `ash::CryptohomeSmartCardEngineFactory`.
pub struct CryptohomeSmartCardEngineFactory<C: CryptohomeCore + 'static> {
    /// The cryptohome core that the engines it creates use. The C++ reads it
    /// from `CryptohomeCore::Get()`.
    core: Rc<RefCell<C>>,
}

impl<C: CryptohomeCore + 'static> CryptohomeSmartCardEngineFactory<C> {
    /// `CryptohomeSmartCardEngineFactory()`. The C++ `CHECK`s the global core
    /// when an engine is created; here the core is passed in, so that check
    /// cannot fail.
    pub fn new(core: Rc<RefCell<C>>) -> Self {
        Self { core }
    }
}

impl<C: CryptohomeCore + 'static> AuthFactorEngineFactory for CryptohomeSmartCardEngineFactory<C> {
    type Engine = dyn AuthFactorEngine;

    /// `GetFactor()`: always the smart card.
    fn get_factor(&self) -> AshAuthFactor {
        AshAuthFactor::SmartCard
    }

    /// `CreateEngine(mode)`: a new engine. The C++ ignores `mode`, so this does too.
    fn create_engine(&self, _mode: AuthHubMode) -> Option<Box<dyn AuthFactorEngine>> {
        Some(Box::new(CryptohomeSmartCardEngine::new(Rc::clone(
            &self.core,
        ))))
    }
}
