// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/service_context_ref.h.

/// The older name of ServiceKeepaliveRef.
pub use crate::service_keepalive::ServiceKeepaliveRef as ServiceContextRef;
