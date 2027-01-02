// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_mode/kiosk_web_contents_observer.{h,cc}`.
//!
//! The C++ class derives from `content::WebContentsObserver`. The base class
//! is [`WebContentsObserverBase`], which holds the observed contents and
//! attaches to them through [`ObservableWebContents`]: the two calls that the
//! base class makes on the contents, `AddObserver` and `RemoveObserver`. The
//! class keeps the base as a field, so dropping it detaches from the contents,
//! as the C++ destructor does through the base destructor.

use chrome_browser_s22::kiosk_app_level_logs_saver::KioskLogMessage;
use chromium_mojom::third_party::blink::public::mojom::devtools::console_message::ConsoleMessageLevel;
use content_public_s3::web_contents_observer::{ObservableWebContents, WebContentsObserverBase};
use std::rc::Rc;

/// `KioskWebContentsObserver::LoggerCallback`: receives each console message.
pub type LoggerCallback = Box<dyn Fn(&KioskLogMessage)>;

/// `chromeos::KioskWebContentsObserver`: forwards the console messages of the
/// kiosk app to the logger.
pub struct KioskWebContentsObserver {
    /// `content::WebContentsObserver`, which holds the observed contents.
    base: WebContentsObserverBase<dyn ObservableWebContents>,
    /// `logger_callback_`.
    logger_callback: LoggerCallback,
}

impl KioskWebContentsObserver {
    /// Creates the observer with the logger for the console messages. It
    /// observes no contents yet.
    #[must_use]
    pub fn new(logger_callback: LoggerCallback) -> Self {
        Self {
            base: WebContentsObserverBase::new(),
            logger_callback,
        }
    }

    /// `KioskWebContentsObserver(web_contents, logger_callback)`: observes
    /// `web_contents`, which may be `None` as the C++ pointer may be null.
    #[must_use]
    pub fn with_web_contents(
        web_contents: Option<&Rc<dyn ObservableWebContents>>,
        logger_callback: LoggerCallback,
    ) -> Self {
        let mut base = WebContentsObserverBase::new();
        base.observe(web_contents);
        Self {
            base,
            logger_callback,
        }
    }

    /// `web_contents()` of the base class: the observed contents, or `None`.
    #[must_use]
    pub fn web_contents(&self) -> Option<Rc<dyn ObservableWebContents>> {
        self.base.web_contents()
    }

    /// `OnDidAddMessageToConsole`: passes the message on to the logger. The
    /// source frame is not used.
    pub fn on_did_add_message_to_console(
        &self,
        log_level: ConsoleMessageLevel,
        message: &[u16],
        line_no: i32,
        source_id: &[u16],
        untrusted_stack_trace: Option<&[u16]>,
    ) {
        let entry = KioskLogMessage::with_location(
            message.to_vec(),
            log_level,
            line_no,
            source_id.to_vec(),
            untrusted_stack_trace.map(<[u16]>::to_vec),
        );
        (self.logger_callback)(&entry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// Records the observers that are added and removed, as the contents do.
    #[derive(Default)]
    struct FakeWebContents {
        added: Cell<u32>,
        removed: Cell<u32>,
    }

    impl ObservableWebContents for FakeWebContents {
        fn add_observer(&self, _observer: content_public_s3::base_stand_ins::ObserverId) {
            self.added.set(self.added.get() + 1);
        }

        fn remove_observer(&self, _observer: content_public_s3::base_stand_ins::ObserverId) {
            self.removed.set(self.removed.get() + 1);
        }
    }

    /// `ShouldSaveLogWhenMessageAddedToConsole`: two console messages, each
    /// one is passed to the logger with its location and severity.
    #[test]
    fn should_save_log_when_message_added_to_console() {
        let received: Rc<RefCell<Vec<KioskLogMessage>>> = Rc::new(RefCell::new(Vec::new()));
        let sink = received.clone();
        let observer = KioskWebContentsObserver::new(Box::new(move |entry| {
            sink.borrow_mut().push(entry.clone());
        }));

        // kDefaultMessage, kDefaultSource, kDefaultLineNumber.
        let default_message = utf16("This is the default message.");
        let default_source =
            utf16("chrome-extension://efdahhfldoeikfglgolhibmdidbnpneo/background.js");
        observer.on_did_add_message_to_console(
            ConsoleMessageLevel::kInfo,
            &default_message,
            0,
            &default_source,
            None,
        );
        let log = received.borrow_mut().remove(0);
        assert_eq!(log.line_no(), Some(0));
        assert_eq!(log.message(), default_message.as_slice());
        assert_eq!(log.source(), Some(default_source.as_slice()));
        assert_eq!(log.untrusted_stack_trace(), None);
        assert_eq!(log.severity(), ConsoleMessageLevel::kInfo);

        // kDefaultMessage2, kDefaultSource2, kDefaultLineNumber2.
        let default_message2 = utf16("This is the second default message");
        let default_source2 = utf16("chrome-extension://bbbbbbbbbbbbbbbbbbbbbbbbb/background.js");
        observer.on_did_add_message_to_console(
            ConsoleMessageLevel::kError,
            &default_message2,
            100,
            &default_source2,
            None,
        );
        let log2 = received.borrow_mut().remove(0);
        assert_eq!(log2.line_no(), Some(100));
        assert_eq!(log2.message(), default_message2.as_slice());
        assert_eq!(log2.source(), Some(default_source2.as_slice()));
        assert_eq!(log2.untrusted_stack_trace(), None);
        assert_eq!(log2.severity(), ConsoleMessageLevel::kError);
        assert!(received.borrow().is_empty());
    }

    /// The constructor observes the contents, and the destructor of the base
    /// class stops observing them.
    #[test]
    fn observes_the_contents_until_it_is_destroyed() {
        let contents = Rc::new(FakeWebContents::default());
        let as_dyn: Rc<dyn ObservableWebContents> = contents.clone();
        let observer = KioskWebContentsObserver::with_web_contents(Some(&as_dyn), Box::new(|_| {}));
        assert_eq!(contents.added.get(), 1);
        assert_eq!(contents.removed.get(), 0);
        assert!(observer.web_contents().is_some());

        drop(observer);
        assert_eq!(contents.added.get(), 1);
        assert_eq!(contents.removed.get(), 1);
    }

    /// A null contents pointer observes nothing.
    #[test]
    fn null_web_contents_observes_nothing() {
        let observer = KioskWebContentsObserver::with_web_contents(None, Box::new(|_| {}));
        assert!(observer.web_contents().is_none());
    }
}
