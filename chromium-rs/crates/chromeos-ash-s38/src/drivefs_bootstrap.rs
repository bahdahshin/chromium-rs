// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/components/drivefs/drivefs_bootstrap.h` and `.cc`.
//!
//! The C++ keeps the expected IPC channels in the process-wide
//! `mojo_bootstrap::PendingConnectionManager::GetForDriveFs()`. That class is in
//! `chromeos/components/mojo_bootstrap`, which this tree has only as an interface, so
//! it is the trait [`PendingConnectionManager`], which the caller passes in. The
//! invitation is [`OutgoingInvitation`].

use std::cell::RefCell;
use std::os::fd::OwnedFd;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_mojom::bindings::{pipe, PendingRemote, Receiver, Remote};
use chromium_mojom::chromeos::ash::components::drivefs::mojom::drivefs::{
    DriveFs, DriveFsBootstrap, DriveFsConfiguration, DriveFsDelegate,
};

use crate::mojo_invitation::OutgoingInvitation;

/// Runs with the handle of an opened IPC channel.
pub type OpenCallback = Box<dyn FnOnce(OwnedFd)>;

/// `mojo_bootstrap::PendingConnectionManager` for DriveFS.
pub trait PendingConnectionManager {
    /// `ExpectOpenIpcChannel(token, callback)`: `on_open` is called with the
    /// handle of the channel when DriveFS opens it under `token`.
    fn expect_open_ipc_channel(&self, token: UnguessableToken, on_open: OpenCallback);

    /// `CancelExpectedOpenIpcChannel(token)`.
    fn cancel_expected_open_ipc_channel(&self, token: UnguessableToken);
}

/// A callback that runs once, when the connection breaks.
type DisconnectCallback = Box<dyn FnOnce()>;

/// The state that the pending connection callback changes.
struct ListenerState<I: OutgoingInvitation> {
    /// The token passed to DriveFS as part of 'source path' used to match it to
    /// this instance. `None` once the connection is accepted.
    pending_token: Option<UnguessableToken>,
    connected: bool,
    /// Taken when the invitation is sent.
    invitation: Option<I>,
    bootstrap: Option<PendingRemote<dyn DriveFsBootstrap>>,
    is_broker_process: bool,
}

/// Awaits for connection from DriveFS.
pub struct DriveFsBootstrapListener<I: OutgoingInvitation> {
    state: Rc<RefCell<ListenerState<I>>>,
    pending: Rc<dyn PendingConnectionManager>,
}

impl<I: OutgoingInvitation + 'static> DriveFsBootstrapListener<I> {
    /// Creates the listener and expects DriveFS to connect with its token.
    /// `is_broker_process` is the `mojo::core::GetConfiguration().is_broker_process`
    /// of the C++. If it is false, the invitation shares the broker.
    pub fn new(
        pending: Rc<dyn PendingConnectionManager>,
        mut invitation: I,
        is_broker_process: bool,
    ) -> Self {
        let bootstrap =
            invitation.attach_message_pipe_by_name::<dyn DriveFsBootstrap>("drivefs-bootstrap");
        let token = UnguessableToken::create(&SystemRandom);
        let state = Rc::new(RefCell::new(ListenerState {
            pending_token: Some(token),
            connected: false,
            invitation: Some(invitation),
            bootstrap,
            is_broker_process,
        }));
        let weak: Weak<RefCell<ListenerState<I>>> = Rc::downgrade(&state);
        pending.expect_open_ipc_channel(
            token,
            Box::new(move |handle| {
                if let Some(state) = weak.upgrade() {
                    accept_mojo_connection(&state, handle);
                }
            }),
        );
        Self { state, pending }
    }

    /// The token that DriveFS uses to open the channel. `None` once the
    /// connection is accepted.
    pub fn pending_token(&self) -> Option<UnguessableToken> {
        self.state.borrow().pending_token
    }

    /// Whether DriveFS has connected.
    pub fn is_connected(&self) -> bool {
        self.state.borrow().connected
    }

    /// Takes the remote of the bootstrap interface. It can be taken once.
    pub fn bootstrap(&self) -> Option<PendingRemote<dyn DriveFsBootstrap>> {
        self.state.borrow_mut().bootstrap.take()
    }
}

impl<I: OutgoingInvitation> Drop for DriveFsBootstrapListener<I> {
    fn drop(&mut self) {
        let token = self.state.borrow_mut().pending_token.take();
        if let Some(token) = token {
            self.pending.cancel_expected_open_ipc_channel(token);
        }
    }
}

/// `DriveFsBootstrapListener::AcceptMojoConnection`.
fn accept_mojo_connection<I: OutgoingInvitation>(
    state: &RefCell<ListenerState<I>>,
    handle: OwnedFd,
) {
    let (invitation, is_broker_process) = {
        let mut state = state.borrow_mut();
        debug_assert!(state.pending_token.is_some());
        state.pending_token = None;
        state.connected = true;
        (state.invitation.take(), state.is_broker_process)
    };
    // `SendInvitationOverPipe`, outside of the borrow, since sending may run
    // callbacks.
    if let Some(invitation) = invitation {
        invitation.send(handle, !is_broker_process);
    }
}

/// Establishes and holds the mojo connection to DriveFS.
pub struct DriveFsConnection<I: OutgoingInvitation> {
    listener: DriveFsBootstrapListener<I>,
    config: DriveFsConfiguration,
    delegate_receiver: Option<Receiver<dyn DriveFsDelegate>>,
    on_disconnected: Rc<RefCell<Option<DisconnectCallback>>>,
    drive_fs: Option<Remote<dyn DriveFs>>,
}

impl<I: OutgoingInvitation + 'static> DriveFsConnection<I> {
    /// `DriveFsConnection::Create`.
    pub fn create(listener: DriveFsBootstrapListener<I>, config: DriveFsConfiguration) -> Self {
        Self {
            listener,
            config,
            delegate_receiver: None,
            on_disconnected: Rc::new(RefCell::new(None)),
            drive_fs: None,
        }
    }

    /// Sends the configuration and the pipes to DriveFS, and returns the token
    /// that DriveFS matches to this connection. `on_disconnected` runs once, when
    /// the connection breaks after DriveFS has connected.
    ///
    /// The configuration is copied, where the C++ moves it out. `queue` is the
    /// task queue of the mojo pipes.
    pub fn connect(
        &mut self,
        delegate: Rc<dyn DriveFsDelegate>,
        on_disconnected: Box<dyn FnOnce()>,
        queue: &TaskQueue,
    ) -> Option<UnguessableToken> {
        // The receiver of the delegate is bound to `delegate`, and its remote is
        // passed to DriveFS.
        let (delegate_remote, delegate_pending_receiver) = pipe::<dyn DriveFsDelegate>(queue);
        let delegate_receiver = delegate_pending_receiver.bind(delegate);
        *self.on_disconnected.borrow_mut() = Some(on_disconnected);

        let bootstrap = self.listener.bootstrap().map(PendingRemote::bind);
        let token = self.listener.pending_token();

        let (drive_fs_remote, drive_fs_pending_receiver) = pipe::<dyn DriveFs>(queue);
        let drive_fs = drive_fs_remote.bind();

        if let Some(bootstrap) = bootstrap {
            let config = self.config.clone();
            bootstrap.call(move |bootstrap| {
                bootstrap.init(config, drive_fs_pending_receiver, delegate_remote);
            });
        }

        let on_delegate_disconnected = disconnect_handler(
            Rc::clone(&self.on_disconnected),
            Rc::clone(&self.listener.state),
        );
        delegate_receiver.set_disconnect_handler(on_delegate_disconnected);
        let on_drive_fs_disconnected = disconnect_handler(
            Rc::clone(&self.on_disconnected),
            Rc::clone(&self.listener.state),
        );
        drive_fs.set_disconnect_handler(on_drive_fs_disconnected);

        self.delegate_receiver = Some(delegate_receiver);
        self.drive_fs = Some(drive_fs);
        token
    }

    /// The remote of DriveFS. It exists once [`Self::connect`] has been called.
    ///
    /// # Panics
    ///
    /// Panics if called before [`Self::connect`], as the C++ CHECK does.
    pub fn get_drive_fs(&self) -> &Remote<dyn DriveFs> {
        match &self.drive_fs {
            Some(drive_fs) => drive_fs,
            None => panic!("DriveFsConnection::get_drive_fs called before connect"),
        }
    }
}

/// `OnMojoConnectionError`: runs `on_disconnected`, once, if DriveFS had connected.
fn disconnect_handler<I: OutgoingInvitation>(
    on_disconnected: Rc<RefCell<Option<DisconnectCallback>>>,
    listener: Rc<RefCell<ListenerState<I>>>,
) -> impl FnOnce() {
    move || {
        let connected = listener.borrow().connected;
        if !connected {
            return;
        }
        // Take the callback out before it runs, so that it is not borrowed while it
        // runs.
        let callback = on_disconnected.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::any::Any;
    use std::cell::Cell;
    use std::os::unix::net::UnixStream;

    use chromeos_components_s2::pending_connection_manager::{
        PendingConnectionManager as ThreadPendingConnections, ScopedFd,
    };
    use chromium_mojom::bindings::PendingReceiver;
    use chromium_mojom::chromeos::ash::components::drivefs::mojom::drivefs::{
        AccessToken, AccessTokenStatus, DialogReason, DialogResult, DriveError,
        DriveFsDelegate_CreateOrDelete, FileChange, HttpDelegate, HttpRequest, MirrorSyncErrorList,
        ProgressEvent, SyncingStatus,
    };
    use chromium_mojom::chromeos::ash::components::drivefs::mojom::drivefs_native_messaging::{
        ExtensionConnectionParams, ExtensionConnectionStatus, NativeMessagingHost,
        NativeMessagingPort,
    };
    use chromium_mojom::chromeos::ash::components::drivefs::mojom::notifications::DriveFsNotification;

    /// Records the expected channels, and keeps the callback of the last one.
    #[derive(Default)]
    struct FakePendingConnections {
        expected: RefCell<Vec<UnguessableToken>>,
        cancelled: RefCell<Vec<UnguessableToken>>,
        on_open: RefCell<Option<OpenCallback>>,
    }

    impl PendingConnectionManager for FakePendingConnections {
        fn expect_open_ipc_channel(&self, token: UnguessableToken, on_open: OpenCallback) {
            self.expected.borrow_mut().push(token);
            *self.on_open.borrow_mut() = Some(on_open);
        }

        fn cancel_expected_open_ipc_channel(&self, token: UnguessableToken) {
            self.cancelled.borrow_mut().push(token);
        }
    }

    /// The process-wide manager of DriveFS, for this thread, as the listener sees it.
    struct DriveFsManager(Rc<ThreadPendingConnections>);

    impl PendingConnectionManager for DriveFsManager {
        fn expect_open_ipc_channel(&self, token: UnguessableToken, on_open: OpenCallback) {
            self.0.expect_open_ipc_channel(
                token,
                Box::new(move |fd: ScopedFd| {
                    // The tests always pass a descriptor, since the callback takes one.
                    if let Some(fd) = fd {
                        on_open(fd);
                    }
                }),
            );
        }

        fn cancel_expected_open_ipc_channel(&self, token: UnguessableToken) {
            self.0.cancel_expected_open_ipc_channel(token);
        }
    }

    /// Records the sends. Its bootstrap pipe is handed out once, by name.
    #[derive(Default)]
    struct FakeInvitation {
        sent_with_share_broker: Rc<Cell<Option<bool>>>,
        /// The remote end of the "drivefs-bootstrap" pipe, as a `PendingRemote<T>`.
        bootstrap: Option<Box<dyn Any>>,
    }

    impl OutgoingInvitation for FakeInvitation {
        fn attach_message_pipe_by_id<T: ?Sized + 'static>(
            &mut self,
            _attachment: u64,
        ) -> Option<PendingRemote<T>> {
            None
        }

        fn attach_message_pipe_by_name<T: ?Sized + 'static>(
            &mut self,
            name: &str,
        ) -> Option<PendingRemote<T>> {
            assert_eq!(name, "drivefs-bootstrap");
            let remote = self.bootstrap.take()?;
            remote
                .downcast::<PendingRemote<T>>()
                .ok()
                .map(|remote| *remote)
        }

        fn send(self, _handle: OwnedFd, share_broker: bool) {
            // The C++ test overrides SendInvitationOverPipe, so nothing is sent.
            self.sent_with_share_broker.set(Some(share_broker));
        }
    }

    /// The DriveFS bootstrap. Its `Init` is the only call that the tests make.
    #[derive(Default)]
    struct FakeBootstrap {
        inits: Cell<u32>,
        /// The DriveFS receiver. It is not bound: the C++ mock expects no call.
        drive_fs_receiver: RefCell<Option<PendingReceiver<dyn DriveFs>>>,
        /// The test's end of the delegate pipe. The C++ fuses it with the pipe of the
        /// connection, which is the same as holding this end.
        delegate: RefCell<Option<Remote<dyn DriveFsDelegate>>>,
    }

    impl DriveFsBootstrap for FakeBootstrap {
        fn init(
            &self,
            _config: DriveFsConfiguration,
            drive_fs_receiver: PendingReceiver<dyn DriveFs>,
            delegate: PendingRemote<dyn DriveFsDelegate>,
        ) {
            self.inits.set(self.inits.get() + 1);
            *self.drive_fs_receiver.borrow_mut() = Some(drive_fs_receiver);
            *self.delegate.borrow_mut() = Some(delegate.bind());
        }
    }

    /// The delegate that the connection binds. The C++ mock expects no call, and
    /// neither does this one.
    struct MockDelegate;

    impl DriveFsDelegate for MockDelegate {
        fn get_access_token(
            &self,
            _client_id: String,
            _app_id: String,
            _scopes: Vec<String>,
            _callback: Box<dyn FnOnce(AccessTokenStatus, String)>,
        ) {
            unreachable!("the mock delegate expects no call");
        }

        fn on_mounted(&self) {
            unreachable!("the mock delegate expects no call");
        }

        fn on_mount_failed(&self, _retry_delay: Option<chromium_base::time::TimeDelta>) {
            unreachable!("the mock delegate expects no call");
        }

        fn on_unmounted(&self, _retry_delay: Option<chromium_base::time::TimeDelta>) {
            unreachable!("the mock delegate expects no call");
        }

        fn on_syncing_status_update(&self, _status: SyncingStatus) {
            unreachable!("the mock delegate expects no call");
        }

        fn on_files_changed(&self, _changes: Vec<FileChange>) {
            unreachable!("the mock delegate expects no call");
        }

        fn on_error(&self, _error: DriveError) {
            unreachable!("the mock delegate expects no call");
        }

        fn on_team_drives_list_ready(&self, _team_drive_ids: Vec<String>) {
            unreachable!("the mock delegate expects no call");
        }

        fn on_team_drive_changed(
            &self,
            _team_drive_id: String,
            _change_type: DriveFsDelegate_CreateOrDelete,
        ) {
            unreachable!("the mock delegate expects no call");
        }

        fn on_heartbeat(&self) {
            unreachable!("the mock delegate expects no call");
        }

        fn connect_to_extension(
            &self,
            _params: ExtensionConnectionParams,
            _port: PendingReceiver<dyn NativeMessagingPort>,
            _host: PendingRemote<dyn NativeMessagingHost>,
            _callback: Box<dyn FnOnce(ExtensionConnectionStatus)>,
        ) {
            unreachable!("the mock delegate expects no call");
        }

        fn display_confirm_dialog(
            &self,
            _reason: DialogReason,
            _callback: Box<dyn FnOnce(DialogResult)>,
        ) {
            unreachable!("the mock delegate expects no call");
        }

        fn deprecated_execute_http_request(
            &self,
            _request: HttpRequest,
            _delegate: PendingRemote<dyn HttpDelegate>,
        ) {
            unreachable!("the mock delegate expects no call");
        }

        fn get_machine_root_id(&self, _callback: Box<dyn FnOnce(String)>) {
            unreachable!("the mock delegate expects no call");
        }

        fn persist_machine_root_id(&self, _doc_id: String) {
            unreachable!("the mock delegate expects no call");
        }

        fn on_mirror_syncing_status_update(&self, _status: SyncingStatus) {
            unreachable!("the mock delegate expects no call");
        }

        fn on_item_progress(&self, _progress_event: ProgressEvent) {
            unreachable!("the mock delegate expects no call");
        }

        fn get_access_token_with_expiry(
            &self,
            _client_id: String,
            _app_id: String,
            _scopes: Vec<String>,
            _callback: Box<dyn FnOnce(AccessTokenStatus, Option<AccessToken>)>,
        ) {
            unreachable!("the mock delegate expects no call");
        }

        fn on_notification_received(&self, _notification: DriveFsNotification) {
            unreachable!("the mock delegate expects no call");
        }

        fn on_mirror_sync_error(&self, _error_list: MirrorSyncErrorList) {
            unreachable!("the mock delegate expects no call");
        }
    }

    /// The state of one test: the manager of this thread, the connection, and the
    /// counts that the C++ mocks check.
    struct Fixture {
        queue: TaskQueue,
        manager: Rc<ThreadPendingConnections>,
        bootstrap: Rc<FakeBootstrap>,
        /// The receiver of the bootstrap pipe, which lives as long as the test.
        bootstrap_receiver: Option<Receiver<dyn DriveFsBootstrap>>,
        bootstrap_disconnected: Rc<Cell<bool>>,
        mock_delegate: Rc<MockDelegate>,
        connection: Option<DriveFsConnection<FakeInvitation>>,
        on_disconnected: Rc<Cell<u32>>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                queue: TaskQueue::default(),
                manager: ThreadPendingConnections::get_for_drive_fs(),
                bootstrap: Rc::new(FakeBootstrap::default()),
                bootstrap_receiver: None,
                bootstrap_disconnected: Rc::new(Cell::new(false)),
                mock_delegate: Rc::new(MockDelegate),
                connection: None,
                on_disconnected: Rc::new(Cell::new(0)),
            }
        }

        /// `ListenForConnection`: creates the connection, and connects it. Returns
        /// the token that DriveFS must present.
        fn listen_for_connection(&mut self) -> UnguessableToken {
            let (remote, pending) = pipe::<dyn DriveFsBootstrap>(&self.queue);
            let target = Rc::clone(&self.bootstrap) as Rc<dyn DriveFsBootstrap>;
            self.bootstrap_receiver = Some(pending.bind(target));
            let invitation = FakeInvitation {
                bootstrap: Some(Box::new(remote)),
                ..FakeInvitation::default()
            };
            let listener = DriveFsBootstrapListener::new(
                Rc::new(DriveFsManager(Rc::clone(&self.manager))),
                invitation,
                true,
            );
            let mut connection =
                DriveFsConnection::create(listener, DriveFsConfiguration::default());
            let on_disconnected = Rc::clone(&self.on_disconnected);
            let token = connection.connect(
                Rc::clone(&self.mock_delegate) as Rc<dyn DriveFsDelegate>,
                Box::new(move || on_disconnected.set(on_disconnected.get() + 1)),
                &self.queue,
            );
            self.connection = Some(connection);
            token.expect("the listener has a pending token before it connects")
        }

        /// `WaitForConnection`: DriveFS opens the channel, and the bootstrap
        /// connection is used and closed.
        fn wait_for_connection(&mut self, token: UnguessableToken) {
            let (left, _right) = UnixStream::pair().expect("socket pair");
            assert!(self
                .manager
                .open_ipc_channel(&token.to_string(), Some(OwnedFd::from(left))));
            let disconnected = Rc::clone(&self.bootstrap_disconnected);
            self.bootstrap_receiver
                .as_ref()
                .expect("the bootstrap pipe was created")
                .set_disconnect_handler(move || disconnected.set(true));
            self.queue.run_until_idle();
            assert!(self.bootstrap_disconnected.get());
        }

        /// `GetForDriveFs().OpenIpcChannel(token, {})` without a descriptor.
        fn token_is_open(&self, token: UnguessableToken) -> bool {
            self.manager.open_ipc_channel(&token.to_string(), None)
        }
    }

    #[test]
    fn listen_connect_disconnect() {
        let mut fixture = Fixture::new();
        let token = fixture.listen_for_connection();
        fixture.wait_for_connection(token);
        assert_eq!(fixture.bootstrap.inits.get(), 1);

        // DriveFS goes away: the connection reports it once.
        let receiver = fixture.bootstrap.drive_fs_receiver.borrow_mut().take();
        drop(receiver);
        fixture.queue.run_until_idle();
        assert_eq!(fixture.on_disconnected.get(), 1);
        assert!(!fixture.token_is_open(token));
    }

    #[test]
    fn listen_connect_disconnect_delegate() {
        let mut fixture = Fixture::new();
        let token = fixture.listen_for_connection();
        fixture.wait_for_connection(token);
        assert_eq!(fixture.bootstrap.inits.get(), 1);

        // The delegate goes away: the connection reports it once.
        let delegate = fixture.bootstrap.delegate.borrow_mut().take();
        drop(delegate);
        fixture.queue.run_until_idle();
        assert_eq!(fixture.on_disconnected.get(), 1);
        assert!(!fixture.token_is_open(token));
    }

    #[test]
    fn listen_connect_destroy() {
        let mut fixture = Fixture::new();
        let token = fixture.listen_for_connection();
        fixture.wait_for_connection(token);
        assert_eq!(fixture.bootstrap.inits.get(), 1);

        // Destroying the connection does not report a disconnect.
        fixture.connection = None;
        fixture.queue.run_until_idle();
        assert_eq!(fixture.on_disconnected.get(), 0);
        assert!(!fixture.token_is_open(token));
    }

    #[test]
    fn listen_destroy() {
        let mut fixture = Fixture::new();
        let token = fixture.listen_for_connection();

        // Destroying a listener that has not connected cancels its token.
        fixture.connection = None;
        fixture.queue.run_until_idle();
        assert_eq!(fixture.on_disconnected.get(), 0);
        assert!(!fixture.token_is_open(token));
    }

    #[test]
    fn listen_disconnect_delegate() {
        let mut fixture = Fixture::new();
        let _token = fixture.listen_for_connection();

        // Before DriveFS connects there is no delegate pipe to close.
        let delegate = fixture.bootstrap.delegate.borrow_mut().take();
        drop(delegate);
        fixture.queue.run_until_idle();
        assert_eq!(fixture.on_disconnected.get(), 0);
    }

    #[test]
    fn pending_token_is_scoped_to_drive_fs() {
        let mut fixture = Fixture::new();
        let token = fixture.listen_for_connection();
        let smb_fs = ThreadPendingConnections::get_for_smb_fs();
        assert!(!smb_fs.open_ipc_channel(&token.to_string(), None));

        fixture.wait_for_connection(token);
        assert_eq!(fixture.bootstrap.inits.get(), 1);
    }

    #[test]
    fn listener_expects_its_token_and_cancels_it_on_drop() {
        let pending = Rc::new(FakePendingConnections::default());
        let listener = DriveFsBootstrapListener::new(
            Rc::clone(&pending) as Rc<dyn PendingConnectionManager>,
            FakeInvitation::default(),
            false,
        );
        let token = listener.pending_token().expect("token before connection");
        assert_eq!(*pending.expected.borrow(), vec![token]);
        assert!(!listener.is_connected());

        drop(listener);

        assert_eq!(*pending.cancelled.borrow(), vec![token]);
    }

    #[test]
    fn accepting_the_channel_sends_the_invitation_and_connects() {
        let pending = Rc::new(FakePendingConnections::default());
        let sent = Rc::new(Cell::new(None));
        let invitation = FakeInvitation {
            sent_with_share_broker: Rc::clone(&sent),
            ..FakeInvitation::default()
        };
        let listener = DriveFsBootstrapListener::new(
            Rc::clone(&pending) as Rc<dyn PendingConnectionManager>,
            invitation,
            false,
        );

        let on_open = pending
            .on_open
            .borrow_mut()
            .take()
            .expect("callback registered");
        let (left, _right) = UnixStream::pair().expect("socket pair");
        on_open(OwnedFd::from(left));

        assert!(listener.is_connected());
        assert_eq!(listener.pending_token(), None);
        // A process that is not the broker shares the broker with DriveFS.
        assert_eq!(sent.get(), Some(true));
        // The token is no longer pending, so dropping cancels nothing.
        drop(listener);
        assert!(pending.cancelled.borrow().is_empty());
    }

    #[test]
    fn bootstrap_is_none_without_a_pipe() {
        let pending = Rc::new(FakePendingConnections::default());
        let listener = DriveFsBootstrapListener::new(
            pending as Rc<dyn PendingConnectionManager>,
            FakeInvitation::default(),
            true,
        );
        assert!(listener.bootstrap().is_none());
    }
}
