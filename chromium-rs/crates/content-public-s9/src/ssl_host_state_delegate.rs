// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/ssl_host_state_delegate.h`.
//!
//! The C++ class is an interface. The enums keep the C++ names and values.

use content_public_s7::stand_ins::StoragePartitionRef;
use net_base_s2::net_errors::Error;
use net_ssl_s1::x509_certificate::X509Certificate;
use url_s2::gurl::GURL;

/// `SSLHostStateDelegate::CertJudgment`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CertJudgment {
    Denied,
    Allowed,
}

/// `SSLHostStateDelegate::InsecureContentType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsecureContentType {
    MixedContent,
    CertErrorsContent,
}

/// `content::SSLHostStateDelegate`.
pub trait SslHostStateDelegate {
    /// Remembers that the user allowed `cert` for `host` despite `error`.
    fn allow_cert(
        &mut self,
        host: &str,
        cert: &dyn X509Certificate,
        error: Error,
        storage_partition: &mut dyn StoragePartitionRef,
    );

    /// Forgets the hosts for which `host_filter` returns true.
    fn clear(&mut self, host_filter: &dyn Fn(&str) -> bool);

    fn query_policy(
        &mut self,
        host: &str,
        cert: &dyn X509Certificate,
        error: Error,
        storage_partition: &mut dyn StoragePartitionRef,
    ) -> CertJudgment;

    fn host_ran_insecure_content(&mut self, host: &str, content_type: InsecureContentType);

    fn did_host_run_insecure_content(
        &mut self,
        host: &str,
        content_type: InsecureContentType,
    ) -> bool;

    fn allow_http_for_host(&mut self, host: &str, storage_partition: &mut dyn StoragePartitionRef);

    fn is_http_allowed_for_host(
        &mut self,
        host: &str,
        storage_partition: &mut dyn StoragePartitionRef,
    ) -> bool;

    fn revoke_user_allow_exceptions(&mut self, host: &str);

    fn set_https_enforcement_for_host(
        &mut self,
        host: &str,
        enforce: bool,
        storage_partition: &mut dyn StoragePartitionRef,
    );

    fn is_https_enforced_for_url(
        &mut self,
        url: &GURL,
        storage_partition: &mut dyn StoragePartitionRef,
    ) -> bool;

    fn has_allow_exception(
        &mut self,
        host: &str,
        storage_partition: &mut dyn StoragePartitionRef,
    ) -> bool;

    fn has_allow_exception_for_any_host(
        &mut self,
        storage_partition: &mut dyn StoragePartitionRef,
    ) -> bool;
}
