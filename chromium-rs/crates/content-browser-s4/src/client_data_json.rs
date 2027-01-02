// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/webauth/client_data_json.{h,cc}`: builds the
//! `CollectedClientData` JSON of WebAuthn requests, with the payment data of
//! Secure Payment Confirmation.

use chromium_base::strings::base64url_encode;
use chromium_mojom::third_party::blink::public::mojom::webauthn::authenticator::PaymentOptions;
use chromium_mojom::url::mojom::origin::Origin as MojomOrigin;
use components_device_event_log_s1::client_data_json::{
    build_client_data_json as webauthn_build_client_data_json, to_json_string,
    ClientDataJsonParams, ClientDataRequestType,
};
use url_s3::origin::Origin;

/// Serializes a mojom origin, as the `url::Origin` typemap does. An origin with
/// a nonce is opaque, and serializes as `null`. Otherwise the tuple serializes
/// as `scheme://host[:port]`.
fn serialize_mojom_origin(origin: &MojomOrigin) -> Vec<u8> {
    if origin.nonce_if_opaque.is_some() {
        return Origin::default().serialize();
    }
    Origin::create_from_normalized_tuple(
        origin.scheme.as_bytes().to_vec(),
        origin.host.as_bytes().to_vec(),
        origin.port,
    )
    .serialize()
}

/// Builds the `CollectedClientData` JSON with the given values, and returns
/// it.
///
/// # Panics
///
/// Panics if `params.challenge` is not set, as the C++ `CHECK` does.
pub fn build_client_data_json(params: ClientDataJsonParams) -> Vec<u8> {
    webauthn_build_client_data_json(params, None)
}

/// Same as [`build_client_data_json`], but with payment data. The
/// `payment_options` and `payment_rp` are used if `params.type` is
/// `PaymentGet`. The browser bound key in `payment_options` is used if
/// `params.type` is `WebAuthnCreate`.
///
/// # Panics
///
/// Panics if `params.challenge` is not set, or if the details of the
/// instrument are present but empty, as the C++ `CHECK`s do.
pub fn build_client_data_json_with_payment(
    params: ClientDataJsonParams,
    payment_options: Option<PaymentOptions>,
    payment_rp: &str,
) -> Vec<u8> {
    let mut payment_json: Vec<u8> = Vec::with_capacity(128);

    match payment_options {
        Some(options) if params.r#type == ClientDataRequestType::PaymentGet => {
            payment_json.extend_from_slice(b",\"payment\":{");
            append_payment_get(&mut payment_json, &params, &options, payment_rp);
        }
        Some(options)
            if options.browser_bound_public_key.is_some()
                && params.r#type == ClientDataRequestType::WebAuthnCreate =>
        {
            payment_json.extend_from_slice(b",\"payment\":{\"browserBoundPublicKey\":");
            append_browser_bound_key(&mut payment_json, &options);
            payment_json.push(b'}');
        }
        _ => {}
    }

    webauthn_build_client_data_json(params, Some(&payment_json))
}

/// Appends the `PaymentGet` members. The caller has written the opening of the
/// `payment` object.
fn append_payment_get(
    out: &mut Vec<u8>,
    params: &ClientDataJsonParams,
    options: &PaymentOptions,
    payment_rp: &str,
) {
    out.extend_from_slice(b"\"rpId\":");
    out.extend(to_json_string(payment_rp.as_bytes()));

    out.extend_from_slice(b",\"topOrigin\":");
    out.extend(to_json_string(&params.top_origin.serialize()));

    if let Some(payee_name) = &options.payee_name {
        out.extend_from_slice(b",\"payeeName\":");
        out.extend(to_json_string(payee_name.as_bytes()));
    }
    if let Some(payee_origin) = &options.payee_origin {
        out.extend_from_slice(b",\"payeeOrigin\":");
        out.extend(to_json_string(&serialize_mojom_origin(payee_origin)));
    }

    if let Some(logos) = &options.payment_entities_logos {
        out.extend_from_slice(b",\"paymentEntitiesLogos\":[");
        for (index, logo) in logos.iter().enumerate() {
            out.extend_from_slice(b"{\"url\":");
            if logo.url.url.is_empty() {
                out.extend_from_slice(b"\"\"");
            } else {
                out.extend(to_json_string(logo.url.url.as_bytes()));
            }
            out.extend_from_slice(b",\"label\":");
            out.extend(to_json_string(logo.label.as_bytes()));
            out.push(b'}');
            if index + 1 < logos.len() {
                out.push(b',');
            }
        }
        out.push(b']');
    }

    out.extend_from_slice(b",\"total\":{");
    out.extend_from_slice(b"\"value\":");
    out.extend(to_json_string(options.total.value.as_bytes()));
    out.extend_from_slice(b",\"currency\":");
    out.extend(to_json_string(options.total.currency.as_bytes()));

    out.extend_from_slice(b"},\"instrument\":{");
    out.extend_from_slice(b"\"icon\":");
    out.extend(to_json_string(options.instrument.icon.url.as_bytes()));
    out.extend_from_slice(b",\"displayName\":");
    out.extend(to_json_string(options.instrument.display_name.as_bytes()));

    if let Some(details) = &options.instrument.details {
        // SPC calls should have been rejected if the details field was present
        // but empty.
        assert!(!details.is_empty(), "the instrument details are empty");
        out.extend_from_slice(b",\"details\":");
        out.extend(to_json_string(details.as_bytes()));
    }

    out.push(b'}');
    if options.browser_bound_public_key.is_some() {
        out.extend_from_slice(b",\"browserBoundPublicKey\":");
        append_browser_bound_key(out, options);
    }
    out.push(b'}');
}

/// Appends the browser bound public key of `options`, as a JSON string of its
/// base64url encoding without padding. The caller checked that it is set.
fn append_browser_bound_key(out: &mut Vec<u8>, options: &PaymentOptions) {
    let key = options
        .browser_bound_public_key
        .as_deref()
        .unwrap_or_default();
    out.extend(to_json_string(base64url_encode(key, false).as_bytes()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::components::payments::mojom::payment_request_data::PaymentCurrencyAmount;
    use chromium_mojom::third_party::blink::public::mojom::webauthn::authenticator::{
        PaymentCredentialInstrument, ShownPaymentEntityLogo,
    };
    use chromium_mojom::url::mojom::url::Url;

    fn params(r#type: ClientDataRequestType) -> ClientDataJsonParams {
        ClientDataJsonParams::new(
            r#type,
            Origin::create_from_normalized_tuple(b"https".to_vec(), b"a.test".to_vec(), 443),
            Origin::create_from_normalized_tuple(b"https".to_vec(), b"top.test".to_vec(), 443),
            Some(b"challenge".to_vec()),
            false,
        )
    }

    fn options() -> PaymentOptions {
        PaymentOptions {
            total: PaymentCurrencyAmount {
                currency: "USD".into(),
                value: "12.50".into(),
            },
            instrument: PaymentCredentialInstrument {
                display_name: "Card".into(),
                icon: Url {
                    url: "https://icon.test/i.png".into(),
                },
                iconMustBeShown: true,
                details: Some("4242".into()),
            },
            payee_name: Some("Payee".into()),
            payee_origin: Some(MojomOrigin {
                scheme: "https".into(),
                host: "payee.test".into(),
                port: 443,
                nonce_if_opaque: None,
            }),
            payment_entities_logos: Some(vec![ShownPaymentEntityLogo {
                url: Url { url: String::new() },
                label: "Logo \"one\"".into(),
            }]),
            browser_bound_public_key: Some(vec![1, 2, 3]),
        }
    }

    fn text(bytes: &[u8]) -> &str {
        std::str::from_utf8(bytes).unwrap_or_default()
    }

    #[test]
    fn plain_client_data_json_has_the_type_and_the_challenge() {
        let json = build_client_data_json(params(ClientDataRequestType::WebAuthnGet));
        assert!(text(&json).starts_with(r#"{"type":"webauthn.get""#));
        assert!(text(&json).contains(r#""challenge":"Y2hhbGxlbmdl""#));
    }

    #[test]
    fn payment_get_writes_the_payment_members_in_order() {
        let json = build_client_data_json_with_payment(
            params(ClientDataRequestType::PaymentGet),
            Some(options()),
            "rp.test",
        );
        let expected = concat!(
            r#","payment":{"rpId":"rp.test","topOrigin":"https://top.test","#,
            r#""payeeName":"Payee","payeeOrigin":"https://payee.test","#,
            r#""paymentEntitiesLogos":[{"url":"","label":"Logo \"one\""}],"#,
            r#""total":{"value":"12.50","currency":"USD"},"#,
            r#""instrument":{"icon":"https://icon.test/i.png","displayName":"Card","#,
            r#""details":"4242"},"browserBoundPublicKey":"AQID"}"#
        );
        assert!(text(&json).contains(expected), "{}", text(&json));
    }

    #[test]
    fn webauthn_create_writes_only_the_browser_bound_key() {
        let json = build_client_data_json_with_payment(
            params(ClientDataRequestType::WebAuthnCreate),
            Some(options()),
            "rp.test",
        );
        assert!(text(&json).contains(r#","payment":{"browserBoundPublicKey":"AQID"}"#));
        assert!(!text(&json).contains("rpId"));
    }

    #[test]
    fn other_types_write_no_payment_data() {
        let json = build_client_data_json_with_payment(
            params(ClientDataRequestType::WebAuthnGet),
            Some(options()),
            "rp.test",
        );
        assert!(!text(&json).contains("payment"));
    }

    #[test]
    fn opaque_payee_origin_serializes_as_null() {
        let origin = MojomOrigin {
            scheme: "https".into(),
            host: "payee.test".into(),
            port: 443,
            nonce_if_opaque: Some(Default::default()),
        };
        assert_eq!(serialize_mojom_origin(&origin), b"null");
    }
}
