// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/leak_detection/leak_detection_check_factory_impl.{h,cc}`.
//!
//! The factory makes a leak check for a signed-in or a signed-out user, and a
//! bulk leak check for a signed-in user. The C++ builds the check and the bulk
//! check with their defaults. Here the caller supplies those defaults as a
//! [`LeakDetectionCheckServices`]: the API key of a channel, the services of a
//! check, and the factory of the network requests.

use std::cell::RefCell;
use std::rc::Rc;

use components_autofill_s6::components::password_manager::core::browser::leak_detection::leak_detection_types::LeakDetectionError;
use components_password_manager_s1::browser::leak_detection::leak_detection_check_factory::LeakDetectionCheckFactory;
use components_password_manager_s14::bulk_leak_check_impl::BulkLeakCheckImpl;
use components_password_manager_s15::leak_detection_check_impl::{
    LeakDetectionCheckDeps, LeakDetectionCheckImpl, LeakDetectionIdentityManager,
};
use components_password_manager_s2::browser::leak_detection::bulk_leak_check_delegate_interface::BulkLeakCheckDelegateInterface;
use components_password_manager_s4::browser::leak_detection::bulk_leak_check::LeakCheckCredential;
use components_password_manager_s5::leak_detection::leak_detection_request_factory::{
    LeakDetectionRequestFactory, LeakDetectionRequestInterface,
};
use components_password_manager_s9::leak_detection_request_utils::LookupSingleLeakPayload;

/// What the factory takes from its environment in C++: the identity manager and
/// the URL loader factory come with each call, and the rest is given here.
pub trait LeakDetectionCheckServices {
    /// `signin::IdentityManager`.
    type Identity: LeakDetectionIdentityManager + 'static;
    /// `network::SharedURLLoaderFactory`, which is only passed on.
    type UrlLoaderFactory: ?Sized + 'static;
    /// `version_info::Channel`, which picks the API key of a signed-out user.
    type Channel: Copy;
    /// The request that the checks send.
    type Request: LeakDetectionRequestInterface<
            UrlLoaderFactory = Self::UrlLoaderFactory,
            Payload = LookupSingleLeakPayload,
        > + 'static;

    /// `google_apis::GetAPIKey(channel)`: the API key of `channel`.
    fn api_key(&self, channel: Self::Channel) -> String;

    /// The services of a check: the queue, the primitives, the commutative
    /// cipher library, the clock, the histograms and the features. The bulk
    /// check uses the primitives, the library and the queue of these.
    fn check_deps(&self) -> LeakDetectionCheckDeps;

    /// The factory of the network requests. The C++ default factory makes a
    /// default request each time. Called once for each check.
    fn request_factory(&self) -> Box<dyn LeakDetectionRequestFactory<Request = Self::Request>>;
}

/// `LeakDetectionCheckFactoryImpl`: creates the leak checks.
pub struct LeakDetectionCheckFactoryImpl<S> {
    services: S,
}

impl<S: LeakDetectionCheckServices> LeakDetectionCheckFactoryImpl<S> {
    /// `LeakDetectionCheckFactoryImpl()`, with the services that the checks use.
    pub fn new(services: S) -> Self {
        Self { services }
    }
}

impl<S> LeakDetectionCheckFactory for LeakDetectionCheckFactoryImpl<S>
where
    S: LeakDetectionCheckServices + 'static,
{
    type IdentityManager = Rc<S::Identity>;
    type UrlLoaderFactory = S::UrlLoaderFactory;
    type Channel = S::Channel;
    type LeakDetectionCheck = LeakDetectionCheckImpl<S::Identity, S::Request>;
    type BulkLeakCheckDelegate =
        Rc<RefCell<dyn BulkLeakCheckDelegateInterface<Credential = LeakCheckCredential>>>;
    type BulkLeakCheck = BulkLeakCheckImpl<S::Identity, S::Request, S::UrlLoaderFactory>;

    /// `TryCreateLeakCheck()`. The API key is used only for a signed-out user,
    /// since a signed-in user authenticates with an access token.
    ///
    /// # Panics
    ///
    /// Panics if `identity_manager` is `None` (`CHECK`).
    fn try_create_leak_check(
        &self,
        identity_manager: Option<&Rc<S::Identity>>,
        url_loader_factory: Rc<S::UrlLoaderFactory>,
        channel: S::Channel,
    ) -> Option<Box<Self::LeakDetectionCheck>> {
        let identity_manager = match identity_manager {
            Some(identity_manager) => identity_manager,
            None => panic!("CHECK failed: identity_manager"),
        };
        let has_account =
            LeakDetectionCheckImpl::<S::Identity, S::Request>::has_account_for_request(Some(
                identity_manager.as_ref(),
            ));
        let api_key = if has_account {
            None
        } else {
            Some(self.services.api_key(channel))
        };
        Some(Box::new(LeakDetectionCheckImpl::new(
            Rc::clone(identity_manager),
            url_loader_factory,
            api_key,
            self.services.check_deps(),
            self.services.request_factory(),
        )))
    }

    /// `TryCreateBulkLeakCheck()`. Without an account, the delegate gets
    /// `LeakDetectionError::NotSignIn` and no bulk check is made.
    fn try_create_bulk_leak_check(
        &self,
        delegate: &Self::BulkLeakCheckDelegate,
        identity_manager: Option<&Rc<S::Identity>>,
        url_loader_factory: Rc<S::UrlLoaderFactory>,
    ) -> Option<Box<Self::BulkLeakCheck>> {
        let has_account =
            LeakDetectionCheckImpl::<S::Identity, S::Request>::has_account_for_request(
                identity_manager.map(|manager| manager.as_ref()),
            );
        let identity_manager = match identity_manager {
            Some(manager) if has_account => Rc::clone(manager),
            _ => {
                delegate
                    .borrow_mut()
                    .on_error(LeakDetectionError::NotSignIn);
                return None;
            }
        };
        let deps = self.services.check_deps();
        Some(Box::new(BulkLeakCheckImpl::new(
            Rc::clone(delegate),
            identity_manager,
            url_loader_factory,
            self.services.request_factory(),
            deps.primitives,
            deps.library,
            deps.queue,
        )))
    }
}
