// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/public/scoped_res_state.h` and
//! `net/dns/public/scoped_res_state.cc`, for Linux and ChromeOS.
//!
//! The C library's `struct __res_state` and `res_ninit`/`res_nclose` are
//! [`ResState`] and [`ResolvLibrary`]. The library is supplied by the caller,
//! because the resolver is an operating system call.
//!
//! The constant values are those of glibc's `resolv.h`. They are written from
//! that header and were not compared with the header in the source tree, which
//! has no glibc copy.

/// `MAXNS` of glibc: the number of nameserver slots in `__res_state`.
pub const MAXNS: usize = 3;
/// `RES_INIT` of glibc: set in `options` once the state is initialised.
pub const RES_INIT: u32 = 0x0000_0001;
/// `NS_DEFAULTPORT`: the default port of a nameserver.
pub const NS_DEFAULTPORT: u16 = 53;

/// The fields of glibc's `struct __res_state` that [`get_nameservers`] reads.
///
/// `nsaddr_list` is the IPv4 list, and `nsaddrs` is the IPv6 list that glibc
/// keeps apart from it. A `None` entry in `nsaddr_list` is a `sin_family` of
/// zero, and a `None` entry in `nsaddrs` is a null pointer. A `Some` entry holds
/// the bytes of the `sockaddr`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResState {
    pub options: u32,
    pub nscount: i32,
    pub nsaddr_list: [Option<Vec<u8>>; MAXNS],
    pub nsaddrs: [Option<Vec<u8>>; MAXNS],
}

/// The C library calls that set up and free a `__res_state`.
pub trait ResolvLibrary {
    /// `res_ninit(res)`. It fills `res` and returns 0 on success, as the C
    /// function does. The state is zeroed by the caller first.
    fn res_ninit(&self, res: &mut ResState) -> i32;

    /// `res_nclose(res)`. It frees what `res_ninit` allocated.
    fn res_nclose(&self, res: &mut ResState);
}

/// `net::ScopedResState`. It initialises a state when it is made, and closes it
/// when it is dropped.
pub struct ScopedResState<'a> {
    lib: &'a dyn ResolvLibrary,
    res: ResState,
    res_init_result: i32,
}

impl<'a> ScopedResState<'a> {
    /// `ScopedResState()`. It zeroes the state, then calls `res_ninit`.
    pub fn new(lib: &'a dyn ResolvLibrary) -> Self {
        let mut res = ResState::default();
        let res_init_result = lib.res_ninit(&mut res);
        Self {
            lib,
            res,
            res_init_result,
        }
    }

    /// `IsValid()`: true if the state was initialised.
    pub fn is_valid(&self) -> bool {
        self.res_init_result == 0
    }

    /// `state()`. The other methods of the class must not be used when the
    /// state is not valid, so this asserts it in debug builds.
    pub fn state(&self) -> &ResState {
        debug_assert!(self.is_valid());
        &self.res
    }
}

impl Drop for ScopedResState<'_> {
    fn drop(&mut self) {
        self.lib.res_nclose(&mut self.res);
    }
}
