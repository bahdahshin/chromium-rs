// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/media/session/audio_focus_delegate_default`: the default
//! `AudioFocusDelegate` of a media session, which handles audio focus between
//! the WebContents through the media session service. It also holds
//! `AudioFocusDelegate::Create`, which is defined in the same file.
//!
//! The calls that the C++ class makes on its `MediaSessionImpl` are the trait
//! [`MediaSessionForAudioFocus`]. The binding of the audio focus manager of the
//! media session service (`GetMediaSessionService().BindAudioFocusManager`) is
//! the trait [`MediaSessionService`]. The delegate is owned by the media session,
//! so it holds the session only through a `Weak` reference.
//!
//! The C++ `CHECK_CURRENTLY_ON(BrowserThread::UI)` calls are not made: a
//! delegate is used only on the task queue it was created with.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::task::TaskQueue;
use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Remote};
use chromium_mojom::services::media_session::public::mojom::audio_focus::{
    AudioFocusManager, AudioFocusRequestClient, AudioFocusType,
};
use chromium_mojom::services::media_session::public::mojom::media_session::{
    MediaSession, MediaSessionInfo,
};

use crate::audio_focus_delegate::{AudioFocusDelegate, AudioFocusResult};

/// `media_session::features::kMediaSessionService`. It is enabled by default
/// outside Android.
pub const MEDIA_SESSION_SERVICE: Feature = Feature {
    name: "MediaSessionService",
    enabled_by_default: true,
};

/// The source name that the delegate sends with `SetSource`.
const AUDIO_FOCUS_SOURCE_NAME: &str = "web";

/// The calls that the delegate makes on its `MediaSessionImpl`.
pub trait MediaSessionForAudioFocus {
    /// `audio_focus_group_id()`. `None` for the null token, which the C++ tests
    /// with `!= UnguessableToken::Null()`.
    fn audio_focus_group_id(&self) -> Option<UnguessableToken>;

    /// `GetSourceId()`.
    fn get_source_id(&self) -> UnguessableToken;

    /// `AddRemote()`: a new pipe to the media session.
    fn add_remote(&self) -> PendingRemote<dyn MediaSession>;

    /// `FinishSystemAudioFocusRequest(type, success)`.
    fn finish_system_audio_focus_request(&self, audio_focus_type: AudioFocusType, success: bool);
}

/// `GetMediaSessionService()`, which binds the audio focus manager.
pub trait MediaSessionService {
    /// `BindAudioFocusManager(receiver)`.
    fn bind_audio_focus_manager(&self, receiver: PendingReceiver<dyn AudioFocusManager>);
}

/// The mojom form of a `base::UnguessableToken`, which is the form on the wire.
fn to_mojom_token(
    token: UnguessableToken,
) -> chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken {
    let token = token.token();
    chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken {
        high: token.high,
        low: token.low,
    }
}

/// `AudioFocusDelegateDefault::GetAudioFocusGroupId` without the session
/// override: the group id that is shared by the whole browser. It is created
/// once per process, as the C++ `static` is.
fn shared_audio_focus_group_id() -> UnguessableToken {
    static TOKEN: OnceLock<UnguessableToken> = OnceLock::new();
    *TOKEN.get_or_init(|| UnguessableToken::create(&SystemRandom))
}

/// The state that the replies of the media session service change. The
/// callbacks hold a `Weak` reference to it.
struct State {
    queue: TaskQueue,
    feature_list: FeatureList,
    media_session: Weak<dyn MediaSessionForAudioFocus>,
    media_session_service: Rc<dyn MediaSessionService>,
    /// `session_info_`. `None` until the first `MediaSessionInfoChanged`.
    session_info: Option<MediaSessionInfo>,
    /// `audio_focus_`.
    audio_focus: Option<Remote<dyn AudioFocusManager>>,
    /// `request_client_remote_`.
    request_client: Option<Remote<dyn AudioFocusRequestClient>>,
    /// `audio_focus_type_`.
    audio_focus_type: Option<AudioFocusType>,
}

/// `AudioFocusDelegateDefault`.
pub struct AudioFocusDelegateDefault {
    state: Rc<RefCell<State>>,
    /// `request_id_`. It is created with the delegate and never changes.
    request_id: UnguessableToken,
}

/// Finishes an async audio focus request (`FinishAudioFocusRequest`).
fn finish_audio_focus_request(
    state: &Rc<RefCell<State>>,
    audio_focus_type: AudioFocusType,
    success: bool,
) {
    let session = {
        let mut st = state.borrow_mut();
        // CHECK(request_client_remote_.is_bound()).
        assert!(
            st.request_client.is_some(),
            "FinishAudioFocusRequest without a request client"
        );
        st.audio_focus_type = Some(audio_focus_type);
        st.media_session.upgrade()
    };
    if let Some(session) = session {
        session.finish_system_audio_focus_request(audio_focus_type, success);
    }
}

/// `EnsureServiceConnection`: connects to the audio focus manager of the media
/// session service, unless the connection is there already.
fn ensure_service_connection(state: &Rc<RefCell<State>>) {
    if !state
        .borrow()
        .feature_list
        .is_enabled(&MEDIA_SESSION_SERVICE)
    {
        return;
    }
    if state
        .borrow()
        .audio_focus
        .as_ref()
        .is_some_and(Remote::is_connected)
    {
        return;
    }
    // `audio_focus_.reset()`: the old remote is dropped after the borrow.
    let (old, queue, service) = {
        let mut st = state.borrow_mut();
        (
            st.audio_focus.take(),
            st.queue.clone(),
            Rc::clone(&st.media_session_service),
        )
    };
    drop(old);

    // `GetMediaSessionService().BindAudioFocusManager(...)`.
    let (pending_remote, pending_receiver) = bindings::pipe::<dyn AudioFocusManager>(&queue);
    service.bind_audio_focus_manager(pending_receiver);
    let remote = pending_remote.bind();

    // All media sessions are associated with the browser context, so they can
    // be filtered by it in the UI.
    let session = state.borrow().media_session.upgrade();
    if let Some(session) = session {
        let source_id = session.get_source_id();
        remote.call(move |manager| {
            manager.set_source(
                to_mojom_token(source_id),
                AUDIO_FOCUS_SOURCE_NAME.to_owned(),
            );
        });
    }
    state.borrow_mut().audio_focus = Some(remote);
}

impl AudioFocusDelegateDefault {
    /// `AudioFocusDelegateDefault(media_session)`. `feature_list` is the list of
    /// the browser process, which the C++ reads as a global.
    fn new(
        media_session: Weak<dyn MediaSessionForAudioFocus>,
        queue: TaskQueue,
        feature_list: FeatureList,
        media_session_service: Rc<dyn MediaSessionService>,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                queue,
                feature_list,
                media_session,
                media_session_service,
                session_info: None,
                audio_focus: None,
                request_client: None,
                audio_focus_type: None,
            })),
            request_id: UnguessableToken::create(&SystemRandom),
        }
    }
}

impl AudioFocusDelegate for AudioFocusDelegateDefault {
    fn request_audio_focus(&mut self, audio_focus_type: AudioFocusType) -> AudioFocusResult {
        let state = Rc::clone(&self.state);
        if !state
            .borrow()
            .feature_list
            .is_enabled(&MEDIA_SESSION_SERVICE)
        {
            state.borrow_mut().audio_focus_type = Some(audio_focus_type);
            return AudioFocusResult::Success;
        }

        let existing = state.borrow().request_client.is_some();
        if existing {
            // An existing request: ask for the updated focus type.
            let info = state.borrow().session_info.clone().unwrap_or_default();
            let weak = Rc::downgrade(&state);
            let st = state.borrow();
            if let Some(client) = st.request_client.as_ref() {
                client.call(move |request_client| {
                    request_client.request_audio_focus(
                        info,
                        audio_focus_type,
                        Box::new(move || {
                            if let Some(state) = weak.upgrade() {
                                finish_audio_focus_request(&state, audio_focus_type, true);
                            }
                        }),
                    );
                });
            }
            return AudioFocusResult::Delayed;
        }

        ensure_service_connection(&state);

        // Create a pipe to our media session.
        let session = state.borrow().media_session.upgrade();
        let Some(session) = session else {
            // The media session that owns this delegate is gone.
            return AudioFocusResult::Failed;
        };
        let session_remote = session.add_remote();
        let group_id = session
            .audio_focus_group_id()
            .unwrap_or_else(shared_audio_focus_group_id);

        // `request_client_remote_.BindNewPipeAndPassReceiver()`.
        let queue = state.borrow().queue.clone();
        let (client_remote, client_receiver) =
            bindings::pipe::<dyn AudioFocusRequestClient>(&queue);
        state.borrow_mut().request_client = Some(client_remote.bind());

        let info = state.borrow().session_info.clone().unwrap_or_default();
        let request_id = self.request_id;
        let weak = Rc::downgrade(&state);
        if let Some(manager) = state.borrow().audio_focus.as_ref() {
            manager.call(move |manager| {
                manager.request_grouped_audio_focus(
                    to_mojom_token(request_id),
                    client_receiver,
                    session_remote,
                    info,
                    audio_focus_type,
                    to_mojom_token(group_id),
                    Box::new(move |success| {
                        if let Some(state) = weak.upgrade() {
                            finish_audio_focus_request(&state, audio_focus_type, success);
                        }
                    }),
                );
            });
        }

        // The request is asynchronous.
        AudioFocusResult::Delayed
    }

    fn abandon_audio_focus(&mut self) {
        let (client, manager) = {
            let mut st = self.state.borrow_mut();
            st.audio_focus_type = None;
            let Some(client) = st.request_client.take() else {
                return;
            };
            client.call(|client| client.abandon_audio_focus());
            (Some(client), st.audio_focus.take())
        };
        // `request_client_remote_.reset()` and `audio_focus_.reset()`.
        drop(client);
        drop(manager);
    }

    fn get_current_focus_type(&self) -> Option<AudioFocusType> {
        self.state.borrow().audio_focus_type
    }

    fn media_session_info_changed(&mut self, session_info: Option<&MediaSessionInfo>) {
        // C++: `if (request_client_remote_.is_bound())
        //   request_client_remote_->MediaSessionInfoChanged(session_info.Clone());
        //  session_info_ = session_info.Clone();`
        // A null info is stored as null, and nothing is sent for it, since a
        // mojo struct cannot be sent as null.
        let mut st = self.state.borrow_mut();
        match session_info {
            Some(info) => {
                if let Some(client) = st.request_client.as_ref() {
                    let info = info.clone();
                    client.call(move |client| client.media_session_info_changed(info));
                }
                st.session_info = Some(info.clone());
            }
            None => st.session_info = None,
        }
    }

    fn request_id(&self) -> &UnguessableToken {
        &self.request_id
    }

    fn release_request_id(&mut self) {
        if !self
            .state
            .borrow()
            .feature_list
            .is_enabled(&MEDIA_SESSION_SERVICE)
        {
            return;
        }
        ensure_service_connection(&self.state);
        let request_id = self.request_id;
        if let Some(manager) = self.state.borrow().audio_focus.as_ref() {
            manager.call(move |manager| {
                manager.request_id_released(to_mojom_token(request_id));
            });
        }
    }
}

/// `AudioFocusDelegate::Create(media_session)`: the default implementation.
///
/// `media_session` is the media session that owns the delegate. `queue` is the
/// task queue of the media session, and `feature_list` the features it reads.
pub fn create(
    media_session: Weak<dyn MediaSessionForAudioFocus>,
    queue: TaskQueue,
    feature_list: FeatureList,
    media_session_service: Rc<dyn MediaSessionService>,
) -> Box<dyn AudioFocusDelegate> {
    Box::new(AudioFocusDelegateDefault::new(
        media_session,
        queue,
        feature_list,
        media_session_service,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as MojomToken;
    use chromium_mojom::services::media_session::public::mojom::audio_focus::{
        AudioFocusObserver, AudioFocusRequestState, EnforcementMode,
    };
    use chromium_mojom::services::media_session::public::mojom::media_session::MediaSession as MojomMediaSession;
    use std::cell::Cell;

    /// The media session of the test. It gives pipes that nothing serves, and
    /// records the results of the requests that finish.
    struct Session {
        queue: TaskQueue,
        source: UnguessableToken,
        group: Option<UnguessableToken>,
        finished: RefCell<Vec<(AudioFocusType, bool)>>,
    }

    impl MediaSessionForAudioFocus for Session {
        fn audio_focus_group_id(&self) -> Option<UnguessableToken> {
            self.group
        }

        fn get_source_id(&self) -> UnguessableToken {
            self.source
        }

        fn add_remote(&self) -> PendingRemote<dyn MojomMediaSession> {
            let (remote, _receiver) = bindings::pipe::<dyn MojomMediaSession>(&self.queue);
            remote
        }

        fn finish_system_audio_focus_request(
            &self,
            audio_focus_type: AudioFocusType,
            success: bool,
        ) {
            self.finished.borrow_mut().push((audio_focus_type, success));
        }
    }

    /// The reply callbacks of the requests that the manager got.
    type Replies = RefCell<Vec<Box<dyn FnOnce(bool)>>>;

    /// A client of a request, with the receiver that the manager bound to it.
    type ClientEntry = (Rc<Client>, bindings::Receiver<dyn AudioFocusRequestClient>);

    /// The audio focus manager of the test: it records the calls that the
    /// delegate makes, and keeps the reply callbacks until a test calls them.
    #[derive(Default)]
    struct Manager {
        sources: RefCell<Vec<(MojomToken, String)>>,
        grouped: RefCell<Vec<(MojomToken, AudioFocusType, MojomToken)>>,
        replies: Replies,
        released: RefCell<Vec<MojomToken>>,
        clients: RefCell<Vec<ClientEntry>>,
    }

    /// The client of one request. It records the calls of the delegate.
    #[derive(Default)]
    struct Client {
        calls: RefCell<Vec<String>>,
    }

    impl AudioFocusRequestClient for Client {
        fn request_audio_focus(
            &self,
            _session_info: MediaSessionInfo,
            r#type: AudioFocusType,
            _callback: Box<dyn FnOnce()>,
        ) {
            self.calls.borrow_mut().push(format!("request {type:?}"));
        }

        fn abandon_audio_focus(&self) {
            self.calls.borrow_mut().push("abandon".to_owned());
        }

        fn media_session_info_changed(&self, _session_info: MediaSessionInfo) {
            self.calls.borrow_mut().push("info".to_owned());
        }
    }

    impl AudioFocusManager for Manager {
        fn request_audio_focus(
            &self,
            _client: bindings::PendingReceiver<dyn AudioFocusRequestClient>,
            _session: PendingRemote<dyn MojomMediaSession>,
            _session_info: MediaSessionInfo,
            _type: AudioFocusType,
            _callback: Box<dyn FnOnce(MojomToken)>,
        ) {
            unreachable!("the delegate never makes this call");
        }

        fn request_grouped_audio_focus(
            &self,
            request_id: MojomToken,
            client: bindings::PendingReceiver<dyn AudioFocusRequestClient>,
            _session: PendingRemote<dyn MojomMediaSession>,
            _session_info: MediaSessionInfo,
            r#type: AudioFocusType,
            group_id: MojomToken,
            callback: Box<dyn FnOnce(bool)>,
        ) {
            self.grouped
                .borrow_mut()
                .push((request_id, r#type, group_id));
            let recorder = Rc::new(Client::default());
            let receiver = client.bind(recorder.clone());
            self.clients.borrow_mut().push((recorder, receiver));
            self.replies.borrow_mut().push(callback);
        }

        fn get_focus_requests(&self, _callback: Box<dyn FnOnce(Vec<AudioFocusRequestState>)>) {}

        fn add_observer(&self, _observer: PendingRemote<dyn AudioFocusObserver>) {}

        fn set_source(&self, identity: MojomToken, name: String) {
            self.sources.borrow_mut().push((identity, name));
        }

        fn set_enforcement_mode(&self, _mode: EnforcementMode) {}

        fn add_source_observer(
            &self,
            _source_id: MojomToken,
            _observer: PendingRemote<dyn AudioFocusObserver>,
        ) {
        }

        fn get_source_focus_requests(
            &self,
            _source_id: MojomToken,
            _callback: Box<dyn FnOnce(Vec<AudioFocusRequestState>)>,
        ) {
        }

        fn request_id_released(&self, request_id: MojomToken) {
            self.released.borrow_mut().push(request_id);
        }

        fn start_ducking_all_audio(&self, _exempted_request_id: Option<MojomToken>) {}

        fn stop_ducking_all_audio(&self) {}

        fn flush_for_testing(&self, _callback: Box<dyn FnOnce()>) {}
    }

    /// The media session service of the test. It binds the manager, and counts
    /// the bindings.
    struct Service {
        manager: Rc<Manager>,
        bound: Cell<usize>,
        receivers: RefCell<Vec<bindings::Receiver<dyn AudioFocusManager>>>,
    }

    impl MediaSessionService for Service {
        fn bind_audio_focus_manager(&self, receiver: PendingReceiver<dyn AudioFocusManager>) {
            self.bound.set(self.bound.get() + 1);
            let manager: Rc<dyn AudioFocusManager> = self.manager.clone();
            self.receivers.borrow_mut().push(receiver.bind(manager));
        }
    }

    struct Fixture {
        queue: TaskQueue,
        session: Rc<Session>,
        manager: Rc<Manager>,
        service: Rc<Service>,
    }

    fn fixture(group: Option<UnguessableToken>) -> Fixture {
        let queue = TaskQueue::default();
        let manager = Rc::new(Manager::default());
        let service = Rc::new(Service {
            manager: Rc::clone(&manager),
            bound: Cell::new(0),
            receivers: RefCell::default(),
        });
        let session = Rc::new(Session {
            queue: queue.clone(),
            source: UnguessableToken::deserialize(3, 4).unwrap_or_else(|| unreachable!()),
            group,
            finished: RefCell::default(),
        });
        Fixture {
            queue,
            session,
            manager,
            service,
        }
    }

    fn delegate(f: &Fixture, features: FeatureList) -> Box<dyn AudioFocusDelegate> {
        let as_dyn: Rc<dyn MediaSessionForAudioFocus> = f.session.clone();
        let session = Rc::downgrade(&as_dyn);
        let service: Rc<dyn MediaSessionService> = f.service.clone();
        create(session, f.queue.clone(), features, service)
    }

    fn enabled() -> FeatureList {
        FeatureList::default()
    }

    fn disabled() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&MEDIA_SESSION_SERVICE, false);
        features
    }

    #[test]
    fn with_the_feature_off_the_focus_is_granted_at_once() {
        let f = fixture(None);
        let mut d = delegate(&f, disabled());
        assert_eq!(
            AudioFocusResult::Success,
            d.request_audio_focus(AudioFocusType::kGainTransient)
        );
        assert_eq!(
            Some(AudioFocusType::kGainTransient),
            d.get_current_focus_type()
        );
        f.queue.run_until_idle();
        assert_eq!(0, f.service.bound.get());
        assert!(f.manager.grouped.borrow().is_empty());
    }

    #[test]
    fn a_first_request_is_grouped_with_the_group_of_the_session() {
        let group = UnguessableToken::deserialize(7, 8);
        let f = fixture(group);
        let mut d = delegate(&f, enabled());
        assert_eq!(
            AudioFocusResult::Delayed,
            d.request_audio_focus(AudioFocusType::kGainTransientMayDuck)
        );
        f.queue.run_until_idle();

        assert_eq!(1, f.service.bound.get());
        let sources = f.manager.sources.borrow();
        assert_eq!(1, sources.len());
        assert_eq!(to_mojom_token(f.session.source), sources[0].0);
        assert_eq!("web", sources[0].1);
        drop(sources);

        let grouped = f.manager.grouped.borrow();
        assert_eq!(1, grouped.len());
        assert_eq!(to_mojom_token(*d.request_id()), grouped[0].0);
        assert_eq!(AudioFocusType::kGainTransientMayDuck, grouped[0].1);
        assert_eq!(
            to_mojom_token(group.unwrap_or_else(|| unreachable!())),
            grouped[0].2
        );
        drop(grouped);

        // The reply of the service finishes the request in the session.
        let reply = f.manager.replies.borrow_mut().remove(0);
        reply(true);
        f.queue.run_until_idle();
        assert_eq!(
            vec![(AudioFocusType::kGainTransientMayDuck, true)],
            *f.session.finished.borrow()
        );
        assert_eq!(
            Some(AudioFocusType::kGainTransientMayDuck),
            d.get_current_focus_type()
        );
    }

    #[test]
    fn without_a_group_of_the_session_the_group_of_the_browser_is_used() {
        let first = fixture(None);
        let mut d1 = delegate(&first, enabled());
        d1.request_audio_focus(AudioFocusType::kGain);
        let second = fixture(None);
        let mut d2 = delegate(&second, enabled());
        d2.request_audio_focus(AudioFocusType::kGain);
        first.queue.run_until_idle();
        second.queue.run_until_idle();

        let a = first.manager.grouped.borrow()[0].2.clone();
        let b = second.manager.grouped.borrow()[0].2.clone();
        assert_eq!(a, b);
        assert_eq!(to_mojom_token(shared_audio_focus_group_id()), a);
    }

    #[test]
    fn a_second_request_updates_the_type_on_the_client() {
        let f = fixture(None);
        let mut d = delegate(&f, enabled());
        d.request_audio_focus(AudioFocusType::kGain);
        f.queue.run_until_idle();
        assert_eq!(
            AudioFocusResult::Delayed,
            d.request_audio_focus(AudioFocusType::kAmbient)
        );
        f.queue.run_until_idle();

        assert_eq!(1, f.manager.grouped.borrow().len());
        let clients = f.manager.clients.borrow();
        assert_eq!(
            vec!["request kAmbient".to_owned()],
            *clients[0].0.calls.borrow()
        );
    }

    #[test]
    fn media_session_info_changes_reach_the_client_once_it_is_bound() {
        let f = fixture(None);
        let mut d = delegate(&f, enabled());
        d.media_session_info_changed(Some(&MediaSessionInfo::default()));
        d.request_audio_focus(AudioFocusType::kGain);
        f.queue.run_until_idle();
        d.media_session_info_changed(Some(&MediaSessionInfo::default()));
        f.queue.run_until_idle();

        let clients = f.manager.clients.borrow();
        // The first request is grouped, so the client sees only the change.
        assert_eq!(vec!["info".to_owned()], *clients[0].0.calls.borrow());
    }

    #[test]
    fn release_request_id_reports_the_request_id_to_the_manager() {
        let f = fixture(None);
        let mut d = delegate(&f, enabled());
        d.release_request_id();
        f.queue.run_until_idle();

        assert_eq!(1, f.service.bound.get());
        assert_eq!(
            vec![to_mojom_token(*d.request_id())],
            *f.manager.released.borrow()
        );
    }

    #[test]
    fn abandon_tells_the_client_and_forgets_the_type() {
        let f = fixture(None);
        let mut d = delegate(&f, enabled());
        d.request_audio_focus(AudioFocusType::kGain);
        f.queue.run_until_idle();
        d.abandon_audio_focus();
        f.queue.run_until_idle();

        assert_eq!(None, d.get_current_focus_type());
        let clients = f.manager.clients.borrow();
        assert_eq!(vec!["abandon".to_owned()], *clients[0].0.calls.borrow());
    }
}
