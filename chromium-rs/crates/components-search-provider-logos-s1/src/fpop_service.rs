// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/contextual_search/footprints/public/fpop_service.h`: the
//! interface of the footprints service.
//!
//! The request and response messages are in `footprints/public/proto`, which
//! no crate has, so they are associated types. Each callback gets `success`
//! and the response by reference, as the C++ `const Response&`.

/// `base::OnceCallback<void(bool success, const Response& response)>`.
pub type ResponseCallback<R> = Box<dyn FnOnce(bool, &R)>;

/// `contextual_search::FpopService`.
pub trait FpopService {
    type GetFacsRequest;
    type GetFacsResponse;
    type UpdateActivityControlsSettingsRequest;
    type UpdateActivityControlsSettingsResponse;
    type ShouldShowMobileConsentFlowRequest;
    type ShouldShowMobileConsentFlowResponse;

    fn get_facs(
        &mut self,
        request: Self::GetFacsRequest,
        callback: ResponseCallback<Self::GetFacsResponse>,
    );

    fn update_activity_controls_settings(
        &mut self,
        request: Self::UpdateActivityControlsSettingsRequest,
        callback: ResponseCallback<Self::UpdateActivityControlsSettingsResponse>,
    );

    fn should_show_mobile_consent_flow(
        &mut self,
        request: Self::ShouldShowMobileConsentFlowRequest,
        callback: ResponseCallback<Self::ShouldShowMobileConsentFlowResponse>,
    );
}
