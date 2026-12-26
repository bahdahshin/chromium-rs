// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/leak_detection/
//! leak_detection_request_factory.{h,cc}`.
//!
//! The C++ `LeakDetectionRequest` class (in `leak_detection_request.h`) is not
//! ported in any crate. The factory therefore takes the request type as a type
//! parameter: [`DefaultLeakDetectionRequestFactory`] makes `R::default()`, which
//! is what `std::make_unique<LeakDetectionRequest>()` does in C++.

use std::marker::PhantomData;

use components_autofill_s6::components::password_manager::core::browser::leak_detection::leak_detection_types::LeakDetectionError;
use components_password_manager_s2::browser::leak_detection::single_lookup_response::SingleLookupResponse;

/// The callback of `LookupSingleLeak`. It gets `nullptr` (`None`) when the request
/// failed, and a response otherwise.
pub type LookupSingleLeakCallback =
    Box<dyn FnOnce(Option<Box<SingleLookupResponse>>, Option<LeakDetectionError>)>;

/// `LeakDetectionRequestInterface`: the class that makes the network requests
/// for leak detection.
pub trait LeakDetectionRequestInterface {
    /// `network::mojom::URLLoaderFactory`. It is only passed on, so the type is
    /// chosen by the implementation.
    type UrlLoaderFactory: ?Sized;

    /// `LookupSingleLeakPayload`, which is defined with the request class.
    type Payload;

    /// `LookupSingleLeak` callback. It gets `nullptr` (`None`) when the request
    /// failed, and a response otherwise.
    fn lookup_single_leak(
        &mut self,
        url_loader_factory: &Self::UrlLoaderFactory,
        access_token: Option<&str>,
        api_key: Option<&str>,
        payload: Self::Payload,
        callback: LookupSingleLeakCallback,
    );
}

/// `LeakDetectionRequestFactory`: creates the network requests for leak
/// detection. Subclasses override [`LeakDetectionRequestFactory::create_network_request`].
pub trait LeakDetectionRequestFactory {
    /// The request type that this factory makes.
    type Request: LeakDetectionRequestInterface;

    /// `CreateNetworkRequest()`.
    fn create_network_request(&self) -> Box<Self::Request>;
}

/// The default `LeakDetectionRequestFactory`: its `CreateNetworkRequest()`
/// makes a default `R`.
#[derive(Debug, Default)]
pub struct DefaultLeakDetectionRequestFactory<R>(PhantomData<R>);

impl<R: LeakDetectionRequestInterface + Default> LeakDetectionRequestFactory
    for DefaultLeakDetectionRequestFactory<R>
{
    type Request = R;

    fn create_network_request(&self) -> Box<R> {
        Box::new(R::default())
    }
}
