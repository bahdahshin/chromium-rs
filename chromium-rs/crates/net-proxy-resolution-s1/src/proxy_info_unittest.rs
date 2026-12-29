// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_info_unittest.cc`.

use net_base_s2::net_error_list::ERR_PROXY_CONNECTION_FAILED;
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s2::proxy_server::Scheme;

use crate::proxy_info::ProxyInfo;
use crate::proxy_list::ProxyList;
use crate::test_deps::{now, NoopNetLog, TestDeps};

#[test]
fn proxy_info_is_direct_only() {
    // Test the is_direct_only() predicate.
    let mut info = ProxyInfo::new();

    // An empty ProxyInfo is not considered direct.
    assert!(!info.is_direct_only());

    info.use_direct();
    assert!(info.is_direct_only());

    info.use_pac_string(&TestDeps, "DIRECT");
    assert!(info.is_direct_only());

    info.use_pac_string(&TestDeps, "PROXY myproxy:80");
    assert!(!info.is_direct_only());

    info.use_pac_string(&TestDeps, "DIRECT; PROXY myproxy:80");
    assert!(info.is_direct());
    assert!(!info.is_direct_only());

    info.use_pac_string(&TestDeps, "PROXY myproxy:80; DIRECT");
    assert!(!info.is_direct());
    assert!(!info.is_direct_only());
    assert_eq!(info.proxy_list().size(), 2);
    assert_eq!(
        info.proxy_list().to_debug_string().as_deref(),
        Some("PROXY myproxy:80;DIRECT")
    );
    // After falling back to direct, we shouldn't consider it DIRECT only.
    assert!(info.fallback(ERR_PROXY_CONNECTION_FAILED, now(), &NoopNetLog));
    assert!(info.is_direct());
    assert!(!info.is_direct_only());
}

#[test]
fn use_vs_override_proxy_list() {
    let mut info = ProxyInfo::new();
    let mut proxy_list = ProxyList::new();
    proxy_list.set(&TestDeps, "http://foo.com");
    info.override_proxy_list(&proxy_list);
    assert_eq!(
        info.proxy_list().to_debug_string().as_deref(),
        Some("PROXY foo.com:80")
    );
    proxy_list.set(&TestDeps, "http://bar.com");
    info.use_proxy_list(&proxy_list);
    assert_eq!(
        info.proxy_list().to_debug_string().as_deref(),
        Some("PROXY bar.com:80")
    );
}

#[test]
fn use_proxy_chain() {
    let mut info = ProxyInfo::new();
    let proxy_chain =
        ProxyChain::from_scheme_host_and_port(&TestDeps, Scheme::Http, "foo", Some(80));
    info.use_proxy_chain(proxy_chain);
    assert_eq!(
        info.proxy_list().to_debug_string().as_deref(),
        Some("PROXY foo:80")
    );
}
