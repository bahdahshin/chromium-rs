// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/experiences/system_web_apps/types/system_web_app_background_task_info.h`
//! and `.cc`.

use chromium_base::time::TimeDelta;
use url_s2::gurl::GURL;

/// A struct used to configure a periodic background task for a SWA.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemWebAppBackgroundTaskInfo {
    /// The amount of time between each opening of the background url. The url
    /// is opened using the same WebContents, so if the previous task is still
    /// running, it will be closed. You should have at least one of period or
    /// open_immediately set for the task to do anything.
    pub period: Option<TimeDelta>,
    /// The url of the background page to open. This should do one specific
    /// thing. (Probably opening a shared worker, waiting for a response, and
    /// closing)
    pub url: GURL,
    /// A flag to indicate that the task should be opened soon upon user login,
    /// after the SWAs are done installing as opposed to waiting for the first
    /// period to be reached. "Soon" means about 2 minutes, to give the login
    /// time processing a chance to settle down.
    pub open_immediately: bool,
}

impl SystemWebAppBackgroundTaskInfo {
    /// The C++ constructor with arguments. `open_immediately` has the default
    /// `false` in C++.
    pub fn new(period: Option<TimeDelta>, url: GURL, open_immediately: bool) -> Self {
        Self {
            period,
            url,
            open_immediately,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_sets_each_field() {
        let info = SystemWebAppBackgroundTaskInfo::new(
            Some(TimeDelta::from_secs(60)),
            GURL::default(),
            true,
        );
        assert_eq!(info.period, Some(TimeDelta::from_secs(60)));
        assert!(info.open_immediately);
        assert_eq!(info.clone(), info);
    }

    #[test]
    fn default_has_no_period_and_does_not_open_immediately() {
        let info = SystemWebAppBackgroundTaskInfo::default();
        assert_eq!(info.period, None);
        assert!(!info.open_immediately);
    }
}
