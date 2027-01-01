// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/omnibox_internals/logging/logs_page_handler.{h,cc}`.
//!
//! The handler observes the omnibox logger, and forwards every message to the
//! page. The logger keeps `Weak` references to its observers, so the handler is
//! held by its owner and is skipped by the logger after it is dropped. The C++
//! `ScopedObservation` is therefore not needed. The mojo receiver and remote
//! are the traits [`LogsPageHandler`] and [`LogsPage`].

use std::rc::Rc;

use chromium_base::time::Time;
use components_omnibox_s2::logger::{Logger, Observer};

/// `omnibox::logging::mojom::Page`, the remote that the handler calls.
pub trait LogsPage {
    /// `OnLogMessageAdded`.
    #[allow(clippy::too_many_arguments)]
    fn on_log_message_added(
        &self,
        event_time: Time,
        tag: String,
        source_file: String,
        source_line: u32,
        message: String,
        proto_type: Option<String>,
        proto_base64: Option<String>,
    );
}

/// `omnibox::logging::LogsPageHandler`.
pub struct LogsPageHandler {
    page: Rc<dyn LogsPage>,
}

impl LogsPageHandler {
    /// The constructor. Observes the omnibox logger of this thread.
    pub fn new(page: Rc<dyn LogsPage>) -> Rc<Self> {
        let handler = Rc::new(Self { page });
        let observer: Rc<dyn Observer> = handler.clone();
        Logger::get_instance().add_observer(&observer);
        handler
    }
}

impl Observer for LogsPageHandler {
    /// `OnLogMessageAdded`: forwards the message to the page.
    #[allow(clippy::too_many_arguments)]
    fn on_log_message_added(
        &self,
        event_time: Time,
        tag: &str,
        source_file: &str,
        source_line: u32,
        message: &str,
        proto_type: Option<&str>,
        proto_base64: Option<&str>,
    ) {
        self.page.on_log_message_added(
            event_time,
            tag.to_string(),
            source_file.to_string(),
            source_line,
            message.to_string(),
            proto_type.map(str::to_string),
            proto_base64.map(str::to_string),
        );
    }
}
