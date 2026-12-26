// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/portal_utils.h` and `.cc`.

use chromium_base::token::{Random, SystemRandom};
use remoting_base_s1::from_here;
use remoting_base_s1::loggable::Loggable;
use remoting_host_s4::linux::gvariant_ref::{Boxed, FromGVariant, GVariantRef, ObjectPath};

use crate::linux::gdbus_connection_ref::GDBusConnectionRef;

/// `kPortalBusName`.
pub const K_PORTAL_BUS_NAME: &str = "org.freedesktop.portal.Desktop";

/// `kPortalObjectPath`. Kept as text: it is a valid object path, and the
/// callers join it into longer paths.
pub const K_PORTAL_OBJECT_PATH: &str = "/org/freedesktop/portal/desktop";

/// `kPortalApplicationId`.
pub const K_PORTAL_APPLICATION_ID: &str = "com.google.ChromeRemoteDesktop";

/// Generates a random token in the form `${prefix}_${random_number}`.
///
/// The number is in `[0, G_MAXINT)`, as `g_random_int_range(0, G_MAXINT)` gives.
pub fn generate_portal_token(prefix: &str) -> String {
    let random_number = SystemRandom.int_in(0, i32::MAX - 1);
    format!("{prefix}_{random_number}")
}

/// Returns a handle object path in the form of
/// `${kPortalObjectPath}/${object_type}/${sender}/${token}`, or an error if
/// the path is not valid.
///
/// `object_type` should be either "request" or "session".
pub fn get_portal_handle(
    connection: GDBusConnectionRef,
    object_type: &str,
    token: &str,
) -> Result<ObjectPath, Loggable> {
    // `sender` is the caller's unique name, with the initial ':' removed and all
    // '.' replaced by '_'. An absent name gives an empty sender.
    let unique_name = connection
        .raw()
        .and_then(|backend| backend.unique_name())
        .unwrap_or_default();
    let sender = unique_name.strip_prefix(':').unwrap_or(&unique_name);
    let sender = sender.replace('.', "_");
    ObjectPath::try_from_string(format!(
        "{K_PORTAL_OBJECT_PATH}/{object_type}/{sender}/{token}"
    ))
}

/// Returns `dict[key]` converted to `T`. Fails if `dict` does not contain `key`,
/// or if `dict[key]` can't be converted to `T`.
pub fn read_gvariant_dict_value<T: FromGVariant>(
    dict: &GVariantRef,
    key: &str,
) -> Result<T, Loggable> {
    let Some(value) = dict.look_up(&key) else {
        return Err(Loggable::new(
            from_here!(),
            format!("\"{key}\" not found in dict."),
        ));
    };
    value.into_value::<Boxed<T>>().map(|boxed| boxed.value)
}
