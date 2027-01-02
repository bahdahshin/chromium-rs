// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/eche_app_ui/apps_launch_info_provider.{h,cc}`, with its
//! unit test.

use ash_public_s2::eche_connection_status_handler::EcheConnectionStatusHandler;
use chromium_mojom::ash::webui::eche_app_ui::mojom::eche_app::{
    AppStreamLaunchEntryPoint, ConnectionStatus,
};

/// `eche_app::AppsLaunchInfoProvider`: remembers where the app stream was
/// launched from, and the connection status of the last attempt.
///
/// The C++ class keeps a raw pointer to the connection status handler, which
/// the caller owns. Here the provider borrows the handler, so it cannot outlive
/// it.
pub struct AppsLaunchInfoProvider<'a> {
    eche_connection_status_handler: &'a EcheConnectionStatusHandler,
    entry_point: AppStreamLaunchEntryPoint,
    last_connection: ConnectionStatus,
}

impl<'a> AppsLaunchInfoProvider<'a> {
    /// The constructor. The entry point is `UNKNOWN`, and the last connection is
    /// disconnected, until [`Self::set_app_launch_info`] is called.
    pub fn new(connection_handler: &'a EcheConnectionStatusHandler) -> Self {
        Self {
            eche_connection_status_handler: connection_handler,
            entry_point: AppStreamLaunchEntryPoint::UNKNOWN,
            last_connection: ConnectionStatus::kConnectionStatusDisconnected,
        }
    }

    /// `SetAppLaunchInfo`: records the entry point, and the connection status
    /// that the handler shows in the UI now.
    pub fn set_app_launch_info(&mut self, entry_point: AppStreamLaunchEntryPoint) {
        self.entry_point = entry_point;
        self.last_connection = self
            .eche_connection_status_handler
            .connection_status_for_ui();
    }

    /// `GetConnectionStatusFromLastAttempt`.
    pub fn get_connection_status_from_last_attempt(&self) -> ConnectionStatus {
        self.last_connection
    }

    /// `entry_point()`.
    pub fn entry_point(&self) -> AppStreamLaunchEntryPoint {
        self.entry_point
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use std::rc::Rc;

    /// `AppsLaunchInfoProviderTest`. The handler is created in `set_up`, and
    /// the provider borrows it.
    struct Fixture {
        handler: Rc<EcheConnectionStatusHandler>,
    }

    impl Fixture {
        fn set_up() -> Self {
            Self {
                handler: EcheConnectionStatusHandler::new(TaskQueue::default()),
            }
        }

        /// `SetAppLaunchInfo(entry_point, status)`: sets the status of the
        /// handler, then the launch info of the provider.
        fn set_app_launch_info(
            &self,
            provider: &mut AppsLaunchInfoProvider<'_>,
            entry_point: AppStreamLaunchEntryPoint,
            status: ConnectionStatus,
        ) {
            self.handler.set_connection_status_for_ui(status);
            provider.set_app_launch_info(entry_point);
        }
    }

    /// `AppsLaunchInfoProviderTest.SetEntryPoint`.
    #[test]
    fn set_entry_point() {
        let fixture = Fixture::set_up();
        let mut provider = AppsLaunchInfoProvider::new(&fixture.handler);
        assert_eq!(provider.entry_point(), AppStreamLaunchEntryPoint::UNKNOWN);
        assert_eq!(
            provider.get_connection_status_from_last_attempt(),
            ConnectionStatus::kConnectionStatusDisconnected
        );

        fixture.set_app_launch_info(
            &mut provider,
            AppStreamLaunchEntryPoint::NOTIFICATION,
            ConnectionStatus::kConnectionStatusConnecting,
        );
        assert_eq!(
            provider.entry_point(),
            AppStreamLaunchEntryPoint::NOTIFICATION
        );
        assert_eq!(
            provider.get_connection_status_from_last_attempt(),
            ConnectionStatus::kConnectionStatusConnecting
        );

        fixture.set_app_launch_info(
            &mut provider,
            AppStreamLaunchEntryPoint::APPS_LIST,
            ConnectionStatus::kConnectionStatusConnected,
        );
        assert_eq!(provider.entry_point(), AppStreamLaunchEntryPoint::APPS_LIST);
        assert_eq!(
            provider.get_connection_status_from_last_attempt(),
            ConnectionStatus::kConnectionStatusConnected
        );

        fixture.set_app_launch_info(
            &mut provider,
            AppStreamLaunchEntryPoint::RECENT_APPS,
            ConnectionStatus::kConnectionStatusFailed,
        );
        assert_eq!(
            provider.entry_point(),
            AppStreamLaunchEntryPoint::RECENT_APPS
        );
        assert_eq!(
            provider.get_connection_status_from_last_attempt(),
            ConnectionStatus::kConnectionStatusFailed
        );
    }
}
