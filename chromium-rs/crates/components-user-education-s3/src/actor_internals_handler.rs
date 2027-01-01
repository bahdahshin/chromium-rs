// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/actor/core/internals/browser/actor_internals_handler.h`
//! and `actor_internals_handler.cc`.
//!
//! The handler is the `PageHandler` of the actor internals page. The Mojo
//! bindings are not used here: the remote page is the trait [`Page`], and the
//! calls that the page makes on the handler are methods of
//! [`ActorInternalsHandler`].
//!
//! ## Differences from the C++
//!
//! - The embedder delegate is a `&mut dyn Delegate` that outlives the handler,
//!   so the C++ `CHECK(delegate_)` is not needed.
//! - The journal entry type is the associated type [`Page::JournalEntry`].

/// `actor_internals::ActorInternalsHandler::Delegate`: implemented by the
/// embedder to handle the platform-specific logging.
pub trait Delegate {
    /// Starts trace logging. This presents a file picker to the user.
    fn start_logging(&mut self);

    /// Stops any active trace logging.
    fn stop_logging(&mut self);
}

/// `mojom::Page`: the remote page that the handler sends entries to.
pub trait Page {
    /// The type of a journal entry, `mojom::JournalEntryPtr`.
    type JournalEntry;

    /// `JournalEntryAdded(entry)`.
    fn journal_entry_added(&mut self, entry: Self::JournalEntry);
}

/// `actor_internals::ActorInternalsHandler`.
pub struct ActorInternalsHandler<'a, P: Page> {
    // The remote page, `remote_`.
    remote: P,
    // The delegate creates this handler and outlives it, `delegate_`.
    delegate: &'a mut dyn Delegate,
}

impl<'a, P: Page> ActorInternalsHandler<'a, P> {
    /// `ActorInternalsHandler(page, receiver, delegate)`.
    pub fn new(page: P, delegate: &'a mut dyn Delegate) -> Self {
        Self {
            remote: page,
            delegate,
        }
    }

    /// `OnJournalEntryAdded(entry)`: called by the embedder to show new logs on
    /// the page.
    pub fn on_journal_entry_added(&mut self, entry: P::JournalEntry) {
        self.remote.journal_entry_added(entry);
    }

    /// `PageHandler::StartLogging()`.
    pub fn start_logging(&mut self) {
        self.delegate.start_logging();
    }

    /// `PageHandler::StopLogging()`.
    pub fn stop_logging(&mut self) {
        self.delegate.stop_logging();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct FakeDelegate {
        calls: Vec<&'static str>,
    }

    impl Delegate for FakeDelegate {
        fn start_logging(&mut self) {
            self.calls.push("start");
        }

        fn stop_logging(&mut self) {
            self.calls.push("stop");
        }
    }

    #[derive(Default)]
    struct FakePage {
        entries: Vec<String>,
    }

    impl Page for FakePage {
        type JournalEntry = String;

        fn journal_entry_added(&mut self, entry: String) {
            self.entries.push(entry);
        }
    }

    #[test]
    fn handler_forwards_logging_to_the_delegate() {
        let mut delegate = FakeDelegate::default();
        {
            let mut handler = ActorInternalsHandler::new(FakePage::default(), &mut delegate);
            handler.start_logging();
            handler.stop_logging();
        }
        assert_eq!(vec!["start", "stop"], delegate.calls);
    }

    #[test]
    fn handler_forwards_entries_to_the_page() {
        let mut delegate = FakeDelegate::default();
        let mut handler = ActorInternalsHandler::new(FakePage::default(), &mut delegate);
        handler.on_journal_entry_added("first".to_string());
        handler.on_journal_entry_added("second".to_string());
        assert_eq!(vec!["first", "second"], handler.remote.entries);
    }
}
