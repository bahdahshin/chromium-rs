// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/public/auth_parts.h`.
//!
//! `AuthParts` is an interface: the C++ class has only pure virtual methods.
//! Its implementation, `AuthPartsImpl`, is in `osauth/impl/auth_parts_impl.cc`,
//! which is in no slice. The static functions `Create` and `Get` are defined in
//! that file too, so they are not here.
//!
//! The objects that the interface returns are the classes `AuthSessionStorage`,
//! `AuthHub`, `CryptohomeCore`, `AuthPolicyConnector`, `AuthSurfaceRegistry`,
//! `LegacyAuthSurfaceRegistry` and `AuthFactorEngineFactory`. None of them has
//! a crate in this workspace that the interface needs, and the interface does
//! not call any of them. So each one is an associated type. `AuthFactorEngineFactory`
//! is an associated type too, since its trait is in `chromeos-ash-s12`, which
//! depends on this crate.
//!
//! `Create` and `Get` are not here. They are defined in
//! `osauth/impl/auth_parts_impl.cc`, which makes the implementation class and
//! keeps the global instance. Both are `missing` in `PORTED.tsv`.

/// `AuthParts`: the central repository for the objects of the OS authentication.
pub trait AuthParts {
    /// `AuthSessionStorage`.
    type AuthSessionStorage: ?Sized;
    /// `AuthHub`.
    type AuthHub: ?Sized;
    /// `CryptohomeCore`.
    type CryptohomeCore: ?Sized;
    /// `AuthPolicyConnector`.
    type AuthPolicyConnector: ?Sized;
    /// `LegacyAuthSurfaceRegistry`.
    type LegacyAuthSurfaceRegistry: ?Sized;
    /// `AuthSurfaceRegistry`.
    type AuthSurfaceRegistry: ?Sized;
    /// `AuthFactorEngineFactory`, as the type of the objects that
    /// [`AuthParts::register_engine_factory`] takes.
    type AuthFactorEngineFactory: ?Sized;

    /// `GetAuthSessionStorage()`.
    fn get_auth_session_storage(&mut self) -> &mut Self::AuthSessionStorage;

    /// `GetAuthHub()`.
    fn get_auth_hub(&mut self) -> &mut Self::AuthHub;

    /// `GetCryptohomeCore()`.
    fn get_cryptohome_core(&mut self) -> &mut Self::CryptohomeCore;

    /// `GetAuthPolicyConnector()`. The C++ returns a pointer that may be null,
    /// so the port returns an `Option`.
    fn get_auth_policy_connector(&mut self) -> Option<&mut Self::AuthPolicyConnector>;

    /// `GetLegacyAuthSurfaceRegistry()`.
    fn get_legacy_auth_surface_registry(&mut self) -> &mut Self::LegacyAuthSurfaceRegistry;

    /// `GetAuthSurfaceRegistry()`.
    fn get_auth_surface_registry(&mut self) -> &mut Self::AuthSurfaceRegistry;

    /// `RegisterEngineFactory(std::unique_ptr<AuthFactorEngineFactory>)`.
    fn register_engine_factory(&mut self, factory: Box<Self::AuthFactorEngineFactory>);

    /// `RegisterEarlyLoginAuthPolicyConnector(std::unique_ptr<AuthPolicyConnector>)`.
    fn register_early_login_auth_policy_connector(
        &mut self,
        connector: Box<Self::AuthPolicyConnector>,
    );

    /// `ReleaseEarlyLoginAuthPolicyConnector()`.
    fn release_early_login_auth_policy_connector(&mut self);

    /// `SetProfilePrefsAuthPolicyConnector(AuthPolicyConnector*)`. The C++
    /// keeps a raw pointer that the caller owns. The port passes a borrow for
    /// the call, so an implementation must not keep it: it needs to keep only
    /// what it reads from it.
    fn set_profile_prefs_auth_policy_connector(
        &mut self,
        connector: Option<&Self::AuthPolicyConnector>,
    );

    /// `GetEngineFactories()`: the registered engine factories, in order.
    fn get_engine_factories(&self) -> &[Box<Self::AuthFactorEngineFactory>];

    /// `Shutdown()`.
    fn shutdown(&mut self);
}
