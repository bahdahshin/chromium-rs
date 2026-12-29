// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/proxy_fallback.{h,cc}`.
//!
//! Decides whether a failed request sent through one proxy chain should be
//! tried again through the next chain in the fallback list.

use net_base_s2::net_error_list::Error;
use net_base_s2::net_errors::*;
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s5::proxy_delegate::ProxyDelegate;

/// Returns true if a failed request issued through `proxy_chain` should be
/// re-tried using the next proxy chain in the fallback list.
///
/// `error` is the error for the request when it was sent through `proxy_chain`.
/// `final_error` is set to the "final" error to report to the caller. It is
/// only written when the delegate does not override the decision, as in C++.
/// `proxy_delegate`, if present, may override the result of this function. See
/// `ProxyDelegate::can_falover_to_next_proxy_override`.
///
/// A chain that is QUIC must consist only of QUIC proxies. The C++ code checks
/// this with a `CHECK`, so a mixed chain panics here.
///
/// # Panics
///
/// Panics if `proxy_chain` has a QUIC proxy and a proxy that is not QUIC.
pub fn can_fallover_to_next_proxy<D: ProxyDelegate + ?Sized>(
    proxy_chain: &ProxyChain,
    error: Error,
    final_error: &mut Error,
    proxy_delegate: Option<&mut D>,
) -> bool {
    if let Some(delegate) = proxy_delegate {
        if let Some(can_fallover) = delegate.can_falover_to_next_proxy_override(proxy_chain, error)
        {
            return can_fallover;
        }
    }

    *final_error = error;

    let proxy_servers = proxy_chain.proxy_servers().unwrap_or(&[]);
    let has_quic_proxy = proxy_servers
        .iter()
        .any(|proxy_server| proxy_server.is_quic());
    if !proxy_chain.is_direct() && has_quic_proxy {
        // The whole chain should be QUIC.
        for proxy_server in proxy_servers {
            assert!(
                proxy_server.is_quic(),
                "a QUIC proxy chain must be all QUIC"
            );
        }
        match error {
            ERR_QUIC_PROTOCOL_ERROR | ERR_QUIC_HANDSHAKE_FAILED | ERR_MSG_TOO_BIG => {
                return true;
            }
            _ => {}
        }
    }

    // A failure to resolve the hostname or any error related to establishing a
    // TCP connection could be grounds for trying a new proxy configuration.
    //
    // Why do this when a hostname cannot be resolved? Some URLs only make sense
    // to proxy servers. The hostname in those URLs might fail to resolve if we
    // are still using a non-proxy config. We need to check if a proxy config
    // now exists that corresponds to a proxy server that could load the URL.
    match error {
        ERR_PROXY_CONNECTION_FAILED
        | ERR_NAME_NOT_RESOLVED
        | ERR_INTERNET_DISCONNECTED
        | ERR_ADDRESS_UNREACHABLE
        | ERR_CONNECTION_CLOSED
        | ERR_CONNECTION_TIMED_OUT
        | ERR_CONNECTION_RESET
        | ERR_CONNECTION_REFUSED
        | ERR_CONNECTION_ABORTED
        | ERR_TIMED_OUT
        | ERR_SOCKS_CONNECTION_FAILED
        // ERR_PROXY_CERTIFICATE_INVALID can happen in the case of trying to talk
        // to a proxy using SSL, and ending up talking to a captive portal that
        // supports SSL instead.
        | ERR_PROXY_CERTIFICATE_INVALID
        // ERR_SSL_PROTOCOL_ERROR can happen when trying to talk SSL to a non-SSL
        // server (like a captive portal).
        | ERR_SSL_PROTOCOL_ERROR
        // ERR_PROXY_DELEGATE_CANCELED_CONNECT_{REQUEST, RESPONSE} are used by
        // ProxyDelegates that rely on a separate entity to decide whether to
        // cancel tunnels being established. In these scenarios the expectation
        // is to always fall onto the next ProxyChain in the list.
        | ERR_PROXY_DELEGATE_CANCELED_CONNECT_REQUEST
        | ERR_PROXY_DELEGATE_CANCELED_CONNECT_RESPONSE => true,
        // A failure while establishing a tunnel through the proxy can fail for
        // reasons related to the request itself (for instance, failing to
        // resolve the hostname of the request) or because of issues with the
        // proxy itself. A ProxyDelegate differentiates the two based on response
        // codes and/or response headers. The delegate signals a
        // destination-related error by returning
        // ERR_PROXY_UNABLE_TO_CONNECT_TO_DESTINATION, which prevents fallback.
        ERR_PROXY_UNABLE_TO_CONNECT_TO_DESTINATION => false,
        // Tunnel connection failures are not considered grounds for fallback.
        // Other browsers similarly don't fallback, and some clients' PAC
        // configurations rely on this for some degree of content blocking. See
        // https://crbug.com/680837 for details.
        ERR_TUNNEL_CONNECTION_FAILED => false,
        // Remap the SOCKS-specific "host unreachable" error to a more generic
        // error code (this way consumers like the link doctor know to substitute
        // their error page).
        //
        // Note that if the host resolving was done by the SOCKS5 proxy, we can't
        // differentiate between a proxy-side "host not found" versus a
        // proxy-side "address unreachable" error, and will report both of these
        // failures as ERR_ADDRESS_UNREACHABLE.
        ERR_SOCKS_CONNECTION_HOST_UNREACHABLE => {
            *final_error = ERR_ADDRESS_UNREACHABLE;
            false
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s2::proxy_chain::ProxyChain as Chain;
    use net_proxy_resolution_s1::proxy_retry_info::ProxyRetryInfoMap;

    /// A ProxyDelegate that records the calls it gets, and returns a fixed
    /// override. The C++ test uses a gMock mock with one expected call.
    struct MockProxyDelegate {
        override_result: Option<bool>,
        calls: Vec<(Chain, Error)>,
    }

    impl MockProxyDelegate {
        fn new(override_result: Option<bool>) -> Self {
            Self {
                override_result,
                calls: Vec::new(),
            }
        }
    }

    impl ProxyDelegate for MockProxyDelegate {
        type RequestHeaders = ();
        type ResponseHeaders = ();
        type ProxyResolutionService = ();

        fn on_resolve_proxy(
            &mut self,
            _url: &url_s2::gurl::GURL,
            _network_anonymization_key: &net_base_s4::network_anonymization_key::NetworkAnonymizationKey,
            _method: &str,
            _proxy_retry_info: &ProxyRetryInfoMap,
            _result: &mut net_proxy_resolution_s1::proxy_info::ProxyInfo,
        ) {
        }

        fn can_falover_to_next_proxy_override(
            &mut self,
            proxy_chain: &Chain,
            net_error: Error,
        ) -> Option<bool> {
            self.calls.push((proxy_chain.clone(), net_error));
            self.override_result
        }

        fn on_fallback(&mut self, _bad_chain: &Chain, _net_error: Error) {}

        fn on_successful_request_after_failures(&mut self, _proxy_retry_info: &ProxyRetryInfoMap) {}

        fn on_before_tunnel_request(
            &mut self,
            _proxy_chain: &Chain,
            _proxy_index: usize,
            _callback: net_base_s5::proxy_delegate::OnBeforeTunnelRequestCallback<()>,
        ) -> Result<(), Error> {
            Ok(())
        }

        fn on_tunnel_headers_received(
            &mut self,
            _proxy_chain: &Chain,
            _proxy_index: usize,
            _response_headers: &(),
            _callback: net_base_s3::completion_once_callback::CompletionOnceCallback,
        ) -> Error {
            OK
        }

        fn set_proxy_resolution_service(&mut self, _service: std::rc::Weak<()>) {}
    }

    #[test]
    fn no_fallback_by_default_proxy_delegate_without_override_no_fallback() {
        let error = ERR_TUNNEL_CONNECTION_FAILED;
        let mut result = error;
        assert!(!can_fallover_to_next_proxy(
            &Chain::direct(),
            error,
            &mut result,
            None::<&mut MockProxyDelegate>,
        ));

        let mut no_override_delegate = MockProxyDelegate::new(None);
        assert!(!can_fallover_to_next_proxy(
            &Chain::direct(),
            error,
            &mut result,
            Some(&mut no_override_delegate),
        ));
        assert_eq!(
            no_override_delegate.calls,
            vec![(Chain::direct(), ERR_TUNNEL_CONNECTION_FAILED)]
        );
    }

    #[test]
    fn no_fallback_by_default_proxy_delegate_override_to_fallback_fallback() {
        let error = ERR_TUNNEL_CONNECTION_FAILED;
        let mut result = error;
        assert!(!can_fallover_to_next_proxy(
            &Chain::direct(),
            error,
            &mut result,
            None::<&mut MockProxyDelegate>,
        ));

        let mut always_fallback_delegate = MockProxyDelegate::new(Some(true));
        assert!(can_fallover_to_next_proxy(
            &Chain::direct(),
            error,
            &mut result,
            Some(&mut always_fallback_delegate),
        ));
        assert_eq!(
            always_fallback_delegate.calls,
            vec![(Chain::direct(), ERR_TUNNEL_CONNECTION_FAILED)]
        );
    }

    #[test]
    fn fallback_by_default_proxy_delegate_without_override_fallback() {
        let error = ERR_PROXY_CONNECTION_FAILED;
        let mut result = error;
        assert!(can_fallover_to_next_proxy(
            &Chain::direct(),
            error,
            &mut result,
            None::<&mut MockProxyDelegate>,
        ));

        let mut no_override_delegate = MockProxyDelegate::new(None);
        assert!(can_fallover_to_next_proxy(
            &Chain::direct(),
            error,
            &mut result,
            Some(&mut no_override_delegate),
        ));
        assert_eq!(
            no_override_delegate.calls,
            vec![(Chain::direct(), ERR_PROXY_CONNECTION_FAILED)]
        );
    }

    #[test]
    fn fallback_by_default_proxy_delegate_override_to_no_fallback_fallback() {
        let error = ERR_PROXY_CONNECTION_FAILED;
        let mut result = error;
        assert!(can_fallover_to_next_proxy(
            &Chain::direct(),
            error,
            &mut result,
            None::<&mut MockProxyDelegate>,
        ));

        let mut always_fallback_delegate = MockProxyDelegate::new(Some(false));
        assert!(!can_fallover_to_next_proxy(
            &Chain::direct(),
            error,
            &mut result,
            Some(&mut always_fallback_delegate),
        ));
        assert_eq!(
            always_fallback_delegate.calls,
            vec![(Chain::direct(), ERR_PROXY_CONNECTION_FAILED)]
        );
    }
}
