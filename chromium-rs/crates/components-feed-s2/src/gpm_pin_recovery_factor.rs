// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/trusted_vault/gpm_pin_recovery_factor.h` and
//! `gpm_pin_recovery_factor.cc`.
//!
//! The C++ class is an interface with only pure virtual methods, so it is the
//! trait [`GpmPinRecoveryFactor`]. The constructors and destructors of the
//! nested structs are Rust's own.

use crypto_s1::process_bound_string::ProcessBoundString;

/// `GpmPinRecoveryFactor::kMaxFailedAttempts`.
pub const MAX_FAILED_ATTEMPTS: i32 = 5;

/// `GpmPinRecoveryFactor::PinForm`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinForm {
    SixDigits,
    Arbitrary,
}

/// `GpmPinRecoveryFactor::HashedPin`. It owns the process-bound scrypt hash, so
/// it is not `Clone`, like the C++ type that is move-only.
#[derive(Debug)]
pub struct HashedPin {
    pub scrypt_hash: ProcessBoundString,
    pub hash_salt: Vec<u8>,
    pub hash_difficulty: i32,
    pub pin_form: PinForm,
}

impl HashedPin {
    /// `HashedPin::HashedPin(scrypt_hash, hash_salt, hash_difficulty, pin_form)`.
    pub fn new(
        scrypt_hash: ProcessBoundString,
        hash_salt: Vec<u8>,
        hash_difficulty: i32,
        pin_form: PinForm,
    ) -> HashedPin {
        HashedPin {
            scrypt_hash,
            hash_salt,
            hash_difficulty,
            pin_form,
        }
    }
}

/// `GpmPinRecoveryFactor::PinState`.
#[derive(Debug)]
pub struct PinState {
    pub hashed_pin: HashedPin,
    pub failed_attempts: i32,
}

impl PinState {
    /// `PinState(hashed_pin, failed_attempts = 0)`.
    pub fn new(hashed_pin: HashedPin, failed_attempts: i32) -> PinState {
        PinState {
            hashed_pin,
            failed_attempts,
        }
    }
}

/// `GpmPinRecoveryFactor::FetchPinStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchPinStatus {
    PinSet,
    NoPin,
    Error,
}

/// `GpmPinRecoveryFactor::FetchPinStateCallback`.
pub type FetchPinStateCallback = Box<dyn FnOnce(FetchPinStatus, Option<PinState>)>;

/// `GpmPinRecoveryFactor::UploadPinCallback`.
pub type UploadPinCallback = Box<dyn FnOnce(bool)>;

/// `GpmPinRecoveryFactor`: the PIN recovery factor of the GPM. The C++ class is
/// an interface, and the implementation is elsewhere.
pub trait GpmPinRecoveryFactor {
    /// `FetchPinState`.
    fn fetch_pin_state(&mut self, callback: FetchPinStateCallback);
    /// `UploadPin`.
    fn upload_pin(&mut self, hashed_pin: HashedPin, callback: UploadPinCallback);
    /// `RecordFailedAttempt`. Returns the number of failed attempts.
    fn record_failed_attempt(&mut self) -> i32;
    /// `ResetFailedAttempts`.
    fn reset_failed_attempts(&mut self);
}
