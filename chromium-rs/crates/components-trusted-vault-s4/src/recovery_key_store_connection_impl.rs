// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/recovery_key_store_connection_impl.{h,cc}`.
//!
//! The C++ uses `network::SharedURLLoaderFactory` and `network::SimpleURLLoader`
//! to download the certificate files. Here these are the traits
//! [`PendingSharedUrlLoaderFactory`], [`SharedUrlLoaderFactory`] and
//! [`UrlLoaderDownload`]. The C++ `RecoveryKeyStoreCertificate::Parse` needs a
//! `CertificatePlatform` and an `XmlParser`, so they are behind the trait
//! [`CertificateParser`]. The vault service is the trait
//! [`VaultServiceClient`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_proto::components::trusted_vault::proto::recovery_key_store::Vault;
use components_metrics_s4::core_account_info::CoreAccountInfo;
use components_metrics_s4::recovery_key_store_certificate::RecoveryKeyStoreCertificate;
use components_metrics_s4::recovery_key_store_connection::{
    FetchRecoveryKeyStoreCertificatesCallback, ListRecoveryKeyStoresCallback,
    RecoveryKeyStoreCertificateFetchStatus, RecoveryKeyStoreConnection, RecoveryKeyStoreEntry,
    RecoveryKeyStoreStatus, UpdateRecoveryKeyStoreCallback,
};
use components_safe_browsing_s7::trusted_vault_histograms::{
    record_recovery_key_store_fetch_certificates_status,
    record_recovery_key_store_url_fetch_response, RecoveryKeyStoreCertificatesFetchStatusForUma,
    RecoveryKeyStoreUrlFetchReasonForUma,
};
use components_trusted_vault_s1::proto_string_bytes_conversion::proto_string_to_bytes;
use components_trusted_vault_s2::securebox::SecureBoxCrypto;
use components_trusted_vault_s2::trusted_vault_connection::Request;
use components_trusted_vault_s3::trusted_vault_request::HttpStatus;
use url_s2::gurl::GURL;

use crate::vault_service_client::VaultServiceClient;

/// `kRecoveryKeyStoreCertFileUrl`.
const RECOVERY_KEY_STORE_CERT_FILE_URL: &str = "https://www.gstatic.com/cryptauthvault/v0/cert.xml";
/// `kRecoveryKeyStoreSigFileUrl`.
const RECOVERY_KEY_STORE_SIG_FILE_URL: &str =
    "https://www.gstatic.com/cryptauthvault/v0/cert.sig.xml";
/// `kMaxRecoveryKeyStoreCertFetchBodyBytes`.
const MAX_RECOVERY_KEY_STORE_CERT_FETCH_BODY_BYTES: usize = 128 * 1024;
/// The timeout of each download: `loader->SetTimeoutDuration(base::Seconds(10))`.
const RECOVERY_KEY_STORE_CERT_FETCH_TIMEOUT_SECS: i64 = 10;

/// `network::PendingSharedURLLoaderFactory`.
pub trait PendingSharedUrlLoaderFactory {
    /// `network::SharedURLLoaderFactory::Create`.
    fn create_shared(self: Box<Self>) -> Rc<dyn SharedUrlLoaderFactory>;
}

/// `network::SharedURLLoaderFactory`, with the one download the certificate
/// fetch makes: `SimpleURLLoader::DownloadToString`.
pub trait SharedUrlLoaderFactory {
    /// Downloads `url` with a timeout of `timeout` and a body of at most
    /// `max_body_bytes`. `callback` gets the body, or `None` on failure. The
    /// loader is cancelled when the returned handle is dropped.
    fn download_to_string(
        &self,
        url: &GURL,
        timeout: TimeDelta,
        max_body_bytes: usize,
        callback: Box<dyn FnOnce(Option<Vec<u8>>)>,
    ) -> Box<dyn UrlLoaderDownload>;
}

/// The handle of a `SimpleURLLoader`. Dropping it cancels the download.
pub trait UrlLoaderDownload {}

/// `RecoveryKeyStoreCertificate::Parse`, with the platform and the XML parser
/// as the implementation's own types. The inputs are the bytes of the two
/// files, as they were downloaded.
pub trait CertificateParser<C: SecureBoxCrypto> {
    fn parse(
        &self,
        cert_xml: &[u8],
        sig_xml: &[u8],
        current_time: Time,
    ) -> Option<RecoveryKeyStoreCertificate<C>>;
}

/// `HttpStatusToRecoveryKeyStoreStatus`.
fn http_status_to_recovery_key_store_status(http_status: HttpStatus) -> RecoveryKeyStoreStatus {
    match http_status {
        HttpStatus::Success => RecoveryKeyStoreStatus::Success,
        HttpStatus::BadRequest
        | HttpStatus::NotFound
        | HttpStatus::Conflict
        | HttpStatus::OtherError => RecoveryKeyStoreStatus::OtherError,
        HttpStatus::NetworkError => RecoveryKeyStoreStatus::NetworkError,
        HttpStatus::TransientAccessTokenFetchError => {
            RecoveryKeyStoreStatus::TransientAccessTokenFetchError
        }
        HttpStatus::PersistentAccessTokenFetchError => {
            RecoveryKeyStoreStatus::PersistentAccessTokenFetchError
        }
        HttpStatus::PrimaryAccountChangeAccessTokenFetchError => {
            RecoveryKeyStoreStatus::PrimaryAccountChangeAccessTokenFetchError
        }
    }
}

/// `ProcessUpdateVaultResponse`.
fn process_update_vault_response(
    callback: UpdateRecoveryKeyStoreCallback,
    http_status: HttpStatus,
) {
    callback(http_status_to_recovery_key_store_status(http_status));
}

/// `ProcessListVaultsResponse`.
///
/// # Panics
///
/// Panics if the error is `HttpStatus::Success` (`CHECK_NE` in C++).
fn process_list_vaults_response(
    callback: ListRecoveryKeyStoresCallback,
    result: Result<Vec<Vault>, HttpStatus>,
) {
    match result {
        Err(error) => {
            assert_ne!(error, HttpStatus::Success);
            callback(Err(http_status_to_recovery_key_store_status(error)));
        }
        Ok(vaults) => {
            let entries = vaults
                .iter()
                .map(|vault| {
                    let parameters = vault.vault_parameters();
                    RecoveryKeyStoreEntry {
                        backend_public_key: proto_string_to_bytes(&parameters.backend_public_key),
                        vault_handle: proto_string_to_bytes(&parameters.vault_handle),
                    }
                })
                .collect();
            callback(Ok(entries));
        }
    }
}

/// Which file a download fetches. The C++ passes the string to fill.
#[derive(Clone, Copy)]
enum FetchedFile {
    CertXml,
    SigXml,
}

/// The state of `FetchRecoveryKeyStoreCertificatesRequest`. The download
/// callbacks hold a `Weak` pointer to it.
struct CertificateFetchState<C: SecureBoxCrypto> {
    /// The time of the request, as read from the clock when it started.
    now: Time,
    parser: Rc<dyn CertificateParser<C>>,
    callback: Option<FetchRecoveryKeyStoreCertificatesCallback<C>>,
    /// `BarrierClosure(2, ...)`: the number of downloads still to finish.
    downloads_remaining: u8,
    cert_xml: Vec<u8>,
    sig_xml: Vec<u8>,
    cert_xml_loader: Option<Box<dyn UrlLoaderDownload>>,
    sig_xml_loader: Option<Box<dyn UrlLoaderDownload>>,
}

/// `FetchRecoveryKeyStoreCertificatesRequest`. Dropping it cancels both
/// downloads, and then the callback never runs.
struct FetchRecoveryKeyStoreCertificatesRequest<C: SecureBoxCrypto> {
    _state: Rc<RefCell<CertificateFetchState<C>>>,
}

impl<C: SecureBoxCrypto> Request for FetchRecoveryKeyStoreCertificatesRequest<C> {}

/// `FetchRecoveryKeyStoreCertificatesRequest::Fetch`. The download is
/// started and its handle is returned.
fn fetch_file<C: SecureBoxCrypto + 'static>(
    factory: &dyn SharedUrlLoaderFactory,
    url: &str,
    file: FetchedFile,
    state: &Rc<RefCell<CertificateFetchState<C>>>,
) -> Box<dyn UrlLoaderDownload> {
    let request_url = url_parse_s1::gurl(url);
    assert!(request_url.is_valid(), "CHECK(request_url.is_valid())");
    let weak: Weak<RefCell<CertificateFetchState<C>>> = Rc::downgrade(state);
    factory.download_to_string(
        &request_url,
        TimeDelta::from_secs(RECOVERY_KEY_STORE_CERT_FETCH_TIMEOUT_SECS),
        MAX_RECOVERY_KEY_STORE_CERT_FETCH_BODY_BYTES,
        Box::new(move |contents| {
            if let Some(state) = weak.upgrade() {
                on_file_received(&state, file, contents);
            }
        }),
    )
}

/// `FetchRecoveryKeyStoreCertificatesRequest::OnFileReceived`.
fn on_file_received<C: SecureBoxCrypto>(
    state: &Rc<RefCell<CertificateFetchState<C>>>,
    file: FetchedFile,
    contents: Option<Vec<u8>>,
) {
    let Some(contents) = contents else {
        finish_request(
            state,
            Err(RecoveryKeyStoreCertificateFetchStatus::NetworkError),
        );
        return;
    };
    let download_complete = {
        let mut inner = state.borrow_mut();
        match file {
            FetchedFile::CertXml => inner.cert_xml = contents,
            FetchedFile::SigXml => inner.sig_xml = contents,
        }
        // The barrier closure runs its callback when the count reaches zero.
        inner.downloads_remaining = inner.downloads_remaining.saturating_sub(1);
        inner.downloads_remaining == 0
    };
    if download_complete {
        on_download_complete(state);
    }
}

/// `FetchRecoveryKeyStoreCertificatesRequest::OnDownloadComplete`.
fn on_download_complete<C: SecureBoxCrypto>(state: &Rc<RefCell<CertificateFetchState<C>>>) {
    let certificate = {
        let inner = state.borrow();
        inner
            .parser
            .parse(&inner.cert_xml, &inner.sig_xml, inner.now)
    };
    match certificate {
        Some(certificate) => finish_request(state, Ok(certificate)),
        None => finish_request(
            state,
            Err(RecoveryKeyStoreCertificateFetchStatus::ParseError),
        ),
    }
}

/// `FetchRecoveryKeyStoreCertificatesRequest::FinishRequestAndMaybeDestroySelf`.
///
/// The callback runs at most once. A second finish, after an error from both
/// downloads, does nothing here, because the C++ callback is already empty.
fn finish_request<C: SecureBoxCrypto>(
    state: &Rc<RefCell<CertificateFetchState<C>>>,
    result: Result<RecoveryKeyStoreCertificate<C>, RecoveryKeyStoreCertificateFetchStatus>,
) {
    let callback = state.borrow_mut().callback.take();
    let Some(callback) = callback else {
        return;
    };
    let status = match &result {
        Ok(_) => RecoveryKeyStoreCertificatesFetchStatusForUma::Success,
        Err(RecoveryKeyStoreCertificateFetchStatus::NetworkError) => {
            RecoveryKeyStoreCertificatesFetchStatusForUma::NetworkError
        }
        Err(RecoveryKeyStoreCertificateFetchStatus::ParseError) => {
            RecoveryKeyStoreCertificatesFetchStatusForUma::ParseError
        }
        Err(RecoveryKeyStoreCertificateFetchStatus::Success) => {
            unreachable!("NOTREACHED: kSuccess is never an error")
        }
    };
    record_recovery_key_store_fetch_certificates_status(status);
    callback(result);
}

/// `RecoveryKeyStoreConnectionImpl`.
pub struct RecoveryKeyStoreConnectionImpl<C: SecureBoxCrypto> {
    /// Taken on the first download, as the C++ creates the factory lazily.
    pending_url_loader_factory: Option<Box<dyn PendingSharedUrlLoaderFactory>>,
    url_loader_factory: Option<Rc<dyn SharedUrlLoaderFactory>>,
    vault_service_client: Box<dyn VaultServiceClient>,
    parser: Rc<dyn CertificateParser<C>>,
}

impl<C: SecureBoxCrypto + 'static> RecoveryKeyStoreConnectionImpl<C> {
    /// The constructor. The C++ takes the pending factory and the client
    /// without a parser. The parser is the extra argument here.
    ///
    /// # Panics
    ///
    /// Panics if `pending_url_loader_factory` is `None` (`CHECK` in C++).
    pub fn new(
        pending_url_loader_factory: Option<Box<dyn PendingSharedUrlLoaderFactory>>,
        vault_service_client: Box<dyn VaultServiceClient>,
        parser: Rc<dyn CertificateParser<C>>,
    ) -> Self {
        assert!(
            pending_url_loader_factory.is_some(),
            "CHECK(pending_url_loader_factory_)"
        );
        Self {
            pending_url_loader_factory,
            url_loader_factory: None,
            vault_service_client,
            parser,
        }
    }

    /// `URLLoaderFactory()`: creates the factory on first use.
    ///
    /// # Panics
    ///
    /// Panics if the factory was taken and not created (`CHECK` in C++).
    fn url_loader_factory(&mut self) -> Rc<dyn SharedUrlLoaderFactory> {
        if let Some(factory) = &self.url_loader_factory {
            return Rc::clone(factory);
        }
        let Some(pending) = self.pending_url_loader_factory.take() else {
            panic!("CHECK(pending_url_loader_factory_)");
        };
        let factory = pending.create_shared();
        self.url_loader_factory = Some(Rc::clone(&factory));
        factory
    }
}

impl<C: SecureBoxCrypto + 'static> RecoveryKeyStoreConnection<C>
    for RecoveryKeyStoreConnectionImpl<C>
{
    fn update_recovery_key_store(
        &mut self,
        account_info: &CoreAccountInfo,
        request: &Vault,
        callback: UpdateRecoveryKeyStoreCallback,
    ) -> Box<dyn Request> {
        self.vault_service_client.update_vault(
            &account_info.account_id,
            request,
            Some(Rc::new(|http_code, net_error| {
                record_recovery_key_store_url_fetch_response(
                    RecoveryKeyStoreUrlFetchReasonForUma::UpdateRecoveryKeyStore,
                    http_code,
                    net_error,
                );
            })),
            Box::new(move |http_status| process_update_vault_response(callback, http_status)),
        )
    }

    fn list_recovery_key_stores(
        &mut self,
        account_info: &CoreAccountInfo,
        callback: ListRecoveryKeyStoresCallback,
    ) -> Box<dyn Request> {
        self.vault_service_client.list_vaults(
            &account_info.account_id,
            Some(Rc::new(|http_code, net_error| {
                record_recovery_key_store_url_fetch_response(
                    RecoveryKeyStoreUrlFetchReasonForUma::ListRecoveryKeyStores,
                    http_code,
                    net_error,
                );
            })),
            Box::new(move |result| process_list_vaults_response(callback, result)),
        )
    }

    /// The clock is read when the request starts. The C++ reads it when both
    /// files have arrived. The trait gives a borrowed clock, which the request
    /// cannot keep.
    fn fetch_recovery_key_store_certificates(
        &mut self,
        clock: &dyn Clock,
        callback: FetchRecoveryKeyStoreCertificatesCallback<C>,
    ) -> Box<dyn Request> {
        let factory = self.url_loader_factory();
        let state = Rc::new(RefCell::new(CertificateFetchState {
            now: clock.now(),
            parser: Rc::clone(&self.parser),
            callback: Some(callback),
            downloads_remaining: 2,
            cert_xml: Vec::new(),
            sig_xml: Vec::new(),
            cert_xml_loader: None,
            sig_xml_loader: None,
        }));
        let cert_loader = fetch_file(
            factory.as_ref(),
            RECOVERY_KEY_STORE_CERT_FILE_URL,
            FetchedFile::CertXml,
            &state,
        );
        state.borrow_mut().cert_xml_loader = Some(cert_loader);
        let sig_loader = fetch_file(
            factory.as_ref(),
            RECOVERY_KEY_STORE_SIG_FILE_URL,
            FetchedFile::SigXml,
            &state,
        );
        state.borrow_mut().sig_xml_loader = Some(sig_loader);
        Box::new(FetchRecoveryKeyStoreCertificatesRequest { _state: state })
    }
}
