// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `guest_contents_handle`, the port of
//! `guest_contents_handle_unittest.cc`. The C++ test uses a
//! `RenderViewHostTestHarness`. Here fake WebContents and a fake frame stand
//! in for it. The C++ case that passes an empty token is not here: an
//! `UnguessableToken` cannot be empty in Rust.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use chromium_base::token::{SystemRandom, UnguessableToken};
use content_public_s3::web_contents_user_data::WebContentsUserDataHost;

use super::{AttachError, GuestContentsHandle, GuestWebContents};

/// A WebContents of the test. Its outer and inner WebContents are held by
/// `Weak` reference, as the C++ keeps raw pointers.
#[derive(Default)]
struct FakeWebContents {
    user_data: RefCell<HashMap<TypeId, Rc<dyn Any>>>,
    outer: RefCell<Weak<FakeWebContents>>,
    inner: RefCell<Vec<Weak<FakeWebContents>>>,
}

impl FakeWebContents {
    fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }
}

impl WebContentsUserDataHost for FakeWebContents {
    fn set_user_data(&self, key: TypeId, data: Rc<dyn Any>) {
        self.user_data.borrow_mut().insert(key, data);
    }

    fn get_user_data(&self, key: TypeId) -> Option<Rc<dyn Any>> {
        self.user_data.borrow().get(&key).cloned()
    }
}

/// A `content::RenderFrameHost` of the test: it belongs to one WebContents.
struct FakeFrame {
    web_contents: Weak<FakeWebContents>,
}

impl GuestWebContents for FakeWebContents {
    type RenderFrameHost = FakeFrame;

    fn from_render_frame_host(rfh: &FakeFrame) -> Option<Rc<Self>> {
        rfh.web_contents.upgrade()
    }

    fn outer_web_contents(&self) -> Option<Rc<Self>> {
        self.outer.borrow().upgrade()
    }

    fn attach_unowned_inner_web_contents(outer: &Rc<Self>, inner: &Rc<Self>, _rfh: &FakeFrame) {
        outer.inner.borrow_mut().push(Rc::downgrade(inner));
        *inner.outer.borrow_mut() = Rc::downgrade(outer);
    }

    fn detach_unowned_inner_web_contents(outer: &Rc<Self>, inner: &Rc<Self>) {
        outer.inner.borrow_mut().retain(|weak| {
            weak.upgrade()
                .is_some_and(|other| !Rc::ptr_eq(&other, inner))
        });
        *inner.outer.borrow_mut() = Weak::new();
    }

    fn inner_web_contents(&self) -> Vec<Rc<Self>> {
        self.inner
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect()
    }
}

/// `GuestContentsHandleTest`: a guest WebContents, and an outer WebContents
/// with one frame (`outer_delegate_rfh`) that the guest is attached to.
struct Fixture {
    guest_web_contents: Option<Rc<FakeWebContents>>,
    outer_web_contents: Option<Rc<FakeWebContents>>,
    outer_delegate_rfh: FakeFrame,
}

impl Fixture {
    fn new() -> Self {
        let outer_web_contents = FakeWebContents::new();
        let outer_delegate_rfh = FakeFrame {
            web_contents: Rc::downgrade(&outer_web_contents),
        };
        Self {
            guest_web_contents: Some(FakeWebContents::new()),
            outer_web_contents: Some(outer_web_contents),
            outer_delegate_rfh,
        }
    }

    fn guest(&self) -> &Rc<FakeWebContents> {
        self.guest_web_contents.as_ref().expect("the guest exists")
    }

    fn outer(&self) -> &Rc<FakeWebContents> {
        self.outer_web_contents.as_ref().expect("the outer exists")
    }
}

#[test]
fn create_and_get_by_id() {
    let fixture = Fixture::new();
    let id = {
        let handle = GuestContentsHandle::create_for_web_contents(fixture.guest())
            .expect("the handle is created");
        assert!(Rc::ptr_eq(
            &handle,
            &GuestContentsHandle::from_web_contents(&**fixture.guest())
                .expect("the handle is found")
        ));

        let id = handle.id();
        let by_id = GuestContentsHandle::from_id(id).expect("the handle is found by id");
        assert!(Rc::ptr_eq(&handle, &by_id));

        // Test invalid ID. The C++ test also looks up a null token, which
        // `UnguessableToken` cannot hold: `deserialize(0, 0)` gives `None`.
        assert!(
            GuestContentsHandle::<FakeWebContents>::from_id(UnguessableToken::create(
                &SystemRandom
            ))
            .is_none()
        );
        id
    };

    // Destroy the WebContents, which should destroy the handle.
    let mut fixture = fixture;
    fixture.guest_web_contents = None;

    // Handle should no longer be findable by ID.
    assert!(GuestContentsHandle::<FakeWebContents>::from_id(id).is_none());
}

#[test]
fn unique_ids() {
    let fixture = Fixture::new();
    let handle1 = GuestContentsHandle::create_for_web_contents(fixture.guest())
        .expect("the handle is created");

    // Create a second guest WebContents and handle.
    let guest_web_contents2 = FakeWebContents::new();
    let handle2 = GuestContentsHandle::create_for_web_contents(&guest_web_contents2)
        .expect("the handle is created");

    assert_ne!(handle1.id(), handle2.id());

    // Clean up second guest.
    let id1 = handle1.id();
    let id2 = handle2.id();
    drop(guest_web_contents2);
    drop(handle2);
    assert!(GuestContentsHandle::<FakeWebContents>::from_id(id2).is_none());
    // First handle should still exist.
    assert!(GuestContentsHandle::<FakeWebContents>::from_id(id1).is_some());
}

#[test]
fn attach_and_detach() {
    let fixture = Fixture::new();
    let handle = GuestContentsHandle::create_for_web_contents(fixture.guest())
        .expect("the handle is created");

    assert_eq!(
        handle.attach_to_outer_web_contents(&fixture.outer_delegate_rfh),
        Ok(())
    );
    assert!(Rc::ptr_eq(
        &fixture.guest().outer_web_contents().expect("attached"),
        fixture.outer()
    ));
    assert!(fixture
        .outer()
        .inner_web_contents()
        .iter()
        .any(|inner| Rc::ptr_eq(inner, fixture.guest())));

    handle.detach_from_outer_web_contents();
    assert!(fixture.guest().outer_web_contents().is_none());
    assert!(fixture.outer().inner_web_contents().is_empty());
}

#[test]
fn attach_twice_is_an_error() {
    let fixture = Fixture::new();
    let handle = GuestContentsHandle::create_for_web_contents(fixture.guest())
        .expect("the handle is created");
    assert_eq!(
        handle.attach_to_outer_web_contents(&fixture.outer_delegate_rfh),
        Ok(())
    );
    assert_eq!(
        handle.attach_to_outer_web_contents(&fixture.outer_delegate_rfh),
        Err(AttachError::AlreadyAttached)
    );
}

#[test]
fn destroy_guest_contents() {
    let mut fixture = Fixture::new();
    let handle = GuestContentsHandle::create_for_web_contents(fixture.guest())
        .expect("the handle is created");

    assert_eq!(
        handle.attach_to_outer_web_contents(&fixture.outer_delegate_rfh),
        Ok(())
    );
    assert!(fixture
        .outer()
        .inner_web_contents()
        .iter()
        .any(|inner| Rc::ptr_eq(inner, fixture.guest())));

    // Destroy the guest WebContents while it is still attached to the outer
    // WebContents.
    handle.web_contents_destroyed();
    drop(handle);
    fixture.guest_web_contents = None;
    assert!(fixture.outer().inner_web_contents().is_empty());
}

#[test]
fn destroy_outer_web_contents() {
    let mut fixture = Fixture::new();
    let handle = GuestContentsHandle::create_for_web_contents(fixture.guest())
        .expect("the handle is created");

    assert_eq!(
        handle.attach_to_outer_web_contents(&fixture.outer_delegate_rfh),
        Ok(())
    );
    assert!(Rc::ptr_eq(
        &fixture.guest().outer_web_contents().expect("attached"),
        fixture.outer()
    ));

    // Destroy the outer WebContents while it still has a guest WebContents.
    fixture.outer_web_contents = None;
    assert!(fixture.guest().outer_web_contents().is_none());
}
