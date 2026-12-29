// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `leak_detection_check_factory_impl_unittest.cc`.
//!
//! The C++ tests sign the user in with `signin::IdentityTestEnvironment`. The
//! factory reads only whether there is a primary account for sign-in, which is
//! true for a user who is signed in and for a user who syncs. The fake identity
//! manager gives that answer directly.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TestClock};
use components_autofill_s6::components::password_manager::core::browser::leak_detection::leak_detection_types::{
    IsLeaked, LeakDetectionError,
};
use components_password_manager_s1::browser::leak_detection::leak_detection_check_factory::LeakDetectionCheckFactory;
use components_password_manager_s15::leak_detection_check_impl::{
    LeakDetectionCheckDeps, LeakDetectionIdentityManager,
};
use components_password_manager_s2::browser::leak_detection::bulk_leak_check_delegate_interface::BulkLeakCheckDelegateInterface;
use components_password_manager_s3::encryption_utils::{CommutativeCipher, CommutativeCipherLibrary};
use components_password_manager_s4::browser::leak_detection::bulk_leak_check::LeakCheckCredential;
use components_password_manager_s5::leak_detection::leak_detection_request_factory::{
    DefaultLeakDetectionRequestFactory, LeakDetectionRequestFactory, LeakDetectionRequestInterface,
    LookupSingleLeakCallback,
};
use components_password_manager_s9::leak_detection_request_utils::{
    IdentityManagerForLeakDetection, LookupSingleLeakPayload,
};
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::access_token_fetcher::{Mode, TokenCallback};
use components_signin_s5::account_info::CoreAccountInfo;
use crypto_s1::reference::ReferencePrimitives;
use google_apis_gaia_s1::core_account_id::CoreAccountId;

use super::leak_detection_check_factory_impl::{
    LeakDetectionCheckFactoryImpl, LeakDetectionCheckServices,
};

/// The API key that the fake returns for a signed-out user.
const API_KEY: &str = "api-key";

/// The channel of the tests, `version_info::Channel::UNKNOWN`.
#[derive(Clone, Copy, Debug)]
struct Channel;

/// `signin::IdentityManager` of the tests. `signed_in` is whether the primary
/// account for sign-in exists.
struct FakeIdentityManager {
    signed_in: bool,
}

impl IdentityManagerForLeakDetection for FakeIdentityManager {
    type Fetcher = ();

    fn get_primary_account_info(&self, _consent: ConsentLevel) -> CoreAccountInfo {
        CoreAccountInfo::default()
    }

    fn get_accounts_with_refresh_tokens(&self) -> Vec<CoreAccountInfo> {
        Vec::new()
    }

    fn create_access_token_fetcher_for_account(
        &self,
        _account_id: CoreAccountId,
        _consumer_id: OAuthConsumerId,
        _callback: TokenCallback,
        _mode: Mode,
    ) {
    }
}

impl LeakDetectionIdentityManager for FakeIdentityManager {
    fn has_primary_account_for_sign_in(&self) -> bool {
        self.signed_in
    }
}

/// A cipher of the fake library. The factory tests never encrypt, so the
/// operations return `None`.
struct FakeCipher {
    key: Vec<u8>,
}

impl CommutativeCipher for FakeCipher {
    fn encrypt(&self, _plaintext: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn re_encrypt(&self, _already_encrypted: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn decrypt(&self, _ciphertext: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn private_key_bytes(&self) -> Vec<u8> {
        self.key.clone()
    }
}

/// The commutative cipher library of the tests. It makes a key for each cipher.
struct FakeLibrary;

impl CommutativeCipherLibrary for FakeLibrary {
    fn create_with_new_key(&self) -> Option<Box<dyn CommutativeCipher>> {
        Some(Box::new(FakeCipher { key: vec![1, 2, 3] }))
    }

    fn create_from_key(&self, key: &[u8]) -> Option<Box<dyn CommutativeCipher>> {
        Some(Box::new(FakeCipher { key: key.to_vec() }))
    }
}

/// The request of the tests. The factory tests start no request.
#[derive(Default)]
struct FakeRequest;

impl LeakDetectionRequestInterface for FakeRequest {
    type UrlLoaderFactory = ();
    type Payload = LookupSingleLeakPayload;

    fn lookup_single_leak(
        &mut self,
        _url_loader_factory: &(),
        _access_token: Option<&str>,
        _api_key: Option<&str>,
        _payload: LookupSingleLeakPayload,
        _callback: LookupSingleLeakCallback,
    ) {
        unreachable!("the factory tests start no request");
    }
}

/// The delegate of the bulk check. It records the errors it gets.
#[derive(Default)]
struct FakeBulkDelegate {
    errors: Vec<LeakDetectionError>,
}

impl BulkLeakCheckDelegateInterface for FakeBulkDelegate {
    type Credential = LeakCheckCredential;

    fn on_finished_credential(&mut self, _credential: LeakCheckCredential, _is_leaked: IsLeaked) {}

    fn on_error(&mut self, error: LeakDetectionError) {
        self.errors.push(error);
    }
}

/// The services of the tests, with a fresh set of fakes for each check.
struct FakeServices;

impl LeakDetectionCheckServices for FakeServices {
    type Identity = FakeIdentityManager;
    type UrlLoaderFactory = ();
    type Channel = Channel;
    type Request = FakeRequest;

    fn api_key(&self, _channel: Channel) -> String {
        API_KEY.to_string()
    }

    fn check_deps(&self) -> LeakDetectionCheckDeps {
        let clock: Rc<dyn Clock> = Rc::new(TestClock::default());
        LeakDetectionCheckDeps {
            queue: TaskQueue::default(),
            primitives: Rc::new(ReferencePrimitives),
            library: Rc::new(FakeLibrary),
            clock,
            histograms: Histograms::default(),
            features: Rc::new(FeatureList::default()),
        }
    }

    fn request_factory(&self) -> Box<dyn LeakDetectionRequestFactory<Request = FakeRequest>> {
        Box::new(DefaultLeakDetectionRequestFactory::<FakeRequest>::default())
    }
}

type Factory = LeakDetectionCheckFactoryImpl<FakeServices>;

fn identity(signed_in: bool) -> Rc<FakeIdentityManager> {
    Rc::new(FakeIdentityManager { signed_in })
}

/// The delegate of the bulk check, as the factory takes it.
type DynDelegate = RefCell<dyn BulkLeakCheckDelegateInterface<Credential = LeakCheckCredential>>;

fn new_delegate() -> (Rc<RefCell<FakeBulkDelegate>>, Rc<DynDelegate>) {
    let delegate = Rc::new(RefCell::new(FakeBulkDelegate::default()));
    let delegate_dyn: Rc<DynDelegate> = delegate.clone();
    (delegate, delegate_dyn)
}

/// `SignedOut`: a signed-out user gets a leak check.
#[test]
fn signed_out() {
    let factory = Factory::new(FakeServices);
    let identity = identity(false);
    assert!(factory
        .try_create_leak_check(Some(&identity), Rc::new(()), Channel)
        .is_some());
}

/// `BulkCheck_SignedOut`: without an account, the delegate gets `NotSignIn` and
/// no bulk check is made.
#[test]
fn bulk_check_signed_out() {
    let factory = Factory::new(FakeServices);
    let identity = identity(false);
    let (delegate, delegate_dyn) = new_delegate();
    assert!(factory
        .try_create_bulk_leak_check(&delegate_dyn, Some(&identity), Rc::new(()))
        .is_none());
    assert_eq!(
        delegate.borrow().errors,
        vec![LeakDetectionError::NotSignIn]
    );
}

/// `SignedIn`: a signed-in user gets a leak check.
#[test]
fn signed_in() {
    let factory = Factory::new(FakeServices);
    let identity = identity(true);
    assert!(factory
        .try_create_leak_check(Some(&identity), Rc::new(()), Channel)
        .is_some());
}

/// `BulkCheck_SignedIn`: a signed-in user gets a bulk check, and no error.
#[test]
fn bulk_check_signed_in() {
    let factory = Factory::new(FakeServices);
    let identity = identity(true);
    let (delegate, delegate_dyn) = new_delegate();
    assert!(factory
        .try_create_bulk_leak_check(&delegate_dyn, Some(&identity), Rc::new(()))
        .is_some());
    assert!(delegate.borrow().errors.is_empty());
}

/// `SignedInAndSyncing`: a syncing user has a primary account for sign-in too,
/// so the user gets a leak check.
#[test]
fn signed_in_and_syncing() {
    let factory = Factory::new(FakeServices);
    let identity = identity(true);
    assert!(factory
        .try_create_leak_check(Some(&identity), Rc::new(()), Channel)
        .is_some());
}

/// `BulkCheck_SignedInAndSyncing`: a syncing user gets a bulk check.
#[test]
fn bulk_check_signed_in_and_syncing() {
    let factory = Factory::new(FakeServices);
    let identity = identity(true);
    let (delegate, delegate_dyn) = new_delegate();
    assert!(factory
        .try_create_bulk_leak_check(&delegate_dyn, Some(&identity), Rc::new(()))
        .is_some());
    assert!(delegate.borrow().errors.is_empty());
}

/// `CHECK(identity_manager)` of `TryCreateLeakCheck()`.
#[test]
#[should_panic(expected = "CHECK failed")]
fn try_create_leak_check_without_identity_manager_checks() {
    let factory = Factory::new(FakeServices);
    let _ = factory.try_create_leak_check(None, Rc::new(()), Channel);
}
