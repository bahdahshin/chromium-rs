// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/scoped_async_trace.h` and `.cc`.
//!
//! An async trace starts when the object is made, and ends when it is dropped,
//! even if the callback that holds it is destroyed without running. The events
//! go to the trace sink of [`crate::trace`]. Nothing is recorded when the sink
//! has disabled the category.

use crate::trace::{category_enabled, next_global_trace_id, trace_begin, trace_end, TraceTrack};
use std::marker::PhantomData;

/// `TraceCategory`: the categories of the async traces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceCategory {
    Media,
    MediaStream,
    VideoAndImageCapture,
}

impl TraceCategory {
    /// The `Category<category>::Name()` of the C++ code. The two categories
    /// that are disabled by default carry the `disabled-by-default-` prefix.
    pub fn name(self) -> &'static str {
        match self {
            TraceCategory::Media => "media",
            TraceCategory::MediaStream => "disabled-by-default-mediastream",
            TraceCategory::VideoAndImageCapture => "disabled-by-default-video_and_image_capture",
        }
    }
}

/// A type that names one [`TraceCategory`] at compile time. The C++ template
/// parameter is a `TraceCategory` value.
pub trait CategoryMarker {
    const CATEGORY: TraceCategory;
}

/// The `kMedia` category.
pub struct MediaCategory;

impl CategoryMarker for MediaCategory {
    const CATEGORY: TraceCategory = TraceCategory::Media;
}

/// The `kMediaStream` category.
pub struct MediaStreamCategory;

impl CategoryMarker for MediaStreamCategory {
    const CATEGORY: TraceCategory = TraceCategory::MediaStream;
}

/// The `kVideoAndImageCapture` category.
pub struct VideoAndImageCaptureCategory;

impl CategoryMarker for VideoAndImageCaptureCategory {
    const CATEGORY: TraceCategory = TraceCategory::VideoAndImageCapture;
}

/// `TypedScopedAsyncTrace`: an async trace of one category, with nested steps.
///
/// The names must be string literals, as the trace keeps them.
pub struct TypedScopedAsyncTrace<C: CategoryMarker> {
    name: &'static str,
    trace_track: TraceTrack,
    step: Option<Box<TypedScopedAsyncTrace<C>>>,
    _category: PhantomData<C>,
}

impl<C: CategoryMarker> TypedScopedAsyncTrace<C> {
    /// `CreateIfEnabled`: starts the trace if the category is enabled, and
    /// returns `None` otherwise. `name` is the name of the trace.
    pub fn create_if_enabled(name: &'static str) -> Option<Box<Self>> {
        if category_enabled(C::CATEGORY.name()) {
            Some(Box::new(Self::new(name)))
        } else {
            None
        }
    }

    /// The constructor of a new trace, on a track of its own.
    fn new(name: &'static str) -> Self {
        Self::on_track(name, TraceTrack::Id(next_global_trace_id()))
    }

    /// The constructor of a trace on a given track.
    fn on_track(name: &'static str, trace_track: TraceTrack) -> Self {
        trace_begin(C::CATEGORY.name(), name, trace_track, &[]);
        Self {
            name,
            trace_track,
            step: None,
            _category: PhantomData,
        }
    }

    /// `AddStep`: adds a nested step under this trace. The previous step ends
    /// first.
    pub fn add_step(&mut self, step_name: &'static str) {
        // Ends the previous step before the new one starts.
        self.step = None;
        let step = Self::on_track(step_name, self.trace_track);
        self.step = Some(Box::new(step));
    }

    /// The name of the trace.
    pub fn name(&self) -> &'static str {
        self.name
    }
}

impl<C: CategoryMarker> Drop for TypedScopedAsyncTrace<C> {
    /// `~TypedScopedAsyncTrace`: ends the trace. The step, if any, ends after
    /// it, as the C++ member is destroyed after the body of the destructor.
    fn drop(&mut self) {
        trace_end(C::CATEGORY.name(), self.trace_track, &[]);
    }
}

/// `ScopedAsyncTrace`: an async trace of the `media` category.
pub type ScopedAsyncTrace = TypedScopedAsyncTrace<MediaCategory>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trace::{set_trace_sink, TraceSink};
    use std::cell::RefCell;
    use std::rc::Rc;

    /// One recorded event: `begin` or `end`, the name for a begin, and the track.
    type Event = (&'static str, String, TraceTrack);

    struct RecordingSink {
        enabled: bool,
        events: RefCell<Vec<Event>>,
    }

    impl TraceSink for RecordingSink {
        fn category_enabled(&self, _category: &str) -> bool {
            self.enabled
        }

        fn begin(&self, _category: &str, name: &str, track: TraceTrack, _args: &[(&str, &str)]) {
            self.events
                .borrow_mut()
                .push(("begin", name.to_string(), track));
        }

        fn end(&self, _category: &str, track: TraceTrack, _args: &[(&str, &str)]) {
            self.events.borrow_mut().push(("end", String::new(), track));
        }
    }

    fn install(enabled: bool) -> Rc<RecordingSink> {
        let sink = Rc::new(RecordingSink {
            enabled,
            events: RefCell::new(Vec::new()),
        });
        set_trace_sink(Some(sink.clone()));
        sink
    }

    #[test]
    fn category_names_match_the_cpp_names() {
        assert_eq!(TraceCategory::Media.name(), "media");
        assert_eq!(
            TraceCategory::MediaStream.name(),
            "disabled-by-default-mediastream"
        );
        assert_eq!(
            TraceCategory::VideoAndImageCapture.name(),
            "disabled-by-default-video_and_image_capture"
        );
    }

    #[test]
    fn nothing_is_created_when_the_category_is_disabled() {
        let sink = install(false);
        assert!(ScopedAsyncTrace::create_if_enabled("load").is_none());
        assert!(sink.events.borrow().is_empty());
        set_trace_sink(None);
    }

    #[test]
    fn steps_end_in_the_order_of_the_cpp_destructors() {
        let sink = install(true);
        let mut trace = ScopedAsyncTrace::create_if_enabled("parent").expect("enabled");
        let parent_track = trace.trace_track;
        trace.add_step("first");
        trace.add_step("second");
        drop(trace);
        set_trace_sink(None);

        let events = sink.events.borrow();
        let names: Vec<(&str, String)> = events
            .iter()
            .map(|(kind, name, _)| (*kind, name.clone()))
            .collect();
        assert_eq!(
            names,
            vec![
                ("begin", "parent".to_string()),
                ("begin", "first".to_string()),
                ("end", String::new()),
                ("begin", "second".to_string()),
                // The parent ends before its step, as in the C++ destructor.
                ("end", String::new()),
                ("end", String::new()),
            ]
        );
        // The steps share the track of the parent.
        assert_eq!(events[1].2, parent_track);
        assert_eq!(events[3].2, parent_track);
        assert_eq!(events[4].2, parent_track);
    }

    #[test]
    fn each_trace_has_its_own_track() {
        let sink = install(true);
        let first = ScopedAsyncTrace::create_if_enabled("a").expect("enabled");
        let second = ScopedAsyncTrace::create_if_enabled("b").expect("enabled");
        assert_ne!(first.trace_track, second.trace_track);
        drop(first);
        drop(second);
        set_trace_sink(None);
        assert_eq!(sink.events.borrow().len(), 4);
    }
}
