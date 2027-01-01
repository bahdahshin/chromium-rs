// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/facilitated_payments/core/browser/network_api/facilitated_payments_initiate_payment_request_details.h`
//! and `.cc`.

/// `payments::facilitated::FacilitatedPaymentsInitiatePaymentRequestDetails`.
/// The C++ copy is deleted, so the type is not `Clone`.
#[derive(Debug, Default)]
pub struct FacilitatedPaymentsInitiatePaymentRequestDetails {
    pub risk_data: String,
    /// Chrome experiment IDs, passed to the backend as integratorExperimentIds.
    pub chrome_experiment_ids: Vec<i64>,
    /// Device information that is needed to invoke payment server APIs.
    pub client_token: Vec<u8>,
    pub billing_customer_number: Option<i64>,
    pub merchant_payment_page_hostname: Option<String>,
    /// The identifier for the payment method selected by the user.
    pub instrument_id: Option<i64>,
    pub pix_code: Option<String>,
    pub payment_link: String,
    /// The hostname of the Payment Service Provider (PSP).
    pub psp_hostname: Option<String>,
}

impl FacilitatedPaymentsInitiatePaymentRequestDetails {
    /// `IsReadyForPixPayment`: true if everything that is required for a Pix
    /// payment request is available.
    pub fn is_ready_for_pix_payment(&self) -> bool {
        !self.risk_data.is_empty()
            && !self.client_token.is_empty()
            && self.billing_customer_number.is_some()
            && self.merchant_payment_page_hostname.is_some()
            && self.instrument_id.is_some()
            && self.pix_code.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A request with every field that `IsReadyForPixPayment` checks, except
    /// the one a test clears.
    fn details() -> FacilitatedPaymentsInitiatePaymentRequestDetails {
        FacilitatedPaymentsInitiatePaymentRequestDetails {
            risk_data: "seems pretty risky".to_string(),
            client_token: b"token".to_vec(),
            billing_customer_number: Some(13),
            merchant_payment_page_hostname: Some("foo.com".to_string()),
            instrument_id: Some(13),
            pix_code: Some("a valid code".to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn no_risk_data_is_not_ready() {
        let mut d = details();
        d.risk_data.clear();
        assert!(!d.is_ready_for_pix_payment());
    }

    #[test]
    fn no_client_token_is_not_ready() {
        let mut d = details();
        d.client_token.clear();
        assert!(!d.is_ready_for_pix_payment());
    }

    #[test]
    fn no_billing_customer_number_is_not_ready() {
        let mut d = details();
        d.billing_customer_number = None;
        assert!(!d.is_ready_for_pix_payment());
    }

    #[test]
    fn no_merchant_payment_page_url_is_not_ready() {
        let mut d = details();
        d.merchant_payment_page_hostname = None;
        assert!(!d.is_ready_for_pix_payment());
    }

    #[test]
    fn no_instrument_id_is_not_ready() {
        let mut d = details();
        d.instrument_id = None;
        assert!(!d.is_ready_for_pix_payment());
    }

    #[test]
    fn no_pix_code_is_not_ready() {
        let mut d = details();
        d.pix_code = None;
        assert!(!d.is_ready_for_pix_payment());
    }

    #[test]
    fn all_pix_request_details_available_is_ready() {
        assert!(details().is_ready_for_pix_payment());
    }
}
