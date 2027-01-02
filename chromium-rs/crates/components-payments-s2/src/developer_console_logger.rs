// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/content/developer_console_logger.{h,cc}`.

use std::rc::{Rc, Weak};

use chromium_mojom::third_party::blink::public::mojom::devtools::console_message::ConsoleMessageLevel;
use content_public_s3::render_frame::RenderFrame;
use content_public_s3::web_contents::WebContents;

use crate::error_logger::{ErrorLog, ErrorLogger};

/// Logs messages to the developer console of a `WebContents`, or to stderr
/// when the `WebContents` is gone.
pub struct DeveloperConsoleLogger<W: WebContents + ?Sized> {
    logger: ErrorLogger,
    /// `web_contents_`: a weak pointer, so that the logger does not keep the
    /// `WebContents` alive.
    web_contents: Weak<W>,
}

impl<W> DeveloperConsoleLogger<W>
where
    W: WebContents + ?Sized,
    W::RenderFrameHost: RenderFrame,
{
    /// `DeveloperConsoleLogger(content::WebContents*)`. Takes the weak pointer
    /// that the `WebContents` returns from `get_weak_ptr`.
    pub fn new(web_contents: Weak<W>) -> Self {
        Self {
            logger: ErrorLogger::new(),
            web_contents,
        }
    }

    /// `web_contents()`: the `WebContents` being logged to, while it is alive.
    pub fn web_contents(&self) -> Option<Rc<W>> {
        self.web_contents.upgrade()
    }

    /// `DisableInTest()`, from the `ErrorLogger` base.
    pub fn disable_in_test(&mut self) {
        self.logger.disable_in_test();
    }

    /// Adds `message` to the console of the primary main frame, if there is
    /// one. Otherwise, logs it through the base `ErrorLogger`.
    fn add_message(&self, level: ConsoleMessageLevel, message: &str, fallback: impl FnOnce()) {
        if !self.logger.is_enabled() {
            return;
        }
        match self.web_contents.upgrade() {
            Some(web_contents) => match web_contents.get_primary_main_frame() {
                Some(frame) => frame.add_message_to_console(level, message),
                None => fallback(),
            },
            None => fallback(),
        }
    }
}

impl<W> ErrorLog for DeveloperConsoleLogger<W>
where
    W: WebContents + ?Sized,
    W::RenderFrameHost: RenderFrame,
{
    /// `DeveloperConsoleLogger::Warn`.
    fn warn(&self, warning_message: &str) {
        self.add_message(ConsoleMessageLevel::kWarning, warning_message, || {
            self.logger.warn(warning_message)
        });
    }

    /// `DeveloperConsoleLogger::Error`.
    fn error(&self, error_message: &str) {
        self.add_message(ConsoleMessageLevel::kError, error_message, || {
            self.logger.error(error_message)
        });
    }
}
