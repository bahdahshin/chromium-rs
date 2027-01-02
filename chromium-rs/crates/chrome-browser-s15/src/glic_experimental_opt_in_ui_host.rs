// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/experimental_opt_in/glic_experimental_opt_in_ui_host.h`.
//!
//! The Views and Android hosts are implementations of
//! [`GlicExperimentalOptInUiHost`]. The tick clock is passed in, and the
//! histogram sink is the caller's [`Histograms`].

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// `GlicExperimentalOptInUIHost::Delegate`.
pub trait GlicExperimentalOptInUiHostDelegate {
    /// `OnUIClosed(accepted)`.
    fn on_ui_closed(&self, accepted: bool);
}

/// The timing state that the C++ base class keeps for the host: the tick clock
/// and the time that the dialog opened.
pub struct GlicExperimentalOptInUiHostTiming {
    tick_clock: Rc<dyn Clock>,
    dialog_open_time: TimeTicks,
}

impl GlicExperimentalOptInUiHostTiming {
    /// Starts with the clock of the caller. The C++ default is
    /// `base::DefaultTickClock`.
    pub fn new(tick_clock: Rc<dyn Clock>) -> Self {
        Self {
            tick_clock,
            dialog_open_time: TimeTicks::default(),
        }
    }

    /// `SetTickClockForTesting(tick_clock)`.
    pub fn set_tick_clock_for_testing(&mut self, tick_clock: Rc<dyn Clock>) {
        self.tick_clock = tick_clock;
    }

    /// `OnDialogOpened()`: remembers when the dialog opened.
    pub fn on_dialog_opened(&mut self) {
        self.dialog_open_time = self.tick_clock.now_ticks();
    }

    /// `RecordShowDurationOnClose()`: records how long the dialog was open,
    /// as `Glic.ExperimentalTriggering.OptInDialog.ShowDuration` in
    /// milliseconds, and forgets the open time. Nothing is recorded if the
    /// dialog was not opened.
    pub fn record_show_duration_on_close(&mut self, histograms: &Histograms) {
        if !self.dialog_open_time.is_null() {
            let duration: TimeDelta = self.tick_clock.now_ticks() - self.dialog_open_time;
            histograms.record(
                "Glic.ExperimentalTriggering.OptInDialog.ShowDuration",
                duration.in_millis(),
            );
            self.dialog_open_time = TimeTicks::default();
        }
    }
}

/// `GlicExperimentalOptInUIHost`: the interface of the opt-in dialog host.
pub trait GlicExperimentalOptInUiHost {
    /// `content::WebContents`.
    type WebContents: ?Sized;
    /// `views::Widget`, for the Views desktop testing accessors.
    type Widget: ?Sized;
    /// `views::WebView`, for the Views desktop testing accessors.
    type WebView: ?Sized;
    /// The URL of the opt-in page, as `GURL` in C++.
    type Url: ?Sized;

    /// `Show(web_contents)`: shows the opt-in UI over `web_contents`.
    fn show(&mut self, web_contents: &mut Self::WebContents);

    /// `Close(accepted)`: closes the opt-in UI.
    fn close(&mut self, accepted: bool);

    /// `OpenLinkInNewTab(url)`. The default does nothing, as in C++.
    fn open_link_in_new_tab(&mut self, _url: &Self::Url) {}

    /// `GetOrCreateSuitableWebContents()`: a web contents at the target URL,
    /// which the dialog can be shown over.
    fn get_or_create_suitable_web_contents(&mut self) -> &mut Self::WebContents;

    /// `GetWidgetForTesting()`.
    fn get_widget_for_testing(&self) -> Option<&Self::Widget>;

    /// `GetWebViewForTesting()`.
    fn get_web_view_for_testing(&self) -> Option<&Self::WebView>;

    /// The timing state, which holds the tick clock and the open time.
    fn timing(&mut self) -> &mut GlicExperimentalOptInUiHostTiming;
}
