// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/named_mojo_ipc_server/named_mojo_ipc_server_client_util.{h,cc}`,
//! for Linux.
//!
//! The connection itself is made by `mojo::NamedPlatformChannel::ConnectToServer`,
//! which is in the Mojo platform layer, not in any crate. It is the trait
//! [`NamedPlatformChannelConnector`]. The Apple branch, which sends the
//! bootstrap port over Mach messages, is not ported.

/// `mojo::NamedPlatformChannel::ConnectToServer`: connects to the named
/// platform channel of a server, and returns the client's endpoint.
pub trait NamedPlatformChannelConnector {
    /// `mojo::PlatformChannelEndpoint`.
    type Endpoint;

    /// Connects to the server named `server_name`.
    fn connect_to_server(&self, server_name: &str) -> Self::Endpoint;
}

/// The part of `mojo::NamedPlatformChannel::Options` that the client needs on
/// Linux: the server name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientOptions {
    /// `server_name`.
    pub server_name: String,
}

/// `named_mojo_ipc_server::ConnectToServer(const Options&)`.
pub fn connect_to_server<C: NamedPlatformChannelConnector>(
    connector: &C,
    options: &ClientOptions,
) -> C::Endpoint {
    connector.connect_to_server(&options.server_name)
}

/// `named_mojo_ipc_server::ConnectToServer(const ServerName&)`: the options
/// with only the server name set.
pub fn connect_to_server_by_name<C: NamedPlatformChannelConnector>(
    connector: &C,
    server_name: &str,
) -> C::Endpoint {
    connect_to_server(
        connector,
        &ClientOptions {
            server_name: server_name.to_string(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct RecordingConnector {
        names: RefCell<Vec<String>>,
    }

    impl NamedPlatformChannelConnector for RecordingConnector {
        type Endpoint = usize;

        fn connect_to_server(&self, server_name: &str) -> usize {
            self.names.borrow_mut().push(server_name.to_string());
            self.names.borrow().len()
        }
    }

    #[test]
    fn both_overloads_pass_the_server_name() {
        let connector = RecordingConnector {
            names: RefCell::new(Vec::new()),
        };
        let options = ClientOptions {
            server_name: "server".to_string(),
        };
        assert_eq!(connect_to_server(&connector, &options), 1);
        assert_eq!(connect_to_server_by_name(&connector, "other"), 2);
        assert_eq!(
            *connector.names.borrow(),
            vec!["server".to_string(), "other".to_string()]
        );
    }
}
