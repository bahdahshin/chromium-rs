// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/connect_job_params.{h,cc}`.
//!
//! `ConnectJobParams` holds one of four parameter objects. Those classes
//! (`HttpProxySocketParams`, `SOCKSSocketParams`, `TransportSocketParams` and
//! `SSLSocketParams`) are not ported, so the enum is generic over them.
//!
//! The C++ `scoped_refptr` can be null, so each variant holds an `Option<Rc<_>>`.
//! The C++ default constructor gives a null HTTP proxy parameter.

use std::rc::Rc;

/// `ConnectJobParams`: the parameters of one connect job.
#[derive(Clone, Debug)]
pub enum ConnectJobParams<HttpProxy, Socks, Transport, Ssl> {
    /// `scoped_refptr<HttpProxySocketParams>`.
    HttpProxy(Option<Rc<HttpProxy>>),
    /// `scoped_refptr<SOCKSSocketParams>`.
    Socks(Option<Rc<Socks>>),
    /// `scoped_refptr<TransportSocketParams>`.
    Transport(Option<Rc<Transport>>),
    /// `scoped_refptr<SSLSocketParams>`.
    Ssl(Option<Rc<Ssl>>),
}

impl<HttpProxy, Socks, Transport, Ssl> Default
    for ConnectJobParams<HttpProxy, Socks, Transport, Ssl>
{
    /// `ConnectJobParams()`: the first alternative, which is null.
    fn default() -> Self {
        ConnectJobParams::HttpProxy(None)
    }
}

impl<HttpProxy, Socks, Transport, Ssl> ConnectJobParams<HttpProxy, Socks, Transport, Ssl> {
    /// `ConnectJobParams(scoped_refptr<HttpProxySocketParams>)`.
    pub fn from_http_proxy(params: Option<Rc<HttpProxy>>) -> Self {
        ConnectJobParams::HttpProxy(params)
    }

    /// `ConnectJobParams(scoped_refptr<SOCKSSocketParams>)`.
    pub fn from_socks(params: Option<Rc<Socks>>) -> Self {
        ConnectJobParams::Socks(params)
    }

    /// `ConnectJobParams(scoped_refptr<TransportSocketParams>)`.
    pub fn from_transport(params: Option<Rc<Transport>>) -> Self {
        ConnectJobParams::Transport(params)
    }

    /// `ConnectJobParams(scoped_refptr<SSLSocketParams>)`.
    pub fn from_ssl(params: Option<Rc<Ssl>>) -> Self {
        ConnectJobParams::Ssl(params)
    }

    /// `is_http_proxy()`.
    pub fn is_http_proxy(&self) -> bool {
        matches!(self, ConnectJobParams::HttpProxy(_))
    }

    /// `is_socks()`.
    pub fn is_socks(&self) -> bool {
        matches!(self, ConnectJobParams::Socks(_))
    }

    /// `is_transport()`.
    pub fn is_transport(&self) -> bool {
        matches!(self, ConnectJobParams::Transport(_))
    }

    /// `is_ssl()`.
    pub fn is_ssl(&self) -> bool {
        matches!(self, ConnectJobParams::Ssl(_))
    }

    /// `http_proxy()`. The C++ `std::get` crashes for another alternative. Here
    /// the result is `None` then, as it is for a null parameter.
    pub fn http_proxy(&self) -> Option<&Rc<HttpProxy>> {
        match self {
            ConnectJobParams::HttpProxy(params) => params.as_ref(),
            _ => None,
        }
    }

    /// `socks()`. See [`Self::http_proxy`].
    pub fn socks(&self) -> Option<&Rc<Socks>> {
        match self {
            ConnectJobParams::Socks(params) => params.as_ref(),
            _ => None,
        }
    }

    /// `transport()`. See [`Self::http_proxy`].
    pub fn transport(&self) -> Option<&Rc<Transport>> {
        match self {
            ConnectJobParams::Transport(params) => params.as_ref(),
            _ => None,
        }
    }

    /// `ssl()`. See [`Self::http_proxy`].
    pub fn ssl(&self) -> Option<&Rc<Ssl>> {
        match self {
            ConnectJobParams::Ssl(params) => params.as_ref(),
            _ => None,
        }
    }

    /// `take_http_proxy()`: moves the parameter out. See [`Self::http_proxy`]
    /// for another alternative.
    pub fn take_http_proxy(self) -> Option<Rc<HttpProxy>> {
        match self {
            ConnectJobParams::HttpProxy(params) => params,
            _ => None,
        }
    }

    /// `take_socks()`. See [`Self::take_http_proxy`].
    pub fn take_socks(self) -> Option<Rc<Socks>> {
        match self {
            ConnectJobParams::Socks(params) => params,
            _ => None,
        }
    }

    /// `take_transport()`. See [`Self::take_http_proxy`].
    pub fn take_transport(self) -> Option<Rc<Transport>> {
        match self {
            ConnectJobParams::Transport(params) => params,
            _ => None,
        }
    }

    /// `take_ssl()`. See [`Self::take_http_proxy`].
    pub fn take_ssl(self) -> Option<Rc<Ssl>> {
        match self {
            ConnectJobParams::Ssl(params) => params,
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Params = ConnectJobParams<&'static str, u8, u16, u32>;

    /// The default is a null HTTP proxy parameter, as the C++ variant is.
    #[test]
    fn default_is_null_http_proxy() {
        let params = Params::default();
        assert!(params.is_http_proxy());
        assert!(!params.is_socks());
        assert!(!params.is_transport());
        assert!(!params.is_ssl());
        assert!(params.http_proxy().is_none());
    }

    /// Each constructor selects its alternative, and the accessors return it.
    #[test]
    fn each_alternative() {
        let params = Params::from_socks(Some(Rc::new(7)));
        assert!(params.is_socks());
        assert_eq!(Some(&7), params.socks().map(|p| p.as_ref()));
        assert!(params.http_proxy().is_none());
        assert_eq!(Some(7), params.take_socks().map(|p| *p));

        let params = Params::from_transport(Some(Rc::new(9)));
        assert!(params.is_transport());
        assert_eq!(Some(9), params.take_transport().map(|p| *p));

        let params = Params::from_ssl(None);
        assert!(params.is_ssl());
        assert!(params.take_ssl().is_none());

        let params = Params::from_http_proxy(Some(Rc::new("proxy")));
        assert!(params.is_http_proxy());
        assert_eq!(Some("proxy"), params.take_http_proxy().map(|p| *p));
    }
}
