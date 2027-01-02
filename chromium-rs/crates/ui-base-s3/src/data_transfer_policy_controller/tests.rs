// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the controller stack. The C++ has no unit test for this file.

use super::*;
use crate::data_transfer_endpoint::{DataTransferEndpointOptions, EndpointType};

struct Controller {
    allow_reads: bool,
    registration: RefCell<Option<ControllerRegistration>>,
}

impl DataTransferPolicyController for Controller {
    fn is_clipboard_read_allowed(
        &self,
        _data_src: Option<&DataTransferEndpoint>,
        _data_dst: Option<&DataTransferEndpoint>,
        _size: Option<usize>,
    ) -> bool {
        self.allow_reads
    }

    fn paste_if_allowed(
        &self,
        _data_src: Option<&DataTransferEndpoint>,
        _data_dst: Option<&DataTransferEndpoint>,
        _pasted_content: PastedContent,
        _rfh: Option<&dyn Any>,
        paste_cb: Box<dyn FnOnce(bool)>,
    ) {
        paste_cb(self.allow_reads);
    }

    fn drop_if_allowed(
        &self,
        _data_src: Option<DataTransferEndpoint>,
        _data_dst: Option<DataTransferEndpoint>,
        _filenames: Option<Vec<FileInfo>>,
        drop_cb: Box<dyn FnOnce()>,
    ) {
        drop_cb();
    }
}

fn make(allow_reads: bool) -> Rc<dyn DataTransferPolicyController> {
    let controller: Rc<Controller> = Rc::new(Controller {
        allow_reads,
        registration: RefCell::new(None),
    });
    let dynamic: Rc<dyn DataTransferPolicyController> = controller.clone();
    let registration = register_controller(&dynamic);
    *controller.registration.borrow_mut() = Some(registration);
    dynamic
}

#[test]
fn first_controller_is_base_and_last_is_current() {
    assert!(!has_instance());
    assert!(get().is_none());
    let base = make(false);
    assert!(has_instance());
    let current_is = |expected: &Rc<dyn DataTransferPolicyController>| {
        get().is_some_and(|c| Rc::ptr_eq(&c, expected))
    };
    assert!(current_is(&base));
    let second = make(true);
    assert!(current_is(&second));
    assert!(get_parent_controller(&second).is_some_and(|p| Rc::ptr_eq(&p, &base)));
    assert!(get_parent_controller(&base).is_none());
    drop(second);
    assert!(current_is(&base));
    delete_instance();
    assert!(!has_instance());
    assert!(get().is_none());
}

#[test]
fn controller_policy_is_called() {
    let base = make(true);
    assert!(base.is_clipboard_read_allowed(None, None, Some(4)));
    let result = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&result);
    base.paste_if_allowed(
        None,
        None,
        PastedContent::Size(1),
        None,
        Box::new(move |allowed| *sink.borrow_mut() = Some(allowed)),
    );
    assert_eq!(Some(true), *result.borrow());
    let endpoint = DataTransferEndpoint::from_type(
        EndpointType::ClipboardHistory,
        DataTransferEndpointOptions::default(),
    );
    let dropped = Rc::new(RefCell::new(false));
    let flag = Rc::clone(&dropped);
    base.drop_if_allowed(
        Some(endpoint),
        None,
        None,
        Box::new(move || *flag.borrow_mut() = true),
    );
    assert!(*dropped.borrow());
    delete_instance();
}
