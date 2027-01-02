// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `data_transfer_endpoint_unittest.cc`.

use super::*;

const EXAMPLE1_URL: &str = "https://wwww.example1.com";
const EXAMPLE2_URL: &str = "https://wwww.example2.com";

fn url(spec: &str) -> GURL {
    url_parse_s1::gurl(spec)
}

fn options(notify_if_restricted: bool, off_the_record: bool) -> DataTransferEndpointOptions {
    DataTransferEndpointOptions {
        notify_if_restricted,
        off_the_record,
    }
}

#[test]
fn clone() {
    let original1 =
        DataTransferEndpoint::from_type(EndpointType::ClipboardHistory, options(true, false));
    let clone1 = original1.clone();
    assert_eq!(original1.endpoint_type(), clone1.endpoint_type());
    assert_eq!(
        original1.notify_if_restricted(),
        clone1.notify_if_restricted()
    );

    let original2 = DataTransferEndpoint::from_url(url(EXAMPLE1_URL), options(false, true));
    let clone2 = original2.clone();
    assert_eq!(original2.endpoint_type(), clone2.endpoint_type());
    assert_eq!(original2.get_url(), clone2.get_url());
    assert_eq!(original2.off_the_record(), clone2.off_the_record());
    assert_eq!(
        original2.notify_if_restricted(),
        clone2.notify_if_restricted()
    );
}

#[test]
fn equal() {
    let default_endpoint1 =
        DataTransferEndpoint::from_type(EndpointType::Default, options(true, false));
    let default_endpoint2 =
        DataTransferEndpoint::from_type(EndpointType::Default, options(false, false));
    assert!(default_endpoint1 != default_endpoint2);

    let default_endpoint3 =
        DataTransferEndpoint::from_type(EndpointType::Default, options(true, true));
    let default_endpoint4 =
        DataTransferEndpoint::from_type(EndpointType::Default, options(true, false));
    assert!(default_endpoint3 != default_endpoint4);

    let default_endpoint5 = DataTransferEndpoint::from_type(
        EndpointType::Default,
        DataTransferEndpointOptions::default(),
    );
    assert!(default_endpoint5 == default_endpoint1);
    assert!(default_endpoint5 != default_endpoint2);
    assert!(default_endpoint5 != default_endpoint3);
    assert!(default_endpoint5 == default_endpoint4);

    let url_endpoint1 = DataTransferEndpoint::from_url(url(EXAMPLE1_URL), options(true, true));
    let url_endpoint2 = DataTransferEndpoint::from_url(url(EXAMPLE1_URL), options(true, true));
    let url_endpoint3 = DataTransferEndpoint::from_url(url(EXAMPLE1_URL), options(true, false));
    assert!(url_endpoint1 == url_endpoint2);
    assert!(url_endpoint1 != url_endpoint3);
}

#[test]
fn is_same_url_with() {
    let default_endpoint = DataTransferEndpoint::from_type(
        EndpointType::Default,
        DataTransferEndpointOptions::default(),
    );
    let url_endpoint1 = DataTransferEndpoint::from_url(url(EXAMPLE1_URL), options(false, true));
    let url_endpoint2 = DataTransferEndpoint::from_url(url(EXAMPLE2_URL), options(true, true));
    let url_endpoint3 = DataTransferEndpoint::from_url(url(EXAMPLE1_URL), options(true, false));
    assert!(!url_endpoint2.is_same_url_with(&default_endpoint));
    assert!(!url_endpoint1.is_same_url_with(&url_endpoint2));
    assert!(url_endpoint1.is_same_url_with(&url_endpoint3));
}
