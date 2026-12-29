// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/disconnect_window_base.{h,cc}`.
//!
//! The C++ class is a base class of the platform disconnect windows. Here
//! `DisconnectWindowBase` is a value that a platform window embeds. Its
//! methods take `&self`, and the state sits in a shared `Rc`, so that a clone
//! of the handle keeps the window alive during a call. The C++ destructor
//! stops the timers: here the last clone that is dropped does.
//!
//! The C++ `OnCooldownExpired()` virtual method is a hook set with
//! `set_on_cooldown_expired`.
//!
//! The client session control is taken as [`DisconnectSessionControl`], which
//! is the part of `ClientSessionControl` that this class calls. Every
//! `ClientSessionControl` implements it.
//!
//! The C++ keeps the last anchor in a process-wide variable. Here it is per
//! thread, so tests running on several threads do not change each other's
//! anchor.
//!
//! The timers are posted to the `TaskQueue` given to `new`, as `base::OneShotTimer`
//! posts to the current sequence in C++.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use remoting_base_s2::protocol::errors::ErrorCode;
use remoting_base_s2::source_location::SourceLocation;
use remoting_base_s2::source_location_here;
use remoting_base_s3::email_utils::{elide_email, DEFAULT_MAX_EMAIL_LENGTH};
use remoting_host_s2::host_window::HostWindow;
use remoting_host_s9::client_session_control::ClientSessionControl;

/// `DisconnectWindowBase::kToggleCooldown`: the time to wait before another
/// position toggle is allowed.
pub const TOGGLE_COOLDOWN: TimeDelta = TimeDelta::from_secs(3);

/// `DisconnectWindowBase::kMaxRepositionAttempts`: the number of consecutive
/// reposition attempts before the loop guard stops them.
pub const MAX_REPOSITION_ATTEMPTS: i32 = 3;

/// `DisconnectWindowBase::kDisconnectClickedReason`.
pub const DISCONNECT_CLICKED_REASON: &str = "Disconnect button was clicked.";

/// `DisconnectWindowBase::kDisconnectHotkeyReason`.
pub const DISCONNECT_HOTKEY_REASON: &str = "Disconnect hotkey was pressed.";

/// `DisconnectWindowBase::kDisconnectDeletedReason`.
pub const DISCONNECT_DELETED_REASON: &str = "Disconnect window deleted.";

/// `DisconnectWindowBase::kSessionTeardownTimeout`: the time that
/// `disconnect_session_and_await_teardown` waits for the session teardown to
/// destroy the window.
pub const SESSION_TEARDOWN_TIMEOUT: TimeDelta = TimeDelta::from_secs(5);

/// `DisconnectWindowBase::WindowAnchor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowAnchor {
    Bottom,
    Top,
}

thread_local! {
    /// `g_current_anchor`: the anchor that the last toggle selected.
    static CURRENT_ANCHOR: Cell<WindowAnchor> = const { Cell::new(WindowAnchor::Bottom) };
}

/// The part of `base::i18n` that the locale step of `Start` needs: the
/// direction of the UI locale, and the bidi class of a code point. The
/// platform supplies it, because the bidi classes come from ICU.
pub trait LocaleDirection {
    /// `base::i18n::IsRTL()`: whether the UI locale is right-to-left.
    fn is_rtl(&self) -> bool;

    /// Whether the bidi class of `code_point` is strong right-to-left, that is
    /// `U_RIGHT_TO_LEFT` or `U_RIGHT_TO_LEFT_ARABIC`. A lone surrogate code
    /// unit is passed as its own value, and it is left-to-right.
    fn is_strong_rtl_code_point(&self, code_point: u32) -> bool;
}

/// The part of `ClientSessionControl` that the disconnect window calls.
pub trait DisconnectSessionControl {
    /// The authenticated JID of the client session.
    fn session_jid(&self) -> &str;

    /// `ClientSessionControl::DisconnectSession`.
    fn disconnect(&mut self, error: ErrorCode, error_details: &str, location: &SourceLocation);
}

impl<T: ClientSessionControl + ?Sized> DisconnectSessionControl for T {
    fn session_jid(&self) -> &str {
        self.client_jid()
    }

    fn disconnect(&mut self, error: ErrorCode, error_details: &str, location: &SourceLocation) {
        self.disconnect_session(error, error_details, location);
    }
}

/// The state that the timers and the callbacks reach through a `Weak` pointer.
struct Shared {
    task_queue: TaskQueue,
    state: RefCell<State>,
    /// The `OnCooldownExpired` hook of a subclass. Cloned out before it runs.
    on_cooldown_expired: RefCell<Option<Rc<dyn Fn()>>>,
    /// The locale that `start` uses for the locale step, set by
    /// `set_locale_direction`.
    locale: RefCell<Option<Rc<dyn LocaleDirection>>>,
}

struct State {
    client_session_control: Option<Weak<RefCell<dyn DisconnectSessionControl>>>,
    client_jid: String,
    email: String,
    formatted_email: Vec<u16>,
    /// `cooldown_timer_`: the pending task, if the timer is running.
    cooldown_timer: Option<TaskId>,
    /// Set by the first `disconnect_session_and_await_teardown()` call.
    is_awaiting_session_teardown: bool,
    /// `session_teardown_timer_`: the pending task, if the timer is running.
    session_teardown_timer: Option<TaskId>,
    expected_x: Option<i32>,
    expected_y: Option<i32>,
    consecutive_reposition_attempts: i32,
}

impl Drop for Shared {
    /// Stops both timers, as destroying the C++ timers does.
    fn drop(&mut self) {
        let state = self.state.get_mut();
        if let Some(id) = state.cooldown_timer.take() {
            self.task_queue.cancel(id);
        }
        if let Some(id) = state.session_teardown_timer.take() {
            self.task_queue.cancel(id);
        }
    }
}

/// Posts `task` to run after `delay`. The task does nothing once the window is
/// destroyed.
fn post_timer(
    shared: &Rc<Shared>,
    delay: TimeDelta,
    task: impl FnOnce(&Rc<Shared>) + 'static,
) -> TaskId {
    let weak: Weak<Shared> = Rc::downgrade(shared);
    shared.task_queue.post_delayed(delay, move || {
        if let Some(shared) = weak.upgrade() {
            task(&shared);
        }
    })
}

/// `DisconnectWindowBase::HandleCooldownExpired`, and the cooldown timer task.
fn handle_cooldown_expired(shared: &Rc<Shared>) {
    shared.state.borrow_mut().cooldown_timer = None;
    let hook = shared.on_cooldown_expired.borrow().clone();
    if let Some(hook) = hook {
        hook();
    }
}

/// `DisconnectWindowBase::OnSessionTeardownTimeout`.
fn on_session_teardown_timeout(shared: &Rc<Shared>, on_teardown_timeout: Box<dyn FnOnce()>) {
    shared.state.borrow_mut().session_teardown_timer = None;
    eprintln!("Session teardown did not complete within 5 s of a local disconnect request.");
    on_teardown_timeout();
}

/// `base::IsUnicodeWhitespace` for a UTF-16 unit: the whitespace of
/// `strings/whitespace_constants.h`.
fn is_unicode_whitespace(unit: u16) -> bool {
    matches!(
        unit,
        0x09..=0x0D
            | 0x20
            | 0x0085
            | 0x00A0
            | 0x1680
            | 0x2000..=0x200A
            | 0x2028
            | 0x2029
            | 0x202F
            | 0x205F
            | 0x3000
    )
}

/// `base::CollapseWhitespace`: reduces each run of whitespace to one space,
/// removes the whitespace at the ends, and removes runs that contain a line
/// break, if `trim_sequences_with_line_breaks` is set.
fn collapse_whitespace(text: &[u16], trim_sequences_with_line_breaks: bool) -> Vec<u16> {
    const SPACE: u16 = 0x20;
    const LINE_FEED: u16 = 0x0A;
    const CARRIAGE_RETURN: u16 = 0x0D;

    let mut result: Vec<u16> = Vec::with_capacity(text.len());
    // Pretend that a trimmed run of whitespace is open, so that the leading
    // whitespace is trimmed.
    let mut in_whitespace = true;
    let mut already_trimmed = true;
    for &unit in text {
        if is_unicode_whitespace(unit) {
            if !in_whitespace {
                // Reduce all whitespace sequences to a single space.
                in_whitespace = true;
                result.push(SPACE);
            }
            if trim_sequences_with_line_breaks
                && !already_trimmed
                && (unit == LINE_FEED || unit == CARRIAGE_RETURN)
            {
                // A run that contains CR or LF is eliminated entirely.
                already_trimmed = true;
                result.pop();
            }
        } else {
            // Other characters are copied across.
            in_whitespace = false;
            already_trimmed = false;
            result.push(unit);
        }
    }
    if in_whitespace && !already_trimmed {
        // Trailing whitespace is eliminated.
        result.pop();
    }
    result
}

/// `kLeftToRightMark` of `base/i18n/rtl.h`.
const LEFT_TO_RIGHT_MARK: u16 = 0x200E;
/// `kRightToLeftMark` of `base/i18n/rtl.h`.
const RIGHT_TO_LEFT_MARK: u16 = 0x200F;
/// `kLeftToRightEmbeddingMark` of `base/i18n/rtl.h`.
const LEFT_TO_RIGHT_EMBEDDING_MARK: u16 = 0x202A;
/// `kRightToLeftEmbeddingMark` of `base/i18n/rtl.h`.
const RIGHT_TO_LEFT_EMBEDDING_MARK: u16 = 0x202B;
/// `kPopDirectionalFormatting` of `base/i18n/rtl.h`.
const POP_DIRECTIONAL_FORMATTING: u16 = 0x202C;
/// `kLeftToRightOverride` of `base/i18n/rtl.h`.
const LEFT_TO_RIGHT_OVERRIDE: u16 = 0x202D;
/// `kRightToLeftOverride` of `base/i18n/rtl.h`.
const RIGHT_TO_LEFT_OVERRIDE: u16 = 0x202E;

/// `EnsureTerminatedDirectionalFormatting`: appends a pop-directional mark for
/// each embedding or override mark that is not yet closed.
fn ensure_terminated_directional_formatting(text: &mut Vec<u16>) {
    let mut count = 0usize;
    for &unit in text.iter() {
        if matches!(
            unit,
            LEFT_TO_RIGHT_EMBEDDING_MARK
                | RIGHT_TO_LEFT_EMBEDDING_MARK
                | LEFT_TO_RIGHT_OVERRIDE
                | RIGHT_TO_LEFT_OVERRIDE
        ) {
            count += 1;
        } else if unit == POP_DIRECTIONAL_FORMATTING && count > 0 {
            count -= 1;
        }
    }
    for _ in 0..count {
        text.push(POP_DIRECTIONAL_FORMATTING);
    }
}

/// `base::i18n::StringContainsStrongRTLChars`: whether `text` has a strong
/// right-to-left code point. Code points are read as `U16_NEXT` reads them, so
/// that a lone surrogate counts as its own code unit.
fn contains_strong_rtl_chars(locale: &dyn LocaleDirection, text: &[u16]) -> bool {
    let mut position = 0usize;
    while position < text.len() {
        let unit = text[position];
        let (code_point, width) = match text.get(position + 1) {
            Some(&low) if is_high_surrogate(unit) && is_low_surrogate(low) => {
                let code_point =
                    0x10000 + ((u32::from(unit) - 0xD800) << 10) + (u32::from(low) - 0xDC00);
                (code_point, 2)
            }
            _ => (u32::from(unit), 1),
        };
        if locale.is_strong_rtl_code_point(code_point) {
            return true;
        }
        position += width;
    }
    false
}

fn is_high_surrogate(unit: u16) -> bool {
    (0xD800..=0xDBFF).contains(&unit)
}

fn is_low_surrogate(unit: u16) -> bool {
    (0xDC00..=0xDFFF).contains(&unit)
}

/// `base::i18n::WrapStringWithLTRFormatting`: an LRE mark first, a PDF mark
/// last. Empty text is left alone.
fn wrap_string_with_ltr_formatting(text: &mut Vec<u16>) {
    if text.is_empty() {
        return;
    }
    text.insert(0, LEFT_TO_RIGHT_EMBEDDING_MARK);
    text.push(POP_DIRECTIONAL_FORMATTING);
}

/// `base::i18n::WrapStringWithRTLFormatting`: an RLE mark first, a PDF mark
/// last. Empty text is left alone.
fn wrap_string_with_rtl_formatting(text: &mut Vec<u16>) {
    if text.is_empty() {
        return;
    }
    text.insert(0, RIGHT_TO_LEFT_EMBEDDING_MARK);
    text.push(POP_DIRECTIONAL_FORMATTING);
}

/// `base::i18n::AdjustStringForLocaleDirection`, the version of the systems
/// other than Windows. It returns whether it changed the text. Text that has
/// strong right-to-left characters is wrapped with RTL formatting, and a
/// direction mark is added at both ends. A right-to-left UI with other text is
/// wrapped with LTR formatting. Otherwise the text is left alone.
fn adjust_string_for_locale_direction(locale: &dyn LocaleDirection, text: &mut Vec<u16>) -> bool {
    if text.is_empty() {
        return false;
    }
    let ui_direction_is_rtl = locale.is_rtl();
    let has_rtl_chars = contains_strong_rtl_chars(locale, text);
    let (mark, wrap_with_rtl) = match (ui_direction_is_rtl, has_rtl_chars) {
        (false, true) => (LEFT_TO_RIGHT_MARK, true),
        (true, true) => (RIGHT_TO_LEFT_MARK, true),
        (true, false) => (RIGHT_TO_LEFT_MARK, false),
        (false, false) => return false,
    };
    if wrap_with_rtl {
        wrap_string_with_rtl_formatting(text);
    } else {
        wrap_string_with_ltr_formatting(text);
    }
    text.insert(0, mark);
    text.push(mark);
    true
}

/// `base::i18n::SanitizeUserSuppliedString`: terminates the directional
/// formatting, then adjusts the locale direction if a locale is given.
fn sanitize_user_supplied_string(locale: Option<&dyn LocaleDirection>, text: &mut Vec<u16>) {
    ensure_terminated_directional_formatting(text);
    if let Some(locale) = locale {
        adjust_string_for_locale_direction(locale, text);
    }
}

/// `FormatEmailForDisplay` for an email address, with the default maximum
/// length: the whitespace is collapsed, the email is elided, and the text is
/// sanitized for display. Without a locale the last step is skipped.
fn format_email_for_display(email: &str, locale: Option<&dyn LocaleDirection>) -> Vec<u16> {
    let units: Vec<u16> = email.encode_utf16().collect();
    let collapsed = collapse_whitespace(&units, true);
    let mut result = elide_email(&collapsed, DEFAULT_MAX_EMAIL_LENGTH);
    sanitize_user_supplied_string(locale, &mut result);
    result
}

/// The base of the platform disconnect windows.
///
/// Clones share one window. Dropping the last clone stops the timers.
#[derive(Clone)]
pub struct DisconnectWindowBase {
    shared: Rc<Shared>,
}

impl DisconnectWindowBase {
    /// Creates a window whose timers run on `task_queue`.
    pub fn new(task_queue: TaskQueue) -> Self {
        Self {
            shared: Rc::new(Shared {
                task_queue,
                state: RefCell::new(State {
                    client_session_control: None,
                    client_jid: String::new(),
                    email: String::new(),
                    formatted_email: Vec::new(),
                    cooldown_timer: None,
                    is_awaiting_session_teardown: false,
                    session_teardown_timer: None,
                    expected_x: None,
                    expected_y: None,
                    consecutive_reposition_attempts: 0,
                }),
                on_cooldown_expired: RefCell::new(None),
                locale: RefCell::new(None),
            }),
        }
    }

    /// Sets the locale for the locale step of `start`, which the C++ takes from
    /// the process locale. Until this is called, `start` skips the locale step,
    /// so the formatted email has no direction marks. Call it before `start`.
    pub fn set_locale_direction(&self, locale: Rc<dyn LocaleDirection>) {
        *self.shared.locale.borrow_mut() = Some(locale);
    }

    /// Sets the `OnCooldownExpired` hook. The hook runs when the toggle
    /// cooldown expires. The default hook does nothing.
    pub fn set_on_cooldown_expired(&self, hook: Rc<dyn Fn()>) {
        *self.shared.on_cooldown_expired.borrow_mut() = Some(hook);
    }

    /// `DisconnectSession(reason)`: disconnects the session with
    /// `ErrorCode::Ok` if it is still there.
    pub fn disconnect_session(&self, reason: &str) {
        self.disconnect_session_with_error(ErrorCode::Ok, reason);
    }

    /// `DisconnectSession(error, reason)`: disconnects the session if it is
    /// still there, reporting `error` to the client.
    pub fn disconnect_session_with_error(&self, error: ErrorCode, reason: &str) {
        let session = self.shared.state.borrow().client_session_control.clone();
        if let Some(session) = session.and_then(|weak| weak.upgrade()) {
            session
                .borrow_mut()
                .disconnect(error, reason, &source_location_here!());
        }
    }

    /// `DisconnectSessionAndAwaitTeardown`: disconnects the session but leaves
    /// the window's UI in place. If the window still exists
    /// `SESSION_TEARDOWN_TIMEOUT` later, `on_teardown_timeout` runs. Only the
    /// first call has any effect.
    pub fn disconnect_session_and_await_teardown(
        &self,
        reason: &str,
        on_teardown_timeout: Box<dyn FnOnce()>,
    ) {
        // The session's disconnect may destroy the other handles, so this
        // handle keeps the window alive until the method returns.
        let keep_alive = self.clone();
        {
            let mut state = keep_alive.shared.state.borrow_mut();
            if state.is_awaiting_session_teardown {
                return;
            }
            state.is_awaiting_session_teardown = true;
        }
        // Arm the timer before `disconnect_session()`, which may destroy the
        // session and this window.
        let id = post_timer(
            &keep_alive.shared,
            SESSION_TEARDOWN_TIMEOUT,
            move |shared| {
                on_session_teardown_timeout(shared, on_teardown_timeout);
            },
        );
        keep_alive.shared.state.borrow_mut().session_teardown_timer = Some(id);
        keep_alive.disconnect_session(reason);
    }

    /// `ToggleAlignment`: switches between the bottom and the top anchor, and
    /// starts the cooldown if it is not running.
    pub fn toggle_alignment(&self) {
        CURRENT_ANCHOR.with(|anchor| {
            anchor.set(match anchor.get() {
                WindowAnchor::Bottom => WindowAnchor::Top,
                WindowAnchor::Top => WindowAnchor::Bottom,
            });
        });
        let mut state = self.shared.state.borrow_mut();
        state.consecutive_reposition_attempts = 0;
        if state.cooldown_timer.is_none() {
            drop(state);
            let id = post_timer(&self.shared, TOGGLE_COOLDOWN, handle_cooldown_expired);
            self.shared.state.borrow_mut().cooldown_timer = Some(id);
        }
    }

    /// Resets the anchor of all windows of this thread, for tests.
    pub fn reset_current_anchor_for_testing() {
        CURRENT_ANCHOR.with(|anchor| anchor.set(WindowAnchor::Bottom));
    }

    /// `current_anchor()`.
    pub fn current_anchor(&self) -> WindowAnchor {
        CURRENT_ANCHOR.with(Cell::get)
    }

    /// `is_cooldown_active()`: whether the toggle cooldown timer is running.
    pub fn is_cooldown_active(&self) -> bool {
        self.shared.state.borrow().cooldown_timer.is_some()
    }

    /// `client_jid()`: the JID of the client, set by `start`.
    pub fn client_jid(&self) -> String {
        self.shared.state.borrow().client_jid.clone()
    }

    /// `email()`: the JID without its resource part.
    pub fn email(&self) -> String {
        self.shared.state.borrow().email.clone()
    }

    /// `formatted_email()`: the email as UTF-16 code units, for display.
    pub fn formatted_email(&self) -> Vec<u16> {
        self.shared.state.borrow().formatted_email.clone()
    }

    /// `expected_x()`.
    pub fn expected_x(&self) -> Option<i32> {
        self.shared.state.borrow().expected_x
    }

    /// `expected_y()`.
    pub fn expected_y(&self) -> Option<i32> {
        self.shared.state.borrow().expected_y
    }

    /// `consecutive_reposition_attempts()`.
    pub fn consecutive_reposition_attempts(&self) -> i32 {
        self.shared.state.borrow().consecutive_reposition_attempts
    }

    /// `client_session_control()`: the session that `start` was given.
    pub fn client_session_control(&self) -> Option<Weak<RefCell<dyn DisconnectSessionControl>>> {
        self.shared.state.borrow().client_session_control.clone()
    }

    /// `is_awaiting_session_teardown()`.
    pub fn is_awaiting_session_teardown(&self) -> bool {
        self.shared.state.borrow().is_awaiting_session_teardown
    }

    /// `SetExpectedPosition`: the position that the window should have.
    pub fn set_expected_position(&self, x: i32, y: i32) {
        let mut state = self.shared.state.borrow_mut();
        state.expected_x = Some(x);
        state.expected_y = Some(y);
    }

    /// `ShouldRepositionOnDisplacement`: whether the window, now at
    /// `actual_x`, `actual_y`, should be moved back. The loop guard stops it
    /// after `MAX_REPOSITION_ATTEMPTS` consecutive attempts.
    pub fn should_reposition_on_displacement(&self, actual_x: i32, actual_y: i32) -> bool {
        let mut state = self.shared.state.borrow_mut();
        let (Some(expected_x), Some(expected_y)) = (state.expected_x, state.expected_y) else {
            return false;
        };
        if actual_x == expected_x && actual_y == expected_y {
            state.consecutive_reposition_attempts = 0;
            return false;
        }
        if state.consecutive_reposition_attempts < MAX_REPOSITION_ATTEMPTS {
            state.consecutive_reposition_attempts += 1;
            return true;
        }
        false
    }

    /// `ResetRepositionAttempts`.
    pub fn reset_reposition_attempts(&self) {
        self.shared
            .state
            .borrow_mut()
            .consecutive_reposition_attempts = 0;
    }
}

impl HostWindow for DisconnectWindowBase {
    type ClientSessionControl = RefCell<dyn DisconnectSessionControl>;

    /// `Start`: records the session, its JID and its email. Resets the
    /// expected position and the reposition attempts.
    fn start(&mut self, client_session_control: Weak<RefCell<dyn DisconnectSessionControl>>) {
        let Some(session) = client_session_control.upgrade() else {
            debug_assert!(false, "Start needs a live client session control");
            return;
        };
        let jid = session.borrow().session_jid().to_string();
        let email = match jid.find('/') {
            Some(index) => jid[..index].to_string(),
            None => jid.clone(),
        };
        let locale = self.shared.locale.borrow().clone();
        let formatted_email = format_email_for_display(&email, locale.as_deref());
        let mut state = self.shared.state.borrow_mut();
        debug_assert!(state.client_session_control.is_none());
        state.client_session_control = Some(client_session_control);
        state.client_jid = jid;
        state.email = email;
        state.formatted_email = formatted_email;
        state.expected_x = None;
        state.expected_y = None;
        state.consecutive_reposition_attempts = 0;
    }
}

#[cfg(test)]
mod tests;
