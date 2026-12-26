// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/`: the names and GVariant types
//! of the D-Bus interfaces, from the generated headers. The headers have no
//! functions, so each one is a module of constants, described in its own file.

pub mod org_freedesktop_login1_manager;
pub mod org_freedesktop_login1_session;
pub mod org_freedesktop_portal_request;
