// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The class `cablev2::FidoTunnelDevice` of
//! `device/fido/cable/fido_tunnel_device.h`, as far as `fido_authenticator.h`
//! names it. The class is a `FidoDevice` whose methods are not in this slice.
//! `FidoAuthenticator::GetTunnelDevice` returns a reference to it, so only the
//! type is needed here.

/// `cablev2::FidoTunnelDevice`. Its methods are not ported in this crate.
pub trait FidoTunnelDevice {}
