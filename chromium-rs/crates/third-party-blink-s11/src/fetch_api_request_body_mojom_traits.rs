// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/fetch/fetch_api_request_body_mojom_traits.h`
//! and `third_party/blink/common/fetch/fetch_api_request_body_mojom_traits.cc`:
//! how a `scoped_refptr<network::ResourceRequestBody>` is sent and read as
//! `blink::mojom::FetchAPIRequestBody`.
//!
//! A `scoped_refptr` that is null is `None`. The C++ `Read` writes `*out` only
//! on success, and so does [`read_fetch_api_request_body`].
//!
//! The elements are read with the `DataElement` traits of
//! `services/network/public/cpp/url_request_mojom_traits.h`, which no crate has.
//! The caller gives them as `read_element`: it returns `None` where the C++
//! element read returns false.

use std::rc::Rc;

use chromium_mojom::services::network::public::mojom::url_request::DataElement as DataElementMojom;
use chromium_mojom::third_party::blink::public::mojom::fetch::fetch_api_request::FetchAPIRequestBody;
use services_network_s1::data_element::DataElement;
use services_network_s1::resource_request_body::ResourceRequestBody;

/// `StructTraits::IsNull`.
pub fn is_null(body: &Option<Rc<ResourceRequestBody>>) -> bool {
    body.is_none()
}

/// `StructTraits::SetToNull`.
pub fn set_to_null(body: &mut Option<Rc<ResourceRequestBody>>) {
    *body = None;
}

/// `StructTraits::elements`: the elements of a body that is not null.
pub fn elements(body: &ResourceRequestBody) -> &[DataElement] {
    body.elements()
}

/// `StructTraits::identifier`. The identifier is stored as `int64_t`, and
/// read as `uint64_t` with the same bits.
pub fn identifier(body: &ResourceRequestBody) -> u64 {
    body.identifier() as u64
}

/// `StructTraits::contains_sensitive_info`.
pub fn contains_sensitive_info(body: &ResourceRequestBody) -> bool {
    body.contains_sensitive_info()
}

/// `StructTraits<FetchAPIRequestBodyDataView, scoped_refptr<ResourceRequestBody>>::Read`.
///
/// A new body gets the elements, which are read in order and stop the read at
/// the first element that `read_element` rejects. Then it gets the identifier
/// and the sensitive-info flag. `out` changes only on success.
pub fn read_fetch_api_request_body(
    data: FetchAPIRequestBody,
    read_element: &dyn Fn(DataElementMojom) -> Option<DataElement>,
    out: &mut Option<Rc<ResourceRequestBody>>,
) -> bool {
    let mut body = ResourceRequestBody::default();
    for element in data.elements {
        match read_element(element) {
            Some(read) => body.elements_mutable().push(read),
            None => return false,
        }
    }
    body.set_identifier(data.identifier as i64);
    body.set_contains_sensitive_info(data.contains_sensitive_info);
    *out = Some(Rc::new(body));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use services_network_s1::data_element::DataElementBytes;

    fn read_bytes_only(element: DataElementMojom) -> Option<DataElement> {
        match element {
            DataElementMojom::Bytes(bytes) => {
                Some(DataElement::Bytes(DataElementBytes::new(bytes.data)))
            }
            _ => None,
        }
    }

    fn mojom_bytes(data: &[u8]) -> DataElementMojom {
        DataElementMojom::Bytes(
            chromium_mojom::services::network::public::mojom::url_request::DataElementBytes {
                data: data.to_vec(),
            },
        )
    }

    #[test]
    fn null_body_is_null_and_set_to_null_clears_it() {
        let mut body: Option<Rc<ResourceRequestBody>> = None;
        assert!(is_null(&body));
        body = Some(Rc::new(ResourceRequestBody::default()));
        assert!(!is_null(&body));
        set_to_null(&mut body);
        assert!(is_null(&body));
    }

    #[test]
    fn read_gives_elements_identifier_and_flag() {
        let data = FetchAPIRequestBody {
            elements: vec![mojom_bytes(b"ab"), mojom_bytes(b"cd")],
            identifier: 42,
            contains_sensitive_info: true,
        };
        let mut out = None;
        assert!(read_fetch_api_request_body(
            data,
            &read_bytes_only,
            &mut out
        ));
        let body = out.expect("the body is set on success");
        assert_eq!(identifier(&body), 42);
        assert!(contains_sensitive_info(&body));
        let elements = elements(&body);
        assert_eq!(elements.len(), 2);
        match &elements[1] {
            DataElement::Bytes(bytes) => assert_eq!(bytes.bytes(), b"cd"),
            other => panic!("expected bytes, got {other:?}"),
        }
    }

    #[test]
    fn read_failure_leaves_out_unchanged() {
        let data = FetchAPIRequestBody {
            elements: vec![mojom_bytes(b"ab"), DataElementMojom::Bytes(chromium_mojom::services::network::public::mojom::url_request::DataElementBytes { data: Vec::new() })],
            identifier: 1,
            contains_sensitive_info: false,
        };
        let reject_second = |element: DataElementMojom| -> Option<DataElement> {
            let first = matches!(element, DataElementMojom::Bytes(ref b) if b.data == b"ab");
            if first {
                read_bytes_only(element)
            } else {
                None
            }
        };
        let previous = Some(Rc::new(ResourceRequestBody::default()));
        let mut out = previous.clone();
        assert!(!read_fetch_api_request_body(data, &reject_second, &mut out));
        assert!(Rc::ptr_eq(
            out.as_ref().expect("unchanged"),
            previous.as_ref().expect("set")
        ));
    }
}
