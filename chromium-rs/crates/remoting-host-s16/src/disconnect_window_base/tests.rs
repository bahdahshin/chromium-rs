// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `remoting/host/disconnect_window_base_unittest.cc`. The mock time of
//! the C++ fixture is the mock clock of the `TaskQueue`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use remoting_base_s2::protocol::errors::ErrorCode;
use remoting_base_s2::source_location::SourceLocation;
use remoting_host_s2::host_window::HostWindow;

use super::{
    DisconnectSessionControl, DisconnectWindowBase, LocaleDirection, WindowAnchor,
    MAX_REPOSITION_ATTEMPTS, SESSION_TEARDOWN_TIMEOUT, TOGGLE_COOLDOWN,
};

const TEST_USER_JID: &str =
    "remote.user@gmail.com/chromoting_ftl_11111111-2222-3333-4444-555555555555";

/// A session control that records each disconnect. `FakeClientSessionControl`
/// in C++.
struct FakeSessionControl {
    jid: String,
    /// The `(error, details)` of each disconnect call.
    disconnects: Vec<(ErrorCode, String)>,
    /// Runs after each disconnect call is recorded.
    on_disconnect: Option<Box<dyn FnMut()>>,
}

impl DisconnectSessionControl for FakeSessionControl {
    fn session_jid(&self) -> &str {
        &self.jid
    }

    fn disconnect(&mut self, error: ErrorCode, error_details: &str, _location: &SourceLocation) {
        self.disconnects.push((error, error_details.to_string()));
        if let Some(on_disconnect) = self.on_disconnect.as_mut() {
            on_disconnect();
        }
    }
}

/// Creates a session control with `jid`. The caller keeps the returned `Rc`
/// alive, and the weak pointer is what the window gets.
fn new_session(
    jid: &str,
) -> (
    Rc<RefCell<FakeSessionControl>>,
    Weak<RefCell<dyn DisconnectSessionControl>>,
) {
    let session = Rc::new(RefCell::new(FakeSessionControl {
        jid: jid.to_string(),
        disconnects: Vec::new(),
        on_disconnect: None,
    }));
    let weak = Rc::downgrade(&session) as Weak<RefCell<dyn DisconnectSessionControl>>;
    (session, weak)
}

/// A started window with a session of `TEST_USER_JID`, on a mock-time queue.
struct Fixture {
    queue: TaskQueue,
}

impl Fixture {
    fn new() -> Self {
        DisconnectWindowBase::reset_current_anchor_for_testing();
        Self {
            queue: TaskQueue::default(),
        }
    }

    fn window(&self) -> DisconnectWindowBase {
        DisconnectWindowBase::new(self.queue.clone())
    }

    fn fast_forward(&self, delta: TimeDelta) {
        self.queue.fast_forward_by(delta);
    }
}

fn counter() -> (Rc<Cell<i32>>, Box<dyn FnOnce()>) {
    let count = Rc::new(Cell::new(0));
    let recorded = Rc::clone(&count);
    (count, Box::new(move || recorded.set(recorded.get() + 1)))
}

#[test]
fn initialization_parses_email_and_formats() {
    let fixture = Fixture::new();
    let (_session, weak) = new_session(TEST_USER_JID);
    let mut window = fixture.window();
    window.start(weak);

    assert_eq!(window.client_jid(), TEST_USER_JID);
    assert_eq!(window.email(), "remote.user@gmail.com");
    let formatted: Vec<u16> = "remote.user@gmail.com".encode_utf16().collect();
    assert_eq!(window.formatted_email(), formatted);
    assert_eq!(window.current_anchor(), WindowAnchor::Bottom);
    assert!(!window.is_cooldown_active());
    assert_eq!(window.expected_x(), None);
    assert_eq!(window.expected_y(), None);
    assert_eq!(window.consecutive_reposition_attempts(), 0);
}

#[test]
fn disconnect_session_calls_session_control() {
    let fixture = Fixture::new();
    let (session, weak) = new_session(TEST_USER_JID);
    let mut window = fixture.window();
    window.start(weak);

    window.disconnect_session("Custom disconnect reason");

    let session = session.borrow();
    assert_eq!(
        session.disconnects,
        vec![(ErrorCode::Ok, "Custom disconnect reason".to_string())]
    );
}

#[test]
fn disconnect_session_reports_error_code() {
    let fixture = Fixture::new();
    let (session, weak) = new_session(TEST_USER_JID);
    let mut window = fixture.window();
    window.start(weak);

    window.disconnect_session_with_error(ErrorCode::HostConfigurationError, "Overlay failed");

    let session = session.borrow();
    assert_eq!(
        session.disconnects,
        vec![(
            ErrorCode::HostConfigurationError,
            "Overlay failed".to_string()
        )]
    );
}

#[test]
fn disconnect_session_and_await_teardown_runs_timeout_closure_once() {
    let fixture = Fixture::new();
    let (session, weak) = new_session(TEST_USER_JID);
    let mut window = fixture.window();
    window.start(weak);
    assert!(!window.is_awaiting_session_teardown());

    let (first_timeout_calls, first_closure) = counter();
    let (second_timeout_calls, second_closure) = counter();
    window.disconnect_session_and_await_teardown("Teardown reason", first_closure);
    assert!(window.is_awaiting_session_teardown());

    // Later requests neither disconnect again nor replace the timeout closure.
    window.disconnect_session_and_await_teardown("Second reason", second_closure);
    assert_eq!(session.borrow().disconnects.len(), 1);
    assert_eq!(
        session.borrow().disconnects[0],
        (ErrorCode::Ok, "Teardown reason".to_string())
    );

    fixture.fast_forward(SESSION_TEARDOWN_TIMEOUT - TimeDelta::from_millis(1));
    assert_eq!(first_timeout_calls.get(), 0);
    fixture.fast_forward(TimeDelta::from_millis(1));
    assert_eq!(first_timeout_calls.get(), 1);
    assert_eq!(second_timeout_calls.get(), 0);
    fixture.fast_forward(SESSION_TEARDOWN_TIMEOUT);
    assert_eq!(first_timeout_calls.get(), 1);
    assert_eq!(second_timeout_calls.get(), 0);
}

#[test]
fn destroying_window_before_teardown_timeout_skips_timeout_closure() {
    let fixture = Fixture::new();
    let (session, weak) = new_session(TEST_USER_JID);
    let mut window = fixture.window();
    window.start(weak);
    let (timeout_calls, closure) = counter();
    window.disconnect_session_and_await_teardown("Teardown reason", closure);
    assert_eq!(session.borrow().disconnects.len(), 1);

    // Session teardown destroys the window.
    drop(window);
    fixture.fast_forward(SESSION_TEARDOWN_TIMEOUT);
    assert_eq!(timeout_calls.get(), 0);
}

#[test]
fn disconnect_session_and_await_teardown_handles_synchronous_destruction() {
    let fixture = Fixture::new();
    let (session, weak) = new_session(TEST_USER_JID);
    // The window is in `holder`, which the session's disconnect clears, as
    // session teardown does when it destroys the window.
    let holder: Rc<RefCell<Option<DisconnectWindowBase>>> = Rc::new(RefCell::new(None));
    let mut window = fixture.window();
    window.start(weak);
    *holder.borrow_mut() = Some(window);
    let holder_for_disconnect = Rc::clone(&holder);
    session.borrow_mut().on_disconnect = Some(Box::new(move || {
        holder_for_disconnect.borrow_mut().take();
    }));

    let (timeout_calls, closure) = counter();
    {
        let window = holder.borrow().clone();
        let Some(window) = window else {
            panic!("the window is in the holder");
        };
        window.disconnect_session_and_await_teardown("Teardown reason", closure);
    }
    assert!(holder.borrow().is_none());
    fixture.fast_forward(SESSION_TEARDOWN_TIMEOUT);
    assert_eq!(timeout_calls.get(), 0);
}

#[test]
fn disconnect_session_and_await_teardown_without_session_still_times_out() {
    let fixture = Fixture::new();
    let window = fixture.window();
    let (timeout_calls, closure) = counter();

    window.disconnect_session_and_await_teardown("Teardown reason", closure);
    fixture.fast_forward(SESSION_TEARDOWN_TIMEOUT);
    assert_eq!(timeout_calls.get(), 1);
}

#[test]
fn toggle_alignment_flips_anchor_and_cooldown() {
    let fixture = Fixture::new();
    let (_session, weak) = new_session(TEST_USER_JID);
    let mut window = fixture.window();
    window.start(weak);
    assert_eq!(window.current_anchor(), WindowAnchor::Bottom);
    assert!(!window.is_cooldown_active());

    let cooldown_expired = Rc::new(Cell::new(false));
    let cooldown_expired_for_hook = Rc::clone(&cooldown_expired);
    window.set_on_cooldown_expired(Rc::new(move || cooldown_expired_for_hook.set(true)));

    window.toggle_alignment();
    assert_eq!(window.current_anchor(), WindowAnchor::Top);
    assert!(window.is_cooldown_active());
    assert!(!cooldown_expired.get());

    // Fast-forward time to expire the cooldown.
    fixture.fast_forward(TOGGLE_COOLDOWN);
    assert!(!window.is_cooldown_active());
    assert!(cooldown_expired.get());

    // Toggle back to the bottom.
    window.toggle_alignment();
    assert_eq!(window.current_anchor(), WindowAnchor::Bottom);
}

#[test]
fn displacement_tracking_and_loop_guard() {
    let fixture = Fixture::new();
    let (_session, weak) = new_session(TEST_USER_JID);
    let mut window = fixture.window();
    window.start(weak);
    assert_eq!(window.expected_x(), None);
    assert_eq!(window.expected_y(), None);
    assert!(!window.should_reposition_on_displacement(100, 200));

    window.set_expected_position(100, 200);
    assert_eq!(window.expected_x(), Some(100));
    assert_eq!(window.expected_y(), Some(200));

    // A position that matches the expected coordinates does not trigger a
    // reposition.
    assert!(!window.should_reposition_on_displacement(100, 200));
    assert_eq!(window.consecutive_reposition_attempts(), 0);

    // An external displacement triggers a reposition and counts the attempt.
    assert!(window.should_reposition_on_displacement(150, 250));
    assert_eq!(window.consecutive_reposition_attempts(), 1);
    assert!(window.should_reposition_on_displacement(150, 250));
    assert_eq!(window.consecutive_reposition_attempts(), 2);
    assert!(window.should_reposition_on_displacement(150, 250));
    assert_eq!(window.consecutive_reposition_attempts(), 3);

    // The attempt after MAX_REPOSITION_ATTEMPTS is refused by the loop guard.
    assert_eq!(MAX_REPOSITION_ATTEMPTS, 3);
    assert!(!window.should_reposition_on_displacement(150, 250));
    assert_eq!(window.consecutive_reposition_attempts(), 3);

    // Matching the expected coordinates again resets the counter.
    assert!(!window.should_reposition_on_displacement(100, 200));
    assert_eq!(window.consecutive_reposition_attempts(), 0);

    // A manual reset also resets the counter.
    assert!(window.should_reposition_on_displacement(150, 250));
    assert_eq!(window.consecutive_reposition_attempts(), 1);
    window.reset_reposition_attempts();
    assert_eq!(window.consecutive_reposition_attempts(), 0);

    // Negative coordinates on multi-monitor setups are tracked correctly.
    window.set_expected_position(-1, -1);
    assert_eq!(window.expected_x(), Some(-1));
    assert_eq!(window.expected_y(), Some(-1));
    assert!(!window.should_reposition_on_displacement(-1, -1));
    assert!(window.should_reposition_on_displacement(0, 0));
}

// The collapse and the terminator belong to `FormatEmailForDisplay`, which has
// no C++ unit test in this file. The expected values follow the C++
// `CollapseWhitespaceT` and `EnsureTerminatedDirectionalFormatting` by hand.

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

#[test]
fn collapse_whitespace_reduces_runs_and_trims_the_ends() {
    assert_eq!(
        super::collapse_whitespace(&utf16("  a \t b  "), true),
        utf16("a b")
    );
    // The ideographic space is whitespace too.
    assert_eq!(
        super::collapse_whitespace(&utf16("a\u{3000}b"), true),
        utf16("a b")
    );
    assert_eq!(super::collapse_whitespace(&utf16("   "), true), utf16(""));
}

#[test]
fn collapse_whitespace_eliminates_runs_with_line_breaks_only_when_asked() {
    // With the trim, the run "\r\n" is eliminated and the letters join.
    assert_eq!(
        super::collapse_whitespace(&utf16("x\r\ny"), true),
        utf16("xy")
    );
    // Without it, the run becomes one space.
    assert_eq!(
        super::collapse_whitespace(&utf16("x\r\ny"), false),
        utf16("x y")
    );
}

#[test]
fn ensure_terminated_directional_formatting_closes_open_marks() {
    let mut open = utf16("\u{202A}a");
    super::ensure_terminated_directional_formatting(&mut open);
    assert_eq!(open, utf16("\u{202A}a\u{202C}"));

    // A pop-directional mark without an open mark is not counted.
    let mut closed = utf16("\u{202E}\u{202C}\u{202C}");
    super::ensure_terminated_directional_formatting(&mut closed);
    assert_eq!(closed, utf16("\u{202E}\u{202C}\u{202C}"));
}

/// A locale with a fixed direction. Its bidi classes are the strong
/// right-to-left ones of three scripts: Hebrew letters (U+05D0 to U+05EA),
/// Arabic letters (U+0627 to U+064A) and Adlam (U+1E900 to U+1E95F). Every
/// other code point is left-to-right here.
struct FakeLocale {
    rtl: bool,
}

impl LocaleDirection for FakeLocale {
    fn is_rtl(&self) -> bool {
        self.rtl
    }

    fn is_strong_rtl_code_point(&self, code_point: u32) -> bool {
        (0x05D0..=0x05EA).contains(&code_point)
            || (0x0627..=0x064A).contains(&code_point)
            || (0x1E900..=0x1E95F).contains(&code_point)
    }
}

const LRM: char = '\u{200E}';
const RLM: char = '\u{200F}';
const LRE: char = '\u{202A}';
const RLE: char = '\u{202B}';
const PDF: char = '\u{202C}';

#[test]
fn adjust_string_leaves_ltr_text_in_ltr_locale_alone() {
    let ltr = FakeLocale { rtl: false };
    let mut text = utf16("abc");
    assert!(!super::adjust_string_for_locale_direction(&ltr, &mut text));
    assert_eq!(text, utf16("abc"));

    let mut empty = Vec::new();
    assert!(!super::adjust_string_for_locale_direction(&ltr, &mut empty));
    assert!(empty.is_empty());
}

#[test]
fn adjust_string_wraps_rtl_text_in_ltr_locale_with_ltr_marks() {
    // The text has a strong right-to-left letter: RLE wrapping, and LRM marks
    // at both ends.
    let ltr = FakeLocale { rtl: false };
    let mut text = utf16("\u{05D0}@a");
    assert!(super::adjust_string_for_locale_direction(&ltr, &mut text));
    assert_eq!(text, utf16(&format!("{LRM}{RLE}\u{05D0}@a{PDF}{LRM}")));
}

#[test]
fn adjust_string_wraps_ltr_text_in_rtl_locale_with_rtl_marks() {
    // The text has no strong right-to-left letter, and the UI is right-to-left:
    // LRE wrapping, and RLM marks at both ends.
    let rtl = FakeLocale { rtl: true };
    let mut text = utf16("abc");
    assert!(super::adjust_string_for_locale_direction(&rtl, &mut text));
    assert_eq!(text, utf16(&format!("{RLM}{LRE}abc{PDF}{RLM}")));
}

#[test]
fn adjust_string_wraps_rtl_text_in_rtl_locale_with_rtl_marks() {
    let rtl = FakeLocale { rtl: true };
    let mut text = utf16("\u{05D0}");
    assert!(super::adjust_string_for_locale_direction(&rtl, &mut text));
    assert_eq!(text, utf16(&format!("{RLM}{RLE}\u{05D0}{PDF}{RLM}")));

    let mut empty = Vec::new();
    assert!(!super::adjust_string_for_locale_direction(&rtl, &mut empty));
}

#[test]
fn adjust_string_finds_strong_rtl_code_points_outside_the_bmp() {
    // U+1E900 is a surrogate pair in UTF-16. The pair is one code point.
    let ltr = FakeLocale { rtl: false };
    let mut text = utf16("\u{1E900}");
    assert_eq!(text.len(), 2);
    assert!(super::adjust_string_for_locale_direction(&ltr, &mut text));
    assert_eq!(text, utf16(&format!("{LRM}{RLE}\u{1E900}{PDF}{LRM}")));
}

#[test]
fn adjust_string_treats_lone_surrogates_as_left_to_right() {
    // A lone surrogate code unit is its own code point, and it is not strong
    // right-to-left. A high surrogate that is not followed by a low one does
    // not start a pair either.
    let ltr = FakeLocale { rtl: false };
    let mut lone = vec![0xD83A];
    assert!(!super::adjust_string_for_locale_direction(&ltr, &mut lone));
    assert_eq!(lone, vec![0xD83A]);

    let mut high_then_ascii = utf16("a");
    high_then_ascii.insert(0, 0xD83A);
    assert!(!super::adjust_string_for_locale_direction(
        &ltr,
        &mut high_then_ascii
    ));
}

#[test]
fn start_applies_the_locale_step_when_a_locale_is_set() {
    let fixture = Fixture::new();
    let (_session, weak) = new_session("a@b.com/res");
    let mut window = fixture.window();
    window.set_locale_direction(Rc::new(FakeLocale { rtl: true }));
    window.start(weak);

    assert_eq!(window.email(), "a@b.com");
    assert_eq!(
        window.formatted_email(),
        utf16(&format!("{RLM}{LRE}a@b.com{PDF}{RLM}"))
    );
}

#[test]
fn start_skips_the_locale_step_without_a_locale() {
    let fixture = Fixture::new();
    let (_session, weak) = new_session("a@b.com/res");
    let mut window = fixture.window();
    window.start(weak);

    assert_eq!(window.formatted_email(), utf16("a@b.com"));
}
