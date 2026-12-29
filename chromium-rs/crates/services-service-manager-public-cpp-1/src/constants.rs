// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/constants.{h,cc}.

use crate::stand_ins::SYSTEM_INSTANCE_GROUP_TOKEN;
use chromium_mojom::mojo::public::mojom::base::token::Token;

/// The instance group of the system services.
pub const SYSTEM_INSTANCE_GROUP: Token = SYSTEM_INSTANCE_GROUP_TOKEN;
