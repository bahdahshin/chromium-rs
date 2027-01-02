// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/remoting/receiver_controller.{h,cc}`.
//!
//! The receiving end of media remoting: it binds the remotee and the sink
//! pipes, and passes the RPC messages and the flush and size notifications on
//! to the remotee.
//!
//! The C++ class is a process-wide singleton (`GetInstance`) and posts calls to
//! its main task runner when they come from another sequence. Here the owner
//! creates the controller, and supplies the main task runner and the RPC
//! messenger. `get_instance` keeps one controller per thread, as a thread-local
//! singleton, and uses the constructor that the caller passes.

use std::cell::{RefCell, RefMut};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, PendingRemote, Receiver, Remote};
use chromium_mojom::media::mojo::mojom::remoting::{
    Remotee, RemotingDataStreamReceiver, RemotingSink,
};
use chromium_mojom::ui::gfx::geometry::mojom::geometry::Size as MojomSize;
use ui_gfx_s1::geometry::size::Size;

/// The main task runner of the C++ class, a `SingleThreadTaskRunner`.
pub trait MainTaskRunner {
    /// Returns true if the current sequence is the one of the runner.
    fn runs_tasks_in_current_sequence(&self) -> bool;

    /// Posts `task` to run on the runner.
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

/// The part of `openscreen::cast::RpcMessenger` that the controller uses. The
/// messenger calls the send callback that it was built with to send messages.
pub trait RpcMessenger {
    /// Parses `message` as an RpcMessage and passes it to the messenger. Returns
    /// false, and does nothing, if the bytes do not parse.
    fn process_message_from_remote(&mut self, message: &[u8]) -> bool;
}

thread_local! {
    static INSTANCE: RefCell<Option<Rc<ReceiverController>>> = const { RefCell::new(None) };
}

/// The sink that the controller binds to the remotee. It holds only a weak
/// reference to the controller, so the pipe does not keep the controller alive.
struct ReceiverTarget {
    controller: Weak<ReceiverController>,
}

impl RemotingSink for ReceiverTarget {
    fn on_message_from_source(&self, message: Vec<u8>) {
        if let Some(controller) = self.controller.upgrade() {
            controller.on_message_from_source(&message);
        }
    }
}

/// Passes remoting messages between the media pipeline and the remotee. See the
/// module documentation.
/// Builds the RPC messenger from its send callback.
pub type MessengerFactory = Box<dyn FnOnce(SendRpcCb) -> Box<dyn RpcMessenger>>;

/// Sends a serialized RPC message to the source.
pub type SendRpcCb = Box<dyn Fn(Vec<u8>)>;

pub struct ReceiverController {
    main_task_runner: Rc<dyn MainTaskRunner>,
    task_queue: Rc<TaskQueue>,
    rpc_messenger: RefCell<Box<dyn RpcMessenger>>,
    media_remotee: RefCell<Option<Remote<dyn Remotee>>>,
    receiver: RefCell<Option<Receiver<dyn RemotingSink>>>,
    weak_self: Weak<ReceiverController>,
}

impl ReceiverController {
    /// Creates a controller. `make_messenger` builds the RPC messenger with a
    /// callback that sends a serialized message to the source.
    pub fn new(
        main_task_runner: Rc<dyn MainTaskRunner>,
        task_queue: Rc<TaskQueue>,
        make_messenger: MessengerFactory,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak: &Weak<Self>| {
            let send_target = weak.clone();
            let on_send: SendRpcCb = Box::new(move |message: Vec<u8>| {
                if let Some(controller) = send_target.upgrade() {
                    controller.on_send_rpc(message);
                }
            });
            Self {
                main_task_runner,
                task_queue,
                rpc_messenger: RefCell::new(make_messenger(on_send)),
                media_remotee: RefCell::new(None),
                receiver: RefCell::new(None),
                weak_self: weak.clone(),
            }
        })
    }

    /// Returns the controller of this thread, creating it with `create` the
    /// first time. Later calls return the same controller and do not call
    /// `create`.
    pub fn get_instance(create: impl FnOnce() -> Rc<Self>) -> Rc<Self> {
        if let Some(existing) = INSTANCE.with(|instance| instance.borrow().clone()) {
            return existing;
        }
        let created = create();
        INSTANCE.with(|instance| *instance.borrow_mut() = Some(Rc::clone(&created)));
        created
    }

    /// Returns the RPC messenger.
    pub fn rpc_messenger(&self) -> RefMut<'_, Box<dyn RpcMessenger>> {
        self.rpc_messenger.borrow_mut()
    }

    /// Binds `remotee`, and gives it the sink end of a new pipe.
    pub fn initialize(self: &Rc<Self>, remotee: PendingRemote<dyn Remotee>) {
        debug_assert!(self.main_task_runner.runs_tasks_in_current_sequence());
        *self.receiver.borrow_mut() = None;
        *self.media_remotee.borrow_mut() = None;
        let remote = remotee.bind();
        let target: Rc<dyn RemotingSink> = Rc::new(ReceiverTarget {
            controller: self.weak_self.clone(),
        });
        let (sink_remote, sink_receiver) = bindings::pipe::<dyn RemotingSink>(&self.task_queue);
        *self.receiver.borrow_mut() = Some(sink_receiver.bind(target));
        remote.call(move |remotee| remotee.on_remoting_sink_ready(sink_remote));
        *self.media_remotee.borrow_mut() = Some(remote);
    }

    /// Tells the remotee how many frames were flushed.
    pub fn on_renderer_flush(self: &Rc<Self>, audio_count: u32, video_count: u32) {
        if !self.main_task_runner.runs_tasks_in_current_sequence() {
            let controller = Rc::clone(self);
            self.main_task_runner.post_task(Box::new(move || {
                controller.on_renderer_flush(audio_count, video_count);
            }));
            return;
        }
        if let Some(remote) = self.media_remotee.borrow().as_ref() {
            remote.call(move |remotee| remotee.on_flush_until(audio_count, video_count));
        }
    }

    /// Tells the remotee the natural size of the video.
    pub fn on_video_natural_size_change(self: &Rc<Self>, size: Size) {
        if !self.main_task_runner.runs_tasks_in_current_sequence() {
            let controller = Rc::clone(self);
            self.main_task_runner.post_task(Box::new(move || {
                controller.on_video_natural_size_change(size);
            }));
            return;
        }
        let mojom_size = MojomSize {
            width: size.width(),
            height: size.height(),
        };
        if let Some(remote) = self.media_remotee.borrow().as_ref() {
            remote.call(move |remotee| remotee.on_video_natural_size_change(mojom_size));
        }
    }

    /// Passes the data pipes of the audio and video streams to the remotee.
    pub fn start_data_streams(
        self: &Rc<Self>,
        audio_stream: PendingRemote<dyn RemotingDataStreamReceiver>,
        video_stream: PendingRemote<dyn RemotingDataStreamReceiver>,
    ) {
        if !self.main_task_runner.runs_tasks_in_current_sequence() {
            let controller = Rc::clone(self);
            self.main_task_runner.post_task(Box::new(move || {
                controller.start_data_streams(audio_stream, video_stream);
            }));
            return;
        }
        if let Some(remote) = self.media_remotee.borrow().as_ref() {
            remote.call(move |remotee| {
                remotee.start_data_streams(Some(audio_stream), Some(video_stream));
            });
        }
    }

    /// Passes a message of the remotee to the RPC messenger. A message that does
    /// not parse is dropped.
    fn on_message_from_source(&self, message: &[u8]) {
        debug_assert!(self.main_task_runner.runs_tasks_in_current_sequence());
        let _ = self
            .rpc_messenger
            .borrow_mut()
            .process_message_from_remote(message);
    }

    /// Sends a serialized RPC message to the remotee.
    fn on_send_rpc(self: &Rc<Self>, message: Vec<u8>) {
        if !self.main_task_runner.runs_tasks_in_current_sequence() {
            let controller = Rc::clone(self);
            self.main_task_runner.post_task(Box::new(move || {
                controller.on_send_rpc(message);
            }));
            return;
        }
        let remote = self.media_remotee.borrow();
        debug_assert!(remote.is_some());
        if let Some(remote) = remote.as_ref() {
            remote.call(move |remotee| remotee.send_message_to_source(message));
        }
    }
}
