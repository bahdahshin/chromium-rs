// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/data_transfer_policy/data_transfer_policy_controller.h` and
//! `.cc`.
//!
//! A [`DataTransferPolicyController`] decides whether clipboard reads, pastes and
//! drops are allowed. Controllers form a stack. The first controller registered
//! is the base, and the last one registered is the current one. Each controller
//! can ask for its parent in the stack.
//!
//! The C++ keeps raw pointers in process-wide statics. Here the stack is per
//! thread, and it holds `Weak` references. A controller unregisters when its
//! [`ControllerRegistration`] is dropped.
//!
//! `content::RenderFrameHost` is not in any crate. The paste call passes it as
//! `&dyn Any`, which the implementation of the caller's choice downcasts.

use std::any::Any;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use crate::data_transfer_endpoint::DataTransferEndpoint;

/// `ui::FileInfo`: a file that is dragged or pasted. The fields are
/// `base::FilePath`, as `PathBuf` here. `ui/base/clipboard/file_info.h` is
/// outside this crate; only the data type is ported.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileInfo {
    /// The path of the file.
    pub path: PathBuf,
    /// The name shown to the user, if any.
    pub display_name: PathBuf,
}

impl FileInfo {
    /// `FileInfo(const FilePath& path, const FilePath& display_name)`.
    pub fn new(path: PathBuf, display_name: PathBuf) -> Self {
        Self { path, display_name }
    }
}

/// The content that is pasted: its size, or the files.
/// `std::variant<size_t, std::vector<base::FilePath>>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PastedContent {
    /// The size of the pasted data, in bytes.
    Size(usize),
    /// The files that are pasted.
    Files(Vec<PathBuf>),
}

/// `ui::DataTransferPolicyController`: decides whether data may be read, pasted
/// or dropped.
pub trait DataTransferPolicyController {
    /// `IsClipboardReadAllowed(data_src, data_dst, size)`.
    fn is_clipboard_read_allowed(
        &self,
        data_src: Option<&DataTransferEndpoint>,
        data_dst: Option<&DataTransferEndpoint>,
        size: Option<usize>,
    ) -> bool;

    /// `PasteIfAllowed(data_src, data_dst, pasted_content, rfh, paste_cb)`.
    /// `paste_cb` is called with whether the paste is allowed.
    fn paste_if_allowed(
        &self,
        data_src: Option<&DataTransferEndpoint>,
        data_dst: Option<&DataTransferEndpoint>,
        pasted_content: PastedContent,
        rfh: Option<&dyn Any>,
        paste_cb: Box<dyn FnOnce(bool)>,
    );

    /// `DropIfAllowed(data_src, data_dst, filenames, drop_cb)`. `drop_cb` is
    /// called when the drop is done.
    fn drop_if_allowed(
        &self,
        data_src: Option<DataTransferEndpoint>,
        data_dst: Option<DataTransferEndpoint>,
        filenames: Option<Vec<FileInfo>>,
        drop_cb: Box<dyn FnOnce()>,
    );
}

/// The registered controllers of this thread.
#[derive(Default)]
struct ControllerStack {
    /// `g_base_controller`: the first controller registered, while it lives.
    base: Option<Weak<dyn DataTransferPolicyController>>,
    /// `GetControllerStack()`, in registration order.
    stack: Vec<Weak<dyn DataTransferPolicyController>>,
    /// `g_data_transfer_policy_controller_`: the last one in the stack.
    current: Option<Weak<dyn DataTransferPolicyController>>,
}

thread_local! {
    static CONTROLLERS: RefCell<ControllerStack> = RefCell::new(ControllerStack::default());
}

/// `DataTransferPolicyController::Get()`: the current controller, if there is a
/// base controller.
pub fn get() -> Option<Rc<dyn DataTransferPolicyController>> {
    CONTROLLERS.with(|controllers| {
        let controllers = controllers.borrow();
        controllers.base.as_ref()?;
        controllers.current.as_ref().and_then(Weak::upgrade)
    })
}

/// `DataTransferPolicyController::HasInstance()`: whether a base controller is
/// registered.
pub fn has_instance() -> bool {
    CONTROLLERS.with(|controllers| controllers.borrow().base.is_some())
}

/// `DataTransferPolicyController::DeleteInstance()`.
///
/// C++ deletes the base controller. Here the object is owned by its creator, so
/// this only removes the base controller from the stack. The owner drops it.
pub fn delete_instance() {
    let base = CONTROLLERS.with(|controllers| controllers.borrow().base.clone());
    if let Some(base) = base {
        unregister(&base);
    }
}

/// Registers a controller, as its constructor does. The first one is the base.
/// The returned registration unregisters the controller when it is dropped.
pub fn register_controller(
    controller: &Rc<dyn DataTransferPolicyController>,
) -> ControllerRegistration {
    let weak = Rc::downgrade(controller);
    CONTROLLERS.with(|controllers| {
        let mut controllers = controllers.borrow_mut();
        if controllers.base.is_none() {
            controllers.base = Some(weak.clone());
            controllers.stack.insert(0, weak.clone());
        } else {
            controllers.stack.push(weak.clone());
        }
        controllers.current = controllers.stack.last().cloned();
    });
    ControllerRegistration { controller: weak }
}

/// `GetParentController()`: the controller before `controller` in the stack, if
/// any.
pub fn get_parent_controller(
    controller: &Rc<dyn DataTransferPolicyController>,
) -> Option<Rc<dyn DataTransferPolicyController>> {
    CONTROLLERS.with(|controllers| {
        let controllers = controllers.borrow();
        let position = controllers
            .stack
            .iter()
            .position(|entry| Weak::ptr_eq(entry, &Rc::downgrade(controller)))?;
        if position == 0 {
            return None;
        }
        controllers.stack.get(position - 1).and_then(Weak::upgrade)
    })
}

/// Removes a controller from the stack. Its destructor does this in C++.
fn unregister(controller: &Weak<dyn DataTransferPolicyController>) {
    CONTROLLERS.with(|controllers| {
        let mut controllers = controllers.borrow_mut();
        controllers
            .stack
            .retain(|entry| !Weak::ptr_eq(entry, controller));
        if controllers
            .base
            .as_ref()
            .is_some_and(|base| Weak::ptr_eq(base, controller))
        {
            controllers.base = None;
        }
        controllers.current = if controllers.base.is_some() {
            controllers.stack.last().cloned()
        } else {
            None
        };
    });
}

/// Unregisters a controller when it is dropped. Keep it in the controller.
#[must_use]
pub struct ControllerRegistration {
    controller: Weak<dyn DataTransferPolicyController>,
}

impl Drop for ControllerRegistration {
    fn drop(&mut self) {
        unregister(&self.controller);
    }
}

#[cfg(test)]
mod tests;
