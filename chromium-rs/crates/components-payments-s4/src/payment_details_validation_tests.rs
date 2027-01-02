// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `payment_details_validation`, with the JSON inputs of
//! `payment_details_validation_unittest.cc`.

use chromium_base::value::{JsonOptions, Value};

use super::validate_payment_details;
use components_payments_s2::payment_details::PaymentDetails;

/// Each case: the JSON details, whether a total is required, and whether the
/// details are expected to be valid.
const CASES: &[(&str, bool, bool)] = &[
    (
        r##"
{
    "total": {
        "label": "Tots",
        "amount": {"currency": "USD", "value": "1.00"}
    }
}"##,
        true,
        true,
    ),
    (
        r##"
{
    "total": {
        "label": "",
        "amount": {"currency": "USD", "value": "1.00"}
    }
}"##,
        true,
        true,
    ),
    (
        r##"
{
    "total": {
        "label": "Tots",
        "amount": {"currency": "USD", "value": "1"}
    }
}"##,
        true,
        true,
    ),
    (
        r##"
{
    "total": {
        "label": "Tots",
        "amount": {"currency": "USD", "value": "100"}
    }
}"##,
        true,
        true,
    ),
    (
        r##"
{
    "total": {
        "label": "Tots",
        "amount": {"currency": "USD", "value": ""}
    }
}"##,
        true,
        false,
    ),
    (
        r##"
{
    "total": {
        "label": "Tots",
        "amount": {"currency": "USD", "value": "-1"}
    }
}"##,
        true,
        false,
    ),
    (
        r##"
{
    "total": {
        "label": "Tots",
        "amount": {"currency": "USD", "value": "1/3"}
    }
}"##,
        true,
        false,
    ),
    (
        r##"
{
    "total": {
        "label": "Tots",
        "amount": {"currency": "USD", "value": "1,3"}
    }
}"##,
        true,
        false,
    ),
    (
        r##"
{
    "total": {
        "label": "Tots",
        "amount": {"currency": "USD", "value": "ABC"}
    }
}"##,
        true,
        false,
    ),
    (
        r##"
{
    "total": {
        "label": "Tots",
        "amount": {"currency": "", "value": "1.00"}
    }
}"##,
        true,
        false,
    ),
    (
        r##"
{
    "total": {
        "label": "Tots",
        "amount": {"currency": "usd", "value": "1.00"}
    }
}"##,
        true,
        false,
    ),
    (
        r##"
{
    "total": {
        "label": "Tots",
        "amount": {"currency": "123", "value": "1.00"}
    }
}"##,
        true,
        false,
    ),
    (
        r##"
{
    "total": {
        "label": "Tots",
        "amount": {"currency": "USD", "value": "1.00"}
    },
    "displayItems": [{
        "label": "Subtotal",
        "amount": {"currency": "USD", "value": "0.99"}
    }, {
        "label": "Tax",
        "amount": {"currency": "USD", "value": "0.01"}
    }]
}"##,
        true,
        true,
    ),
    (
        r##"
{
    "total": {
        "label": "",
        "amount": {"currency": "USD", "value": "1.00"}
    },
    "displayItems": [{
        "label": "",
        "amount": {"currency": "USD", "value": "0.99"}
    }, {
        "label": "",
        "amount": {"currency": "USD", "value": "0.01"}
    }]
}"##,
        true,
        true,
    ),
    (
        r##"
{
    "total": {
        "label": "Tots",
        "amount": {"currency": "USD", "value": "1.00"}
    },
    "displayItems": [{
        "label": "Subtotal",
        "amount": {"currency": "$", "value": "0.99"}
    }, {
        "label": "Tax",
        "amount": {"currency": "USD", "value": "0.01"}
    }]
}"##,
        true,
        false,
    ),
    (
        r##"
{
    "total": {
        "label": "",
        "amount": {"currency": "USD", "value": "1.00"}
    },
    "displayItems": [{
        "label": "Subtotal",
        "amount": {"currency": "USD", "value": "0,99"}
    }, {
        "label": "Tax",
        "amount": {"currency": "USD", "value": "0.01"}
    }]
}"##,
        true,
        false,
    ),
    (
        r##"
{
    "total": {
        "label": "",
        "amount": {"currency": "USD", "value": "1.00"}
    },
    "displayItems": [{
        "label": "Subtotal",
        "amount": {"currency": "USD", "value": "1.01"}
    }, {
        "label": "Discount",
        "amount": {"currency": "USD", "value": "-0.01"}
    }]
}"##,
        true,
        true,
    ),
    (
        r##"
{
    "displayItems": [{
        "label": "Subtotal",
        "amount": {"currency": "USD", "value": "1.01"}
    }, {
        "label": "Discount",
        "amount": {"currency": "USD", "value": "-0.01"}
    }]
}"##,
        false,
        true,
    ),
    (
        r##"
{
    "displayItems": [{
        "label": "Subtotal",
        "amount": {"currency": "USD", "value": "1.01"}
    }, {
        "label": "Discount",
        "amount": {"currency": "USD", "value": "-0.01"}
    }],
    "modifiers": [{
      "supportedMethods": "basic-card",
      "data": {
        "supportedTypes": ["debit"]
      },
      "total": {
        "label": "Discounted total",
        "amount": {"currency": "USD", "value": "0.80"}
      },
      "additionalDisplayItems": [{
        "label": "Debit card discount",
        "amount": {"currency": "USD", "value": "-0.20"}
      }]
    }, {
      "supportedMethods": "basic-card",
      "data": {
        "supportedTypes": ["mastercard"]
      },
      "total": {
        "label": "MasterCard discounted total",
        "amount": {"currency": "USD", "value": "0.80"}
      },
      "additionalDisplayItems": [{
        "label": "MasterCard discount",
        "amount": {"currency": "USD", "value": "-0.20"}
      }]
    }]
}"##,
        false,
        true,
    ),
    (
        r##"
{
    "displayItems": [{
        "label": "Subtotal",
        "amount": {"currency": "USD", "value": "1.01"}
    }, {
        "label": "Discount",
        "amount": {"currency": "USD", "value": "-0.01"}
    }],
    "modifiers": [{
      "supportedMethods": "basic-card",
      "data": {
        "supportedTypes": ["debit"]
      },
      "total": {
        "label": "Discounted total",
        "amount": {"currency": "$", "value": "0.80"}
      },
      "additionalDisplayItems": [{
        "label": "Debit card discount",
        "amount": {"currency": "USD", "value": "-0.20"}
      }]
    }]
}"##,
        false,
        false,
    ),
    (
        r##"
{
    "displayItems": [{
        "label": "Subtotal",
        "amount": {"currency": "USD", "value": "1.01"}
    }, {
        "label": "Discount",
        "amount": {"currency": "USD", "value": "-0.01"}
    }],
    "modifiers": [{
      "supportedMethods": "basic-card",
      "data": {
        "supportedTypes": ["debit"]
      },
      "total": {
        "label": "Discounted total",
        "amount": {"currency": "USD", "value": "0.80"}
      },
      "additionalDisplayItems": [{
        "label": "Debit card discount",
        "amount": {"currency": "$", "value": "-0.20"}
      }]
    }]
}"##,
        false,
        false,
    ),
    (
        r##"
{
    "displayItems": [{
        "label": "Subtotal",
        "amount": {"currency": "USD", "value": "1.01"}
    }, {
        "label": "Discount",
        "amount": {"currency": "USD", "value": "-0.01"}
    }],
    "modifiers": [{
      "supportedMethods": "basic-card",
      "data": {
        "supportedTypes": ["debit"]
      },
      "total": {
        "label": "Discounted total",
        "amount": {"currency": "USD", "value": "-0.80"}
      },
      "additionalDisplayItems": [{
        "label": "Debit card discount",
        "amount": {"currency": "USD", "value": "-0.20"}
      }]
    }]
}"##,
        false,
        false,
    ),
    (
        r##"
{
    "displayItems": [{
        "label": "Subtotal",
        "amount": {"currency": "USD", "value": "1.01"}
    }, {
        "label": "Discount",
        "amount": {"currency": "USD", "value": "-0.01"}
    }],
    "modifiers": [{
      "supportedMethods": "basic-card",
      "data": {
        "supportedTypes": ["debit"]
      },
      "total": {
        "label": "Discounted total",
        "amount": {"currency": "USD", "value": "8,000"}
      },
      "additionalDisplayItems": [{
        "label": "Debit card discount",
        "amount": {"currency": "USD", "value": "-0.20"}
      }]
    }]
}"##,
        false,
        false,
    ),
    (
        r##"
{
    "displayItems": [{
        "label": "Subtotal",
        "amount": {"currency": "USD", "value": "1.01"}
    }, {
        "label": "Discount",
        "amount": {"currency": "USD", "value": "-0.01"}
    }],
    "modifiers": [{
      "supportedMethods": "basic-card",
      "data": {
        "supportedTypes": ["debit"]
      },
      "total": {
        "label": "Discounted total",
        "amount": {"currency": "USD", "value": "0.80"}
      },
      "additionalDisplayItems": [{
        "label": "Debit card discount",
        "amount": {"currency": "USD", "value": "ABC"}
      }]
    }]
}"##,
        false,
        false,
    ),
];

#[test]
fn payment_details_validation() {
    for (details, require_total, expect_valid) in CASES {
        let value = Value::from_json_with(details, JsonOptions::CHROMIUM_EXTENSIONS);
        let Some(value) = value else {
            panic!("Should be in JSON format: {details}");
        };
        let Some(dict) = value.as_dict() else {
            panic!("Should be a dictionary: {details}");
        };
        let mut payment_details = PaymentDetails::default();
        assert!(
            payment_details.from_value_dict(dict, *require_total),
            "{details}"
        );
        let mut unused = String::new();
        assert_eq!(
            *expect_valid,
            validate_payment_details(&payment_details, &mut unused),
            "{details}"
        );
    }
}
