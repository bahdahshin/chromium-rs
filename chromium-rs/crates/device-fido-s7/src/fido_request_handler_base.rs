// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `device/fido/fido_request_handler_base.h` that
//! `fido_authenticator.h` needs: `RecognizedCredential`, and the observer
//! that the PIN and user verification functions take.

/// `FidoRequestHandlerBase::RecognizedCredential`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecognizedCredential {
    /// `kUnknown`: whether there are credentials has not been determined.
    Unknown,
    HasRecognizedCredential,
    NoRecognizedCredential,
}

/// `FidoRequestHandlerBase::Observer`. The functions of `FidoAuthenticator`
/// only pass a pointer to the observer on. None of the observer's methods is
/// called by the functions of this slice, so the trait has none here; the
/// methods of the class are not ported in this crate.
pub trait Observer {}
