// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/accept_ch_frame_interceptor.{h,cc}`.
//!
//! The interceptor handles an HTTP/2 or HTTP/3 `ACCEPT_CH` frame. It compares
//! the client hints in the frame with the hints of the request. If a hint is
//! missing, it asks the browser through an `AcceptCHFrameObserver`, and the
//! reply decides whether the request continues.
//!
//! Differences from the C++:
//! - The C++ `url::Origin::Create(url)` needs a [`UrlFunctions`] argument here,
//!   so `on_connected` takes one.
//! - The C++ feature flags are global. Here the interceptor keeps a
//!   [`FeatureList`] that is given when it is made.
//! - The C++ UMA histograms are recorded in a [`Histograms`] given when the
//!   interceptor is made. The trace events are not ported.
//! - `mojo::PendingRemote` has no `is_valid()` here. An observer counts as
//!   bound when it can be bound and its receiver is still open. A closed
//!   receiver counts as unbound at once, while the C++ does so when its
//!   disconnect handler runs in a later task.
//! - The C++ reply callback holds `this` unretained. Here the reply holds a
//!   `Weak` reference to the state, and does nothing once the interceptor is
//!   gone. The C++ drops the reply the same way.
//! - The origin is written to the mojom `Origin` with its scheme and host
//!   as lossy UTF-8. Both are ASCII after normalization.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Instant;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as MojomUnguessableToken;
use chromium_mojom::services::network::public::mojom::accept_ch_frame_observer::AcceptCHFrameObserver;
use chromium_mojom::services::network::public::mojom::web_client_hints_types::WebClientHintsType;
use chromium_mojom::url::mojom::origin::Origin as MojomOrigin;
use net_base_s2::net_error_list::{Error, ERR_IO_PENDING, OK};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use services_network_s2::client_hints::{parse_client_hints_header, CLIENT_HINT_TO_NAME_MAP};
use services_network_s6::features::{
    ACCEPT_CH_FRAME, ACCEPT_CH_FRAME_OFFLOAD_NOT_ALLOWED_HINTS, ACCEPT_CH_OFFLOAD_FOR_SUBFRAME,
    OFFLOAD_ACCEPT_CH_FRAME_CHECK,
};
use services_network_s6::resource_request::EnabledClientHints;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// `AcceptCHFrameInterceptor::NeedsObserverCheckReason`. The values are
/// recorded in UMA, so they are kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NeedsObserverCheckReason {
    /// The case where the observer is not needed.
    NotNeeded = 0,
    NoEnabledClientHints = 1,
    MainFrameOriginMismatch = 2,
    SubframeFeatureDisabled = 3,
    HintNotEnabled = 4,
}

/// The state that the replies and the disconnect handler reach.
struct Shared {
    /// `accept_ch_frame_observer_`. None when unbound, or after a disconnect.
    observer: Option<Remote<dyn AcceptCHFrameObserver>>,
    /// `pending_callback_`: set while a call to the observer is pending.
    pending_callback: Option<CompletionOnceCallback>,
}

/// `AcceptCHFrameInterceptor`: handles the hints of an `ACCEPT_CH` frame.
pub struct AcceptCHFrameInterceptor {
    shared: Rc<RefCell<Shared>>,
    /// The enabled client hints from when the request was created.
    enabled_client_hints: Option<EnabledClientHints>,
    features: FeatureList,
    histograms: Histograms,
}

/// Binds the observer. Returns None if it is not bound, or its receiver is closed.
fn bind_observer(
    pending: PendingRemote<dyn AcceptCHFrameObserver>,
) -> Option<Remote<dyn AcceptCHFrameObserver>> {
    let remote = pending.bind();
    remote.is_connected().then_some(remote)
}

/// `ComputeAcceptCHFrameHints`: parses the frame, and keeps the hints that are
/// not already in `headers`. `ResourceWidth` is left out, since it only applies
/// to images, which do not restart a request.
fn compute_accept_ch_frame_hints(
    accept_ch_frame: &[u8],
    headers: &HttpRequestHeaders,
) -> Vec<WebClientHintsType> {
    let Some(maybe_hints) = parse_client_hints_header(accept_ch_frame) else {
        return Vec::new();
    };
    let mut hints = Vec::new();
    for hint in maybe_hints {
        // ResourceWidth is only for images, which won't trigger a restart.
        if hint == WebClientHintsType::kResourceWidth
            || hint == WebClientHintsType::kResourceWidth_DEPRECATED
        {
            continue;
        }
        // Every hint has a name in the table. A hint without one is skipped.
        let Some((_, name)) = CLIENT_HINT_TO_NAME_MAP
            .iter()
            .find(|(known, _)| *known == hint)
        else {
            continue;
        };
        if !headers.has_header(name.as_bytes()) {
            hints.push(hint);
        }
    }
    hints
}

/// `OriginMojomTraits::Write`: the mojom origin of `origin`.
fn origin_to_mojom(origin: &Origin) -> MojomOrigin {
    let nonce_if_opaque = if origin.opaque() {
        origin.get_nonce_for_testing().map(|token| {
            let token = token.token();
            MojomUnguessableToken {
                high: token.high,
                low: token.low,
            }
        })
    } else {
        None
    };
    MojomOrigin {
        scheme: String::from_utf8_lossy(origin.scheme()).into_owned(),
        host: String::from_utf8_lossy(origin.host()).into_owned(),
        port: origin.port(),
        nonce_if_opaque,
    }
}

/// `OnAcceptCHFrameReceivedReply`: the observer replied with `status`.
fn on_accept_ch_frame_received_reply(
    shared: &RefCell<Shared>,
    histograms: &Histograms,
    call_time: Instant,
    status: i32,
) {
    let micros =
        i64::try_from(Instant::now().duration_since(call_time).as_micros()).unwrap_or(i64::MAX);
    histograms.record("Net.URLLoader.AcceptCH.RoundTripTime", micros);
    histograms.record(
        "Net.URLLoader.AcceptCH.Status",
        i64::from(status).wrapping_neg(),
    );
    let callback = shared.borrow_mut().pending_callback.take();
    let Some(callback) = callback else {
        panic!("CHECK(pending_callback_) failed");
    };
    // The borrow ends first, since the callback may start another call.
    callback(status);
}

/// `OnObserverDisconnected`: the browser closed the observer. The request
/// goes on with `net::OK`, and no restart happens.
fn on_observer_disconnected(shared: &RefCell<Shared>) {
    let (observer, callback) = {
        let mut state = shared.borrow_mut();
        (state.observer.take(), state.pending_callback.take())
    };
    drop(observer);
    if let Some(callback) = callback {
        callback(OK);
    }
}

impl AcceptCHFrameInterceptor {
    /// `MaybeCreate`: returns None if the observer is not bound, or if the
    /// `kAcceptCHFrame` feature is off. Otherwise returns an interceptor.
    pub fn maybe_create(
        accept_ch_frame_observer: PendingRemote<dyn AcceptCHFrameObserver>,
        enabled_client_hints: Option<EnabledClientHints>,
        features: &FeatureList,
        histograms: Histograms,
    ) -> Option<Self> {
        let observer = bind_observer(accept_ch_frame_observer);
        if observer.is_none() || !features.is_enabled(&ACCEPT_CH_FRAME) {
            return None;
        }
        Some(Self::new(
            observer,
            enabled_client_hints,
            features.clone(),
            histograms,
        ))
    }

    /// `CreateForTesting`: makes an interceptor even if the feature is off.
    pub fn create_for_testing(
        accept_ch_frame_observer: PendingRemote<dyn AcceptCHFrameObserver>,
        enabled_client_hints: Option<EnabledClientHints>,
        features: &FeatureList,
        histograms: Histograms,
    ) -> Self {
        Self::new(
            bind_observer(accept_ch_frame_observer),
            enabled_client_hints,
            features.clone(),
            histograms,
        )
    }

    fn new(
        observer: Option<Remote<dyn AcceptCHFrameObserver>>,
        enabled_client_hints: Option<EnabledClientHints>,
        features: FeatureList,
        histograms: Histograms,
    ) -> Self {
        let shared = Rc::new(RefCell::new(Shared {
            observer: None,
            pending_callback: None,
        }));
        if let Some(observer) = observer {
            // The handler holds a `Weak`, so that the state does not own itself.
            let weak: Weak<RefCell<Shared>> = Rc::downgrade(&shared);
            observer.set_disconnect_handler(move || {
                if let Some(shared) = weak.upgrade() {
                    on_observer_disconnected(&shared);
                }
            });
            shared.borrow_mut().observer = Some(observer);
        }
        Self {
            shared,
            enabled_client_hints,
            features,
            histograms,
        }
    }

    /// `OnConnected`: called when the connection is made, with the `ACCEPT_CH`
    /// frame and the headers of the request.
    ///
    /// Returns `net::OK` if no observer call is needed, or if the observer is
    /// gone. Then `callback` is not called. Returns `net::ERR_IO_PENDING` if
    /// the observer was asked. `callback` then runs once, with the reply, or
    /// with `net::OK` if the observer disconnects first.
    ///
    /// # Panics
    ///
    /// Panics if an earlier call that returned `ERR_IO_PENDING` has not run
    /// its callback yet, as the C++ `CHECK` does.
    pub fn on_connected<D: UrlFunctions>(
        &self,
        deps: &D,
        url: &GURL,
        accept_ch_frame: &[u8],
        headers: &HttpRequestHeaders,
        callback: CompletionOnceCallback,
    ) -> Error {
        if accept_ch_frame.is_empty() || !self.is_observer_bound() {
            return OK;
        }
        // Find the client hints in the frame that were not in the request.
        let hints = compute_accept_ch_frame_hints(accept_ch_frame, headers);
        self.histograms.record(
            "Net.URLLoader.AcceptCH.RunObserverCall",
            i64::from(!hints.is_empty()),
        );
        if hints.is_empty() {
            return OK;
        }

        let origin = Origin::create(deps, url);
        let reason = self.needs_observer_check(&origin, &hints);
        self.histograms.record(
            "Net.AcceptCHFrameInterceptor.NeedsObserverCheckReason",
            reason as i64,
        );
        if reason == NeedsObserverCheckReason::NotNeeded {
            return OK;
        }

        // The hints that the request lacks: ask the observer.
        let call_time = Instant::now();
        let weak = Rc::downgrade(&self.shared);
        let histograms = self.histograms.clone();
        let reply = Box::new(move |status: i32| {
            if let Some(shared) = weak.upgrade() {
                on_accept_ch_frame_received_reply(&shared, &histograms, call_time, status);
            }
        });
        {
            let mut shared = self.shared.borrow_mut();
            assert!(
                shared.pending_callback.is_none(),
                "CHECK(!pending_callback_) failed"
            );
            shared.pending_callback = Some(callback);
        }
        let mojom_origin = origin_to_mojom(&origin);
        let shared = self.shared.borrow();
        match shared.observer.as_ref() {
            Some(observer) => {
                observer.call(move |target| {
                    target.on_accept_ch_frame_received(mojom_origin, hints, reply);
                });
                ERR_IO_PENDING
            }
            None => {
                drop(shared);
                // Unreachable: the observer was bound above. The callback is
                // dropped without running, as it is when the pipe closes.
                OK
            }
        }
    }

    /// `NeedsObserverCheckForTesting`.
    pub fn needs_observer_check_for_testing(
        &self,
        origin: &Origin,
        hints: &[WebClientHintsType],
    ) -> NeedsObserverCheckReason {
        self.needs_observer_check(origin, hints)
    }

    /// `IsObserverConnectedForTesting`.
    pub fn is_observer_connected_for_testing(&self) -> bool {
        self.shared
            .borrow()
            .observer
            .as_ref()
            .is_some_and(|observer| observer.is_connected())
    }

    /// `!accept_ch_frame_observer_` in C++, where the handle is reset by the
    /// disconnect handler. Here a closed receiver counts as unbound at once,
    /// since the handler runs in a later task.
    fn is_observer_bound(&self) -> bool {
        self.is_observer_connected_for_testing()
    }

    /// `NeedsObserverCheck`: decides whether the observer must be asked about
    /// `hints`. It is not needed when the hints were enabled when the request
    /// was made, which saves an IPC.
    fn needs_observer_check(
        &self,
        origin: &Origin,
        hints: &[WebClientHintsType],
    ) -> NeedsObserverCheckReason {
        let Some(enabled) = self.enabled_client_hints.as_ref() else {
            return NeedsObserverCheckReason::NoEnabledClientHints;
        };

        // For main frames, the origin must match to use the cached hints.
        if enabled.is_outermost_main_frame && !enabled.origin.is_same_origin_with(origin) {
            return NeedsObserverCheckReason::MainFrameOriginMismatch;
        }
        // For subframes, the optimization is only allowed if the feature is enabled.
        if !enabled.is_outermost_main_frame && !ACCEPT_CH_OFFLOAD_FOR_SUBFRAME.get(&self.features) {
            return NeedsObserverCheckReason::SubframeFeatureDisabled;
        }

        assert!(
            self.features.is_enabled(&OFFLOAD_ACCEPT_CH_FRAME_CHECK),
            "CHECK(base::FeatureList::IsEnabled(kOffloadAcceptCHFrameCheck)) failed"
        );
        // A hint can be offloaded if it is in `hints` (enabled and allowed), or
        // in `not_allowed_hints` (persisted but now disallowed). Any other hint
        // needs the browser process.
        let mut needs_observer_check = false;
        let not_allowed_is_usable = ACCEPT_CH_FRAME_OFFLOAD_NOT_ALLOWED_HINTS.get(&self.features);
        for hint in hints {
            let is_in_hints = enabled.hints.contains(hint);
            let is_in_not_allowed_hints =
                not_allowed_is_usable && enabled.not_allowed_hints.contains(hint);
            let is_valid_for_offload = is_in_hints || is_in_not_allowed_hints;
            if is_in_not_allowed_hints && !is_in_hints {
                self.histograms.record(
                    "Net.AcceptCHFrameInterceptor.OffloadSuccessForNotAllowedHint",
                    *hint as i64,
                );
            }
            if !is_valid_for_offload {
                needs_observer_check = true;
                self.histograms.record(
                    "Net.AcceptCHFrameInterceptor.MismatchClientHint2",
                    *hint as i64,
                );
            }
        }

        if needs_observer_check {
            NeedsObserverCheckReason::HintNotEnabled
        } else {
            NeedsObserverCheckReason::NotNeeded
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::feature::FeatureList;
    use chromium_base::metrics::Histograms;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Receiver};
    use chromium_mojom::services::network::public::mojom::accept_ch_frame_observer::AcceptCHFrameObserver;
    use chromium_mojom::services::network::public::mojom::web_client_hints_types::WebClientHintsType;
    use net_base_s2::net_error_list::{ERR_ABORTED, ERR_IO_PENDING, OK};
    use net_http_s1::http_request_headers::HttpRequestHeaders;
    use services_network_s6::features::{ACCEPT_CH_FRAME, OFFLOAD_ACCEPT_CH_FRAME_CHECK};
    use services_network_s6::resource_request::EnabledClientHints;
    use url_parse_s1::{gurl, Url};
    use url_s3::origin::Origin;

    use super::{AcceptCHFrameInterceptor, NeedsObserverCheckReason};

    /// The reply of an observer call, which the test runs.
    type ReplyCallback = Box<dyn FnOnce(i32)>;

    /// The observer of the tests. It holds the reply of the last call, and
    /// records its disconnection.
    struct HoldingAcceptCHFrameObserver {
        held_callback: RefCell<Option<ReplyCallback>>,
        receiver: RefCell<Option<Receiver<dyn AcceptCHFrameObserver>>>,
        disconnected: Rc<Cell<bool>>,
    }

    impl AcceptCHFrameObserver for HoldingAcceptCHFrameObserver {
        fn on_accept_ch_frame_received(
            &self,
            _origin: chromium_mojom::url::mojom::origin::Origin,
            _accept_ch_frame: Vec<WebClientHintsType>,
            callback: ReplyCallback,
        ) {
            *self.held_callback.borrow_mut() = Some(callback);
        }

        fn clone(&self, _listener: PendingReceiver<dyn AcceptCHFrameObserver>) {}
    }

    impl HoldingAcceptCHFrameObserver {
        fn new() -> Rc<Self> {
            Rc::new(Self {
                held_callback: RefCell::new(None),
                receiver: RefCell::new(None),
                disconnected: Rc::new(Cell::new(false)),
            })
        }

        /// `BindNewPipeAndPassRemote`: the remote goes to the interceptor, and
        /// the receiver stays here.
        fn bind_new_pipe_and_pass_remote(
            self: &Rc<Self>,
            queue: &TaskQueue,
        ) -> PendingRemote<dyn AcceptCHFrameObserver> {
            let (remote, receiver) = bindings::pipe::<dyn AcceptCHFrameObserver>(queue);
            let receiver = receiver.bind(Rc::clone(self) as Rc<dyn AcceptCHFrameObserver>);
            let disconnected = self.disconnected.clone();
            receiver.set_disconnect_handler(move || disconnected.set(true));
            *self.receiver.borrow_mut() = Some(receiver);
            remote
        }

        fn close_receiver(&self) {
            let receiver = self.receiver.borrow_mut().take();
            drop(receiver);
            let callback = self.held_callback.borrow_mut().take();
            drop(callback);
        }

        fn reply(&self, status: i32) {
            let callback = self.held_callback.borrow_mut().take();
            let Some(callback) = callback else {
                panic!("no call is held");
            };
            callback(status);
        }

        fn is_disconnected(&self) -> bool {
            self.disconnected.get()
        }
    }

    /// The fixture: an interceptor, its task queue, and the feature list.
    struct Fixture {
        queue: TaskQueue,
        interceptor: Option<AcceptCHFrameInterceptor>,
        features: FeatureList,
        histograms: Histograms,
    }

    fn offload_features() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&OFFLOAD_ACCEPT_CH_FRAME_CHECK, true);
        features
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                queue: TaskQueue::default(),
                interceptor: None,
                features: offload_features(),
                histograms: Histograms::default(),
            }
        }

        fn initialize(&mut self, enabled_client_hints: Option<EnabledClientHints>) {
            let (remote, _receiver) = bindings::pipe::<dyn AcceptCHFrameObserver>(&self.queue);
            // A closed receiver stands in for the null remote.
            self.interceptor = Some(AcceptCHFrameInterceptor::create_for_testing(
                remote,
                enabled_client_hints,
                &self.features,
                self.histograms.clone(),
            ));
        }

        fn needs_observer_check(
            &self,
            origin: &Origin,
            hints: &[WebClientHintsType],
        ) -> NeedsObserverCheckReason {
            let Some(interceptor) = self.interceptor.as_ref() else {
                panic!("the interceptor is initialized");
            };
            interceptor.needs_observer_check_for_testing(origin, hints)
        }
    }

    fn create_enabled_client_hints(
        origin: &Origin,
        hints: &[WebClientHintsType],
        is_outermost_main_frame: bool,
    ) -> EnabledClientHints {
        EnabledClientHints {
            origin: origin.clone(),
            hints: hints.to_vec(),
            is_outermost_main_frame,
            ..Default::default()
        }
    }

    fn origin_of(deps: &Url, url: &str) -> Origin {
        Origin::create(deps, &gurl(url))
    }

    #[test]
    fn needs_observer_check_null_opt() {
        let deps = Url::default();
        let mut fixture = Fixture::new();
        fixture.initialize(None);
        assert_eq!(
            fixture.needs_observer_check(&origin_of(&deps, "https://a.test/"), &[]),
            NeedsObserverCheckReason::NoEnabledClientHints
        );
    }

    #[test]
    fn needs_observer_check_empty_hints_should_be_false() {
        let deps = Url::default();
        let mut fixture = Fixture::new();
        let origin = origin_of(&deps, "https://a.test/");
        fixture.initialize(Some(create_enabled_client_hints(
            &origin,
            &[WebClientHintsType::kUAArch, WebClientHintsType::kUAWoW64],
            true,
        )));
        assert_eq!(
            fixture.needs_observer_check(&origin, &[]),
            NeedsObserverCheckReason::NotNeeded
        );
    }

    #[test]
    fn needs_observer_check_a_match_hint_should_be_false() {
        let deps = Url::default();
        let mut fixture = Fixture::new();
        let origin = origin_of(&deps, "https://a.test/");
        let test_vector = [WebClientHintsType::kUAArch];
        fixture.initialize(Some(create_enabled_client_hints(
            &origin,
            &test_vector,
            true,
        )));
        assert_eq!(
            fixture.needs_observer_check(&origin, &test_vector),
            NeedsObserverCheckReason::NotNeeded
        );
    }

    #[test]
    fn needs_observer_check_multiple_match_hints_should_be_false() {
        let deps = Url::default();
        let mut fixture = Fixture::new();
        let origin = origin_of(&deps, "https://a.test/");
        let test_vector = [WebClientHintsType::kUAArch, WebClientHintsType::kUAWoW64];
        fixture.initialize(Some(create_enabled_client_hints(
            &origin,
            &test_vector,
            true,
        )));
        assert_eq!(
            fixture.needs_observer_check(&origin, &test_vector),
            NeedsObserverCheckReason::NotNeeded
        );
    }

    #[test]
    fn needs_observer_check_a_mismatch_should_be_true() {
        let deps = Url::default();
        let mut fixture = Fixture::new();
        let origin = origin_of(&deps, "https://a.test/");
        fixture.initialize(Some(create_enabled_client_hints(
            &origin,
            &[WebClientHintsType::kUAArch, WebClientHintsType::kUAWoW64],
            true,
        )));
        assert_eq!(
            fixture.needs_observer_check(&origin, &[WebClientHintsType::kUA]),
            NeedsObserverCheckReason::HintNotEnabled
        );
    }

    #[test]
    fn needs_observer_check_one_of_entries_mismatches_should_be_true() {
        let deps = Url::default();
        let mut fixture = Fixture::new();
        let origin = origin_of(&deps, "https://a.test/");
        fixture.initialize(Some(create_enabled_client_hints(
            &origin,
            &[WebClientHintsType::kUAArch, WebClientHintsType::kUAWoW64],
            true,
        )));
        let test_vector = [WebClientHintsType::kUAArch, WebClientHintsType::kUA];
        assert_eq!(
            fixture.needs_observer_check(&origin, &test_vector),
            NeedsObserverCheckReason::HintNotEnabled
        );
    }

    #[test]
    fn needs_observer_check_different_origin_should_be_true() {
        let deps = Url::default();
        let mut fixture = Fixture::new();
        let origin = origin_of(&deps, "https://a.test/");
        let test_vector = [WebClientHintsType::kUAArch];
        fixture.initialize(Some(create_enabled_client_hints(
            &origin,
            &test_vector,
            true,
        )));
        let other_origin = origin_of(&deps, "https://b.test/");
        assert_eq!(
            fixture.needs_observer_check(&other_origin, &test_vector),
            NeedsObserverCheckReason::MainFrameOriginMismatch
        );
    }

    #[test]
    fn needs_observer_check_not_outermost_main_frame_should_be_true() {
        let deps = Url::default();
        let mut fixture = Fixture::new();
        let origin = origin_of(&deps, "https://a.test/");
        let test_vector = [WebClientHintsType::kUAArch];
        fixture.initialize(Some(create_enabled_client_hints(
            &origin,
            &test_vector,
            false,
        )));
        assert_eq!(
            fixture.needs_observer_check(&origin, &test_vector),
            NeedsObserverCheckReason::SubframeFeatureDisabled
        );
    }

    #[test]
    fn needs_observer_check_subframe_origin_mismatch_without_feature() {
        let deps = Url::default();
        let mut fixture = Fixture::new();
        fixture.features.set_param(
            &OFFLOAD_ACCEPT_CH_FRAME_CHECK,
            "AcceptCHOffloadForSubframe",
            "false",
        );
        let origin = origin_of(&deps, "https://a.test/");
        let test_vector = [WebClientHintsType::kUAArch];
        fixture.initialize(Some(create_enabled_client_hints(
            &origin,
            &test_vector,
            false,
        )));
        let other_origin = origin_of(&deps, "https://b.test/");
        assert_eq!(
            fixture.needs_observer_check(&other_origin, &test_vector),
            NeedsObserverCheckReason::SubframeFeatureDisabled
        );
    }

    #[test]
    fn needs_observer_check_subframe_origin_mismatch_with_feature() {
        let deps = Url::default();
        let mut fixture = Fixture::new();
        fixture.features.set_param(
            &OFFLOAD_ACCEPT_CH_FRAME_CHECK,
            "AcceptCHOffloadForSubframe",
            "true",
        );
        let origin = origin_of(&deps, "https://a.test/");
        let test_vector = [WebClientHintsType::kUAArch];
        fixture.initialize(Some(create_enabled_client_hints(
            &origin,
            &test_vector,
            false,
        )));
        let other_origin = origin_of(&deps, "https://b.test/");
        assert_eq!(
            fixture.needs_observer_check(&other_origin, &test_vector),
            NeedsObserverCheckReason::NotNeeded
        );
    }

    #[test]
    fn needs_observer_check_not_allowed_hint_with_feature() {
        let deps = Url::default();
        let mut fixture = Fixture::new();
        fixture.features.set_param(
            &OFFLOAD_ACCEPT_CH_FRAME_CHECK,
            "AcceptCHFrameOffloadNotAllowedHints",
            "true",
        );
        let origin = origin_of(&deps, "https://a.test/");
        let mut enabled =
            create_enabled_client_hints(&origin, &[WebClientHintsType::kUAArch], true);
        enabled.not_allowed_hints = vec![WebClientHintsType::kUAPlatform];
        fixture.initialize(Some(enabled));

        // A hint that is only in `not_allowed_hints` should be considered enabled.
        assert_eq!(
            fixture.needs_observer_check(&origin, &[WebClientHintsType::kUAPlatform]),
            NeedsObserverCheckReason::NotNeeded
        );

        // A mix of hints from both lists should also be considered enabled.
        assert_eq!(
            fixture.needs_observer_check(
                &origin,
                &[WebClientHintsType::kUAArch, WebClientHintsType::kUAPlatform]
            ),
            NeedsObserverCheckReason::NotNeeded
        );
    }

    #[test]
    fn needs_observer_check_not_allowed_hint_without_feature() {
        let deps = Url::default();
        let mut fixture = Fixture::new();
        fixture.features.set_param(
            &OFFLOAD_ACCEPT_CH_FRAME_CHECK,
            "AcceptCHFrameOffloadNotAllowedHints",
            "false",
        );
        let origin = origin_of(&deps, "https://a.test/");
        let mut enabled =
            create_enabled_client_hints(&origin, &[WebClientHintsType::kUAArch], true);
        enabled.not_allowed_hints = vec![WebClientHintsType::kUAPlatform];
        fixture.initialize(Some(enabled));

        // A hint that is only in `not_allowed_hints` should be a mismatch.
        assert_eq!(
            fixture.needs_observer_check(&origin, &[WebClientHintsType::kUAPlatform]),
            NeedsObserverCheckReason::HintNotEnabled
        );
    }

    /// `base::test::RunUntil`: runs the queue until `condition` holds.
    fn run_until(queue: &TaskQueue, condition: impl Fn() -> bool) -> bool {
        for _ in 0..100 {
            if condition() {
                return true;
            }
            queue.run_until_idle();
        }
        condition()
    }

    #[test]
    fn observer_disconnected_before_on_connected_returns_ok() {
        let deps = Url::default();
        let queue = TaskQueue::default();
        let observer = HoldingAcceptCHFrameObserver::new();
        let remote = observer.bind_new_pipe_and_pass_remote(&queue);
        let interceptor = AcceptCHFrameInterceptor::create_for_testing(
            remote,
            None,
            &offload_features(),
            Histograms::default(),
        );

        observer.close_receiver();
        assert!(run_until(&queue, || !interceptor.is_observer_connected_for_testing()));

        let callback_called = Rc::new(Cell::new(false));
        let callback_called_for_callback = callback_called.clone();
        let result = interceptor.on_connected(
            &deps,
            &gurl("https://a.test/"),
            b"Sec-CH-UA-Arch",
            &HttpRequestHeaders::new(),
            Box::new(move |_| callback_called_for_callback.set(true)),
        );
        assert_eq!(result, OK);
        assert!(!callback_called.get());
    }

    #[test]
    fn observer_disconnected_during_on_connected_runs_callback_with_ok() {
        let deps = Url::default();
        let queue = TaskQueue::default();
        let observer = HoldingAcceptCHFrameObserver::new();
        let remote = observer.bind_new_pipe_and_pass_remote(&queue);
        let interceptor = AcceptCHFrameInterceptor::create_for_testing(
            remote,
            None,
            &offload_features(),
            Histograms::default(),
        );

        let completion = Rc::new(Cell::new(None));
        let completion_for_callback = completion.clone();
        let result = interceptor.on_connected(
            &deps,
            &gurl("https://a.test/"),
            b"Sec-CH-UA-Arch",
            &HttpRequestHeaders::new(),
            Box::new(move |status| completion_for_callback.set(Some(status))),
        );
        assert_eq!(result, ERR_IO_PENDING);

        assert!(run_until(&queue, || observer
            .held_callback
            .borrow()
            .is_some()));
        observer.close_receiver();
        assert!(run_until(&queue, || completion.get().is_some()));
        assert_eq!(completion.get(), Some(OK));
    }

    #[test]
    fn destroyed_while_on_connected_pending_does_not_run_callback() {
        let deps = Url::default();
        let queue = TaskQueue::default();
        let observer = HoldingAcceptCHFrameObserver::new();
        let remote = observer.bind_new_pipe_and_pass_remote(&queue);
        let mut interceptor = Some(AcceptCHFrameInterceptor::create_for_testing(
            remote,
            None,
            &offload_features(),
            Histograms::default(),
        ));

        let callback_called = Rc::new(Cell::new(false));
        let callback_called_for_callback = callback_called.clone();
        let Some(active) = interceptor.as_ref() else {
            panic!("the interceptor exists");
        };
        let result = active.on_connected(
            &deps,
            &gurl("https://a.test/"),
            b"Sec-CH-UA-Arch",
            &HttpRequestHeaders::new(),
            Box::new(move |_| callback_called_for_callback.set(true)),
        );
        assert_eq!(result, ERR_IO_PENDING);

        assert!(run_until(&queue, || observer
            .held_callback
            .borrow()
            .is_some()));
        interceptor = None;
        drop(interceptor);
        assert!(run_until(&queue, || observer.is_disconnected()));
        observer.close_receiver();
        assert!(!callback_called.get());
    }

    #[test]
    fn observer_reply_runs_callback_and_allows_next_on_connected() {
        let deps = Url::default();
        let queue = TaskQueue::default();
        let observer = HoldingAcceptCHFrameObserver::new();
        let remote = observer.bind_new_pipe_and_pass_remote(&queue);
        let interceptor = AcceptCHFrameInterceptor::create_for_testing(
            remote,
            None,
            &offload_features(),
            Histograms::default(),
        );

        let first = Rc::new(Cell::new(None));
        let first_for_callback = first.clone();
        assert_eq!(
            interceptor.on_connected(
                &deps,
                &gurl("https://a.test/"),
                b"Sec-CH-UA-Arch",
                &HttpRequestHeaders::new(),
                Box::new(move |status| first_for_callback.set(Some(status))),
            ),
            ERR_IO_PENDING
        );
        assert!(run_until(&queue, || observer
            .held_callback
            .borrow()
            .is_some()));
        observer.reply(OK);
        assert_eq!(first.get(), Some(OK));

        let second = Rc::new(Cell::new(None));
        let second_for_callback = second.clone();
        assert_eq!(
            interceptor.on_connected(
                &deps,
                &gurl("https://a.test/"),
                b"Sec-CH-UA-Arch",
                &HttpRequestHeaders::new(),
                Box::new(move |status| second_for_callback.set(Some(status))),
            ),
            ERR_IO_PENDING
        );
        assert!(run_until(&queue, || observer
            .held_callback
            .borrow()
            .is_some()));
        observer.reply(ERR_ABORTED);
        assert_eq!(second.get(), Some(ERR_ABORTED));
    }

    #[test]
    fn maybe_create_needs_the_feature() {
        let queue = TaskQueue::default();
        let observer = HoldingAcceptCHFrameObserver::new();
        let remote = observer.bind_new_pipe_and_pass_remote(&queue);
        let mut features = FeatureList::default();
        features.set_enabled(&ACCEPT_CH_FRAME, false);
        assert!(AcceptCHFrameInterceptor::maybe_create(
            remote,
            None,
            &features,
            Histograms::default()
        )
        .is_none());

        let remote = observer.bind_new_pipe_and_pass_remote(&queue);
        let mut features = FeatureList::default();
        features.set_enabled(&ACCEPT_CH_FRAME, true);
        assert!(AcceptCHFrameInterceptor::maybe_create(
            remote,
            None,
            &features,
            Histograms::default()
        )
        .is_some());
    }
}
