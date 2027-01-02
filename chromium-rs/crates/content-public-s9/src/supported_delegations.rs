// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/supported_delegations.{h,cc}`.

/// The payment options that a `PaymentRequest` asks for. This is the part of
/// `payments::mojom::PaymentOptions` that `ProvidesAll` reads. That mojom type
/// is not in `chromium-mojom`, so the caller provides it through this trait.
pub trait PaymentOptionsFlags {
    fn request_shipping(&self) -> bool;
    fn request_payer_name(&self) -> bool;
    fn request_payer_phone(&self) -> bool;
    fn request_payer_email(&self) -> bool;
}

/// `content::SupportedDelegations`: which delegations a payment app provides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SupportedDelegations {
    pub shipping_address: bool,
    pub payer_name: bool,
    pub payer_phone: bool,
    pub payer_email: bool,
}

impl SupportedDelegations {
    /// `ProvidesAll()`: whether every delegation that `payment_options` asks
    /// for is provided. Absent options need nothing.
    pub fn provides_all<P: PaymentOptionsFlags + ?Sized>(
        &self,
        payment_options: Option<&P>,
    ) -> bool {
        let Some(options) = payment_options else {
            return true;
        };
        if options.request_shipping() && !self.shipping_address {
            return false;
        }
        if options.request_payer_name() && !self.payer_name {
            return false;
        }
        if options.request_payer_phone() && !self.payer_phone {
            return false;
        }
        if options.request_payer_email() && !self.payer_email {
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Options {
        shipping: bool,
        name: bool,
        phone: bool,
        email: bool,
    }

    impl PaymentOptionsFlags for Options {
        fn request_shipping(&self) -> bool {
            self.shipping
        }
        fn request_payer_name(&self) -> bool {
            self.name
        }
        fn request_payer_phone(&self) -> bool {
            self.phone
        }
        fn request_payer_email(&self) -> bool {
            self.email
        }
    }

    #[test]
    fn defaults_provide_nothing() {
        let delegations = SupportedDelegations::default();
        assert!(!delegations.shipping_address);
        assert!(!delegations.payer_name);
        assert!(!delegations.payer_phone);
        assert!(!delegations.payer_email);
    }

    #[test]
    fn absent_options_are_always_provided() {
        assert!(SupportedDelegations::default().provides_all::<Options>(None));
    }

    #[test]
    fn options_that_ask_for_nothing_are_provided() {
        let options = Options::default();
        assert!(SupportedDelegations::default().provides_all(Some(&options)));
    }

    #[test]
    fn each_requested_delegation_must_be_provided() {
        let all = SupportedDelegations {
            shipping_address: true,
            payer_name: true,
            payer_phone: true,
            payer_email: true,
        };
        let shipping = Options {
            shipping: true,
            ..Options::default()
        };
        assert!(all.provides_all(Some(&shipping)));
        assert!(!SupportedDelegations::default().provides_all(Some(&shipping)));

        let name_only = SupportedDelegations {
            payer_name: true,
            ..SupportedDelegations::default()
        };
        assert!(!name_only.provides_all(Some(&shipping)));
        let phone = Options {
            phone: true,
            ..Options::default()
        };
        assert!(!name_only.provides_all(Some(&phone)));
        let email = Options {
            email: true,
            ..Options::default()
        };
        assert!(!name_only.provides_all(Some(&email)));
        let name = Options {
            name: true,
            ..Options::default()
        };
        assert!(name_only.provides_all(Some(&name)));
    }
}
