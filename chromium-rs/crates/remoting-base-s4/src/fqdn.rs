// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/fqdn.h` and `remoting/base/fqdn.cc`.
//!
//! The C++ `net::GetHostName` calls `gethostname`. Safe Rust has no such call
//! in `std`, so this port reads `/proc/sys/kernel/hostname`, which holds the
//! same name on Linux. If that file cannot be read, the name is empty, as the
//! C++ is when `gethostname` fails. The Windows branch is not ported.
//!
//! The MD5 of `GetHostHash` needs the BoringSSL part of `crypto/obsolete`, which
//! is a trait. The caller supplies it as an `ObsoletePrimitives`.

use chromium_base::strings::hex_encode;
use crypto_obsolete_s1::md5::Md5;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use net_base_s5::network_interfaces::get_host_name;

/// The file that holds the host name of the kernel.
const KERNEL_HOSTNAME_PATH: &str = "/proc/sys/kernel/hostname";

/// The `gethostname` call of the C++ `net::GetHostName`: fills `buffer` with a
/// NUL-terminated name, and returns 0. Returns -1 if the name cannot be read
/// or does not fit in `buffer`.
fn gethostname(buffer: &mut [u8]) -> i32 {
    let Ok(name) = std::fs::read(KERNEL_HOSTNAME_PATH) else {
        return -1;
    };
    // The file ends with a newline that is not part of the name.
    let name = name.strip_suffix(b"\n").unwrap_or(&name);
    // The name and its NUL must fit in the buffer.
    if name.len() >= buffer.len() {
        return -1;
    }
    for (dst, src) in buffer.iter_mut().zip(name) {
        *dst = *src;
    }
    if let Some(end) = buffer.get_mut(name.len()) {
        *end = 0;
    }
    0
}

/// Returns the FQDN, which is the host name of the machine.
pub fn get_fqdn() -> String {
    get_host_name(gethostname)
}

/// Returns a string that can be used to make a host config file name, such as
/// `host#1234567890aabbccddeeff1234567890`.
///
/// DEPRECATED in C++: only the single-process host uses it, for compatibility.
pub fn get_host_hash(primitives: &dyn ObsoletePrimitives) -> String {
    let digest = Md5::hash(primitives, get_host_name(gethostname).as_bytes());
    format!("host#{}", hex_encode(&digest).to_ascii_lowercase())
}
