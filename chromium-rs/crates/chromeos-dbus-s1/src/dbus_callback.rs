// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/dbus/common/dbus_callback.h`.
//!
//! The callbacks are boxed `FnOnce` values, as `base::OnceCallback` maps to in
//! `chromium-base`. A failed call passes `None` where C++ passes `nullopt`.

use dbus_s1::object_path::ObjectPath;

/// Callback to handle the response of a method with a result.
///
/// If the method returns several values, the result is a tuple. On error the
/// callback gets `None`.
pub type DBusMethodCallback<ResultType> = Box<dyn FnOnce(Option<ResultType>)>;

/// Callback to handle the response of a method without a result. The argument
/// is true if the method call completed successfully.
pub type VoidDBusMethodCallback = Box<dyn FnOnce(bool)>;

/// Callback for a method that returns an object path and has no call status.
pub type ObjectPathCallback = Box<dyn FnOnce(&ObjectPath)>;

/// Called when the service becomes available.
pub type WaitForServiceToBeAvailableCallback = Box<dyn FnOnce(bool)>;
