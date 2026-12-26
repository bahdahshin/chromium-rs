// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The desktop environment: the objects that capture and inject events on the
//! desktop. Ports `remoting/host/desktop_environment.h`.
//!
//! Several classes that the C++ returns (`KeyboardLayoutMonitor`,
//! `FileOperations`, `AgentIntegrationConfigurator`, `AudioInjector`,
//! `ClientSessionControl`) are not in any ported crate. They are associated
//! types here, so that an implementation picks them.

use std::rc::{Rc, Weak};

use chromium_proto::remoting::proto::control::KeyboardLayout;
use remoting_base_s1::ipc_fifo_buffer::IpcFifoBufferReader;
use remoting_base_s2::protocol::desktop_capturer::DesktopCapturer;
use remoting_base_s2::protocol::mouse_cursor_monitor::MouseCursorMonitor;

use crate::action_executor::ActionExecutor;
use crate::active_display_monitor::ActiveDisplayMonitor;
use crate::audio_capturer::AudioCapturer;
use crate::base::desktop_environment_options::DesktopEnvironmentOptions;
use crate::base::screen_controls::ScreenControls;
use crate::client_session_events::ClientSessionEvents;
use crate::desktop_display_info_monitor::DesktopDisplayInfoMonitor;
use crate::input_injector::InputInjector;
use crate::remote_open_url::url_forwarder_configurator::UrlForwarderConfigurator;
use crate::webauthn::remote_webauthn_state_change_notifier::RemoteWebAuthnStateChangeNotifier;
use crate::webrtc_types::ScreenId;

/// `DesktopEnvironment`. The factory methods return `None` where the C++ returns
/// a null `unique_ptr`.
pub trait DesktopEnvironment {
    /// The capturer of one screen (`CreateVideoCapturer`).
    type VideoCapturer: DesktopCapturer;
    /// The mouse cursor monitor.
    type CursorMonitor: MouseCursorMonitor;
    /// `KeyboardLayoutMonitor`.
    type KeyboardLayoutMonitor;
    /// `FileOperations`.
    type FileOperations;
    /// `AgentIntegrationConfigurator`.
    type AgentIntegrationConfigurator;
    /// `AudioInjector`.
    type AudioInjector;
    /// `InputInjector`.
    type Injector: InputInjector;

    fn create_action_executor(&mut self) -> Option<Box<dyn ActionExecutor>>;

    fn create_audio_capturer(&mut self) -> Option<Box<dyn AudioCapturer>>;

    fn create_input_injector(&mut self) -> Option<Box<Self::Injector>>;

    fn create_screen_controls(&mut self) -> Option<Box<dyn ScreenControls>>;

    fn create_video_capturer(&mut self, id: ScreenId) -> Option<Box<Self::VideoCapturer>>;

    /// The monitor is owned by this object. `None` if the implementation does
    /// not monitor displays, for example in a network process.
    fn get_display_info_monitor(&mut self) -> Option<&mut dyn DesktopDisplayInfoMonitor>;

    fn create_mouse_cursor_monitor(&mut self) -> Option<Box<Self::CursorMonitor>>;

    fn create_keyboard_layout_monitor(
        &mut self,
        callback: Rc<dyn Fn(&KeyboardLayout)>,
    ) -> Option<Box<Self::KeyboardLayoutMonitor>>;

    fn create_active_display_monitor(
        &mut self,
        callback: Rc<dyn Fn(ScreenId)>,
    ) -> Option<Box<dyn ActiveDisplayMonitor>>;

    fn create_file_operations(&mut self) -> Option<Box<Self::FileOperations>>;

    fn create_url_forwarder_configurator(&mut self) -> Option<Box<dyn UrlForwarderConfigurator>>;

    fn create_agent_integration_configurator(
        &mut self,
    ) -> Option<Box<Self::AgentIntegrationConfigurator>>;

    fn create_remote_webauthn_state_change_notifier(
        &mut self,
    ) -> Option<Box<dyn RemoteWebAuthnStateChangeNotifier>>;

    /// Creates an audio injector that reads from the IPC FIFO buffer. The C++
    /// takes the concrete `IpcFifoBufferReader` on purpose, so that no
    /// downcast is needed.
    fn create_audio_injector(
        &mut self,
        reader: Box<IpcFifoBufferReader>,
    ) -> Option<Box<Self::AudioInjector>>;

    /// All the capabilities that this environment supports.
    fn get_capabilities(&self) -> String;

    /// Receives the capabilities that the client and the host agreed on.
    fn set_capabilities(&mut self, capabilities: &str);
}

/// `DesktopEnvironmentFactory::CreateCallback`. It gets `None` where the C++
/// gets a null `unique_ptr`.
pub type CreateCallback<Environment> = Box<dyn FnOnce(Option<Box<Environment>>)>;

/// `DesktopEnvironmentFactory`.
pub trait DesktopEnvironmentFactory {
    /// The client session object that the environment refers to.
    type ClientSessionControl: ?Sized;
    /// The environment that this factory creates.
    type Environment: DesktopEnvironment;

    /// Creates a desktop environment. `callback` gets `None` if the environment
    /// could not be created, for example when the curtain did not activate.
    /// `client_session_control` must outlive the environment.
    fn create(
        &mut self,
        client_session_control: Weak<Self::ClientSessionControl>,
        client_session_events: Weak<dyn ClientSessionEvents>,
        options: &DesktopEnvironmentOptions,
        callback: CreateCallback<Self::Environment>,
    );

    /// True if the environments that this factory creates capture audio.
    fn supports_audio_capture(&self) -> bool;
}
