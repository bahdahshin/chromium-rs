// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `notifications::FindsAgent`, from
//! `chrome/browser/notifications/scheduler/public/finds_agent.{h,cc}`.

use url_s2::gurl::GURL;

/// `notifications::FindsAgent`.
pub trait FindsAgent {
    /// Opens the specified URL in a new tab using an intent.
    fn open_notification_url(&self, url: &GURL);
}

/// `FindsAgentDefault`: does nothing when a URL is opened.
#[derive(Debug, Default)]
pub struct FindsAgentDefault;

impl FindsAgent for FindsAgentDefault {
    fn open_notification_url(&self, _url: &GURL) {}
}

/// `FindsAgent::Create()`: the default agent.
pub fn create() -> Box<dyn FindsAgent> {
    Box::new(FindsAgentDefault)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_agent_accepts_any_url() {
        let agent = create();
        agent.open_notification_url(&GURL::default());
    }
}
