// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/recent_app_click_observer.h`: an
//! observer that is told when the user clicks a recent app.

use chromeos_ash_s7::notification::AppMetadata;
use chromium_mojom::ash::webui::eche_app_ui::mojom::eche_app::AppStreamLaunchEntryPoint;

/// `phonehub::RecentAppClickObserver`.
pub trait RecentAppClickObserver {
    /// Called when the user clicks the recent app that has an open action in
    /// PhoneHub.
    fn on_recent_app_clicked(
        &self,
        app_metadata: &AppMetadata,
        entrypoint: AppStreamLaunchEntryPoint,
    );
}
