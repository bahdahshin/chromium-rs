// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/webui/common/backend/webui_syslog_emitter.{h,cc}`.
//!
//! The mojom interface `common.mojom.WebUiSyslogEmitter` is not generated in
//! `chromium-mojom`, so its one method is written here as a trait. The
//! `SYSLOG(INFO)` of the C++ goes to a [`SyslogSink`], which the caller
//! supplies, as the syslog itself is outside this crate.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_mojom::bindings::{PendingReceiver, Receiver};

/// `common::mojom::WebUiSyslogEmitter`: the interface of the WebUI.
pub trait WebUiSyslogEmitterInterface {
    /// Emits a syslog line with the format "{prefix} {message}".
    fn emit_syslog(&self, prefix: &str, message: &str);
}

/// Where `SYSLOG(INFO)` writes its line.
pub trait SyslogSink {
    fn info(&self, line: &str);
}

/// The object that the receiver calls. It holds no reference to
/// [`WebUiSyslogEmitter`], so the receiver does not keep its owner alive.
struct SyslogTarget {
    sink: Rc<dyn SyslogSink>,
}

impl WebUiSyslogEmitterInterface for SyslogTarget {
    fn emit_syslog(&self, prefix: &str, message: &str) {
        // `SYSLOG(INFO) << prefix << " " << message;`
        self.sink.info(&format!("{prefix} {message}"));
    }
}

/// `ash::WebUiSyslogEmitter`.
pub struct WebUiSyslogEmitter {
    sink: Rc<dyn SyslogSink>,
    /// The receiver of the interface, if one is bound.
    receiver: RefCell<Option<Receiver<dyn WebUiSyslogEmitterInterface>>>,
}

impl WebUiSyslogEmitter {
    /// Creates an emitter that writes to `sink` once an interface is bound.
    pub fn new(sink: Rc<dyn SyslogSink>) -> Self {
        Self {
            sink,
            receiver: RefCell::new(None),
        }
    }

    /// `BindInterface`: binds `receiver`. An earlier receiver is closed first.
    pub fn bind_interface(&self, receiver: PendingReceiver<dyn WebUiSyslogEmitterInterface>) {
        // Dropping the old receiver closes its pipe, as `reset()` does.
        let previous = self.receiver.borrow_mut().take();
        drop(previous);
        let target: Rc<dyn WebUiSyslogEmitterInterface> = Rc::new(SyslogTarget {
            sink: Rc::clone(&self.sink),
        });
        *self.receiver.borrow_mut() = Some(receiver.bind(target));
    }

    /// Whether an interface is bound (`is_bound()`).
    pub fn is_bound(&self) -> bool {
        self.receiver.borrow().is_some()
    }
}

/// The `EmitSyslog` of the interface, for callers that have the object itself.
impl WebUiSyslogEmitterInterface for WebUiSyslogEmitter {
    fn emit_syslog(&self, prefix: &str, message: &str) {
        SyslogTarget {
            sink: Rc::clone(&self.sink),
        }
        .emit_syslog(prefix, message);
    }
}
