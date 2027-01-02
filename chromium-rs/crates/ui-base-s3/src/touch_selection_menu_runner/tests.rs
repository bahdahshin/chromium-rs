// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the runner registration. The C++ has no unit test for this file.

use super::*;

struct Client;

impl TouchSelectionMenuClient for Client {
    fn is_command_id_enabled(&self, _command_id: i32, can_paste: bool) -> bool {
        can_paste
    }
    fn execute_command(&self, _command_id: i32, _event_flags: i32) {}
    fn run_context_menu(&self) {}
    fn should_show_quick_menu(&self, _can_paste: bool) -> bool {
        false
    }
    fn get_selected_text(&self) -> Vec<u16> {
        Vec::new()
    }
}

struct Runner {
    running: std::cell::Cell<bool>,
}

impl TouchSelectionMenuRunner for Runner {
    fn is_menu_available(
        &self,
        client: Option<&dyn TouchSelectionMenuClient>,
        can_paste: bool,
    ) -> bool {
        client.is_some_and(|c| c.is_command_id_enabled(0, can_paste))
    }

    fn open_menu(
        &self,
        _client: Weak<dyn TouchSelectionMenuClient>,
        _anchor_rect: Rect,
        _handle_image_size: Size,
        _context: NativeHandle<()>,
        _can_paste: bool,
    ) {
        self.running.set(true);
    }

    fn close_menu(&self) {
        self.running.set(false);
    }

    fn is_running(&self) -> bool {
        self.running.get()
    }
}

#[test]
fn runner_is_registered_while_alive() {
    assert!(get_instance().is_none());
    let runner: Rc<dyn TouchSelectionMenuRunner> = Rc::new(Runner {
        running: std::cell::Cell::new(false),
    });
    let registration = register_runner(&runner);
    assert!(get_instance().is_some());
    let client: Rc<dyn TouchSelectionMenuClient> = Rc::new(Client);
    let weak: Weak<dyn TouchSelectionMenuClient> = get_weak_ptr(&client);
    let instance = get_instance();
    if let Some(instance) = instance {
        instance.open_menu(
            weak,
            Rect::default(),
            Size::default(),
            NativeHandle::null(),
            true,
        );
        assert!(instance.is_running());
        assert!(instance.is_menu_available(Some(client.as_ref()), true));
        instance.close_menu();
        assert!(!instance.is_running());
    }
    drop(registration);
    assert!(get_instance().is_none());
}
