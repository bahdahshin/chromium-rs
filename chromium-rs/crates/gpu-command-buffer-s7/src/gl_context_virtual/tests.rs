// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/gl_context_virtual_unittest.cc`: the three
//! tests of `GLContextVirtualTest`.
//!
//! The C++ tests run on `gl::GLContextStub`, the GL mock and `MockGLES2Decoder`.
//! `gl_context_stub.cc` is in no slice, so [`BaseContextStub`] is a fake of it:
//! the same platform part, with the reset status that the GL mock gave it. The
//! GL mock's `GetError` and `GetString` answers are in [`FakeRealApi`].

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use chromium_base::metrics::Histograms;
use gpu_command_buffer_s3::gl_context_virtual_delegate::GlContextVirtualDelegate;
use ui_gl_s1::gl_bindings::{DriverGlBindings, GlApi, RealGlApi};
use ui_gl_s1::gl_context::{
    GlContext, GlContextAttribs, GlContextImpl, GlPlatform, GlSurface, OwnedExtensions, GL_NO_ERROR,
};
use ui_gl_s1::gl_share_group::GlShareGroup;

use super::{GlContextVirtual, GL_UNKNOWN_CONTEXT_RESET_EXT};
use crate::query_manager::QueryManager;

/// `GL_GUILTY_CONTEXT_RESET_ARB`. The GL mock returns it in the test, and the
/// value is checked against `gl2ext.h` by the tests of `ui-gl-s1`.
const GL_GUILTY_CONTEXT_RESET: u32 = 0x8253;

/// `MockGLES2Decoder`: the decoder of a virtual context. Its `initialized()`
/// answer and its `PauseTransformFeedback()` calls are the ones that the test
/// sets and checks.
#[derive(Default)]
struct MockDecoder {
    /// `initialized()`.
    initialized: Cell<bool>,
    /// The number of `PauseTransformFeedback()` calls.
    pause_transform_feedback_calls: Cell<u32>,
}

impl GlContextVirtualDelegate for MockDecoder {
    type ContextState = ();
    type QueryManager = QueryManager;

    fn initialized(&self) -> bool {
        self.initialized.get()
    }

    fn get_context_state(&mut self) -> Option<&Self::ContextState> {
        None
    }

    fn restore_state(&mut self, _prev_state: Option<&Self::ContextState>) {}

    fn restore_global_state(&self) {}

    fn clear_all_attributes(&self) {}

    fn restore_active_texture(&self) {}

    fn restore_all_texture_unit_and_sampler_bindings(
        &self,
        _prev_state: Option<&Self::ContextState>,
    ) {
    }

    fn restore_active_texture_unit_binding(&self, _target: u32) {}

    fn restore_buffer_binding(&mut self, _target: u32) {}

    fn restore_buffer_bindings(&self) {}

    fn restore_framebuffer_bindings(&self) {}

    fn restore_renderbuffer_bindings(&mut self) {}

    fn restore_program_bindings(&self) {}

    fn restore_texture_unit_bindings(&self, _unit: u32) {}

    fn restore_vertex_attrib_array(&mut self, _index: u32) {}

    fn restore_all_external_texture_bindings_if_needed(&mut self) {}

    fn pause_transform_feedback(&mut self) {
        self.pause_transform_feedback_calls
            .set(self.pause_transform_feedback_calls.get() + 1);
    }

    fn get_query_manager(&mut self) -> Option<&mut Self::QueryManager> {
        None
    }
}

/// The GL that the real context gives: `GetString` and the extensions. The GL
/// mock of the test answers `GL_VERSION` with "2.0" and no extensions.
struct FakeRealApi;

impl GlApi for FakeRealApi {
    fn get_string(&self, name: u32) -> Option<String> {
        match name {
            GL_VERSION => Some("2.0".to_owned()),
            GL_EXTENSIONS => Some(String::new()),
            _ => None,
        }
    }

    fn current_extensions_string(&self) -> String {
        String::new()
    }

    fn get_integerv(&self, _name: u32) -> i32 {
        0
    }

    fn pixel_storei(&self, _name: u32, _value: i32) {}
}

impl RealGlApi for FakeRealApi {
    fn set_disabled_extensions(&self, _disabled: &str) {}

    fn initialize(&self, _driver: &dyn DriverGlBindings) {}

    fn clear_cached_gl_extensions(&self) {}

    fn set_version(&self, _version: ui_gl_s1::gl_version_info::GlVersionInfo) {}
}

/// `GL_VERSION` and `GL_EXTENSIONS` of `gl2.h`.
const GL_VERSION: u32 = 0x1F02;
/// See [`GL_VERSION`].
const GL_EXTENSIONS: u32 = 0x1F03;

/// The driver bindings do nothing.
struct FakeDriver;

impl DriverGlBindings for FakeDriver {
    fn initialize_static_bindings(
        &self,
        _get_proc_address: ui_gl_s1::gl_bindings::GlGetProcAddressProc,
    ) {
    }

    fn initialize_dynamic_bindings(
        &self,
        _get_proc_address: ui_gl_s1::gl_bindings::GlGetProcAddressProc,
        _version: &ui_gl_s1::gl_version_info::GlVersionInfo,
        _extensions: &ui_gfx_s1::extension_set::ExtensionSet<'_>,
    ) {
    }

    fn clear_bindings(&self) {}
}

/// The platform of the tests.
struct FakePlatform {
    command_line: CommandLine,
    histograms: Histograms,
}

impl GlPlatform for FakePlatform {
    fn command_line(&self) -> &CommandLine {
        &self.command_line
    }

    fn get_gl_proc_address(&self) -> ui_gl_s1::gl_bindings::GlGetProcAddressProc {
        |_name| None
    }

    fn create_driver(&self) -> Box<dyn DriverGlBindings> {
        Box::new(FakeDriver)
    }

    fn create_real_gl_api(&self) -> Rc<dyn RealGlApi> {
        Rc::new(FakeRealApi)
    }

    fn create_trace_api(&self, api: Box<dyn GlApi>) -> Box<dyn GlApi> {
        api
    }

    fn create_log_api(&self, api: Box<dyn GlApi>) -> Box<dyn GlApi> {
        api
    }

    fn current_implementation(&self) -> ui_gl_s1::gl_context::GlImplementation {
        ui_gl_s1::gl_context::GlImplementation::MockGl
    }

    fn record_boolean_histogram(&self, name: &str, sample: bool) {
        self.histograms.record(name, i64::from(sample));
    }
}

/// The surface of the tests, which is offscreen, as `GetGLSurface()` is.
struct FakeSurface {
    current: Cell<bool>,
}

impl GlSurface for FakeSurface {
    fn is_offscreen(&self) -> bool {
        true
    }

    fn is_current(&self) -> bool {
        self.current.get()
    }

    fn on_make_current(&self, _context: &GlContext) -> bool {
        self.current.set(true);
        true
    }

    fn surface_id(&self) -> usize {
        1
    }
}

/// `gl::GLContextStub`: the base context that the virtual contexts share. Its
/// reset status comes from `script`, as the GL mock's `GetGraphicsResetStatusARB`
/// did. A reset is sticky: once one is seen, the context keeps reporting it.
struct BaseContextStub {
    extensions: OwnedExtensions,
    script: RefCell<VecDeque<u32>>,
    sticky_reset: Cell<u32>,
}

impl BaseContextStub {
    fn new(extensions: &[&str]) -> Self {
        Self {
            extensions: extensions.iter().map(|name| (*name).to_owned()).collect(),
            script: RefCell::new(VecDeque::new()),
            sticky_reset: Cell::new(GL_NO_ERROR),
        }
    }
}

impl GlContextImpl for BaseContextStub {
    fn release_current(&self, context: &GlContext, surface: Option<&Rc<dyn GlSurface>>) {
        context.base_set_current(surface);
    }

    fn is_current(&self, context: &GlContext, _surface: Option<&Rc<dyn GlSurface>>) -> bool {
        GlContext::get_current().is_some_and(|current| std::ptr::eq(Rc::as_ptr(&current), context))
    }

    fn get_handle(&self, _context: &GlContext) -> Option<usize> {
        Some(1)
    }

    fn get_extensions(&self, _context: &GlContext) -> OwnedExtensions {
        self.extensions.clone()
    }

    fn reset_extensions(&self, _context: &GlContext) {}

    fn make_current_impl(&self, context: &GlContext, surface: &Rc<dyn GlSurface>) -> bool {
        context.set_current(Some(surface));
        true
    }

    fn initialize_impl(
        &self,
        _context: &GlContext,
        _compatible_surface: &Rc<dyn GlSurface>,
        _attribs: &GlContextAttribs,
    ) -> bool {
        true
    }

    fn check_sticky_graphics_reset_status_impl(&self, _context: &GlContext) -> u32 {
        if self.sticky_reset.get() != GL_NO_ERROR {
            return self.sticky_reset.get();
        }
        let status = self.script.borrow_mut().pop_front().unwrap_or(GL_NO_ERROR);
        self.sticky_reset.set(status);
        status
    }
}

/// `GLContextVirtualTest::SetUp`: a fresh decoder, which is `decoder_`.
fn new_decoder() -> Rc<RefCell<MockDecoder>> {
    Rc::new(RefCell::new(MockDecoder::default()))
}

/// The platform, with the default command line.
fn new_platform() -> Rc<dyn GlPlatform> {
    Rc::new(FakePlatform {
        command_line: CommandLine::from_argv(["test"]),
        histograms: Histograms::default(),
    })
}

/// `GetGLSurface()`.
fn new_surface() -> Rc<dyn GlSurface> {
    Rc::new(FakeSurface {
        current: Cell::new(false),
    })
}

/// `gl::GLContextStub` with `share_group`, and the share group's shared
/// context set to it, as the C++ tests do.
fn new_base_context(
    platform: &Rc<dyn GlPlatform>,
    extensions: &[&str],
) -> (
    Rc<GlContext>,
    Rc<RefCell<GlShareGroup>>,
    Rc<BaseContextStub>,
) {
    let share_group = GlShareGroup::new();
    let stub = Rc::new(BaseContextStub::new(extensions));
    let base = GlContext::new(
        Some(Rc::clone(&share_group)),
        Rc::clone(platform),
        Box::new(BaseContextStubHandle(Rc::clone(&stub))),
    );
    share_group
        .borrow_mut()
        .set_shared_context(base.context_id());
    (base, share_group, stub)
}

/// Lets the test keep a handle to the stub that the context owns.
struct BaseContextStubHandle(Rc<BaseContextStub>);

impl GlContextImpl for BaseContextStubHandle {
    fn release_current(&self, context: &GlContext, surface: Option<&Rc<dyn GlSurface>>) {
        self.0.release_current(context, surface);
    }

    fn is_current(&self, context: &GlContext, surface: Option<&Rc<dyn GlSurface>>) -> bool {
        self.0.is_current(context, surface)
    }

    fn get_handle(&self, context: &GlContext) -> Option<usize> {
        self.0.get_handle(context)
    }

    fn get_extensions(&self, context: &GlContext) -> OwnedExtensions {
        self.0.get_extensions(context)
    }

    fn reset_extensions(&self, context: &GlContext) {
        self.0.reset_extensions(context);
    }

    fn make_current_impl(&self, context: &GlContext, surface: &Rc<dyn GlSurface>) -> bool {
        self.0.make_current_impl(context, surface)
    }

    fn initialize_impl(
        &self,
        context: &GlContext,
        compatible_surface: &Rc<dyn GlSurface>,
        attribs: &GlContextAttribs,
    ) -> bool {
        self.0.initialize_impl(context, compatible_surface, attribs)
    }

    fn check_sticky_graphics_reset_status_impl(&self, context: &GlContext) -> u32 {
        self.0.check_sticky_graphics_reset_status_impl(context)
    }
}

/// A virtual context of `shared` for `decoder`, as `GLContextVirtual(share_group,
/// shared_context, decoder->AsWeakPtr())` makes it.
fn new_virtual_context(
    platform: &Rc<dyn GlPlatform>,
    share_group: &Rc<RefCell<GlShareGroup>>,
    shared: &Rc<GlContext>,
    decoder: &Rc<RefCell<MockDecoder>>,
) -> Rc<GlContext> {
    GlContextVirtual::<MockDecoder>::create(
        Rc::clone(platform),
        Rc::clone(share_group),
        Rc::clone(shared),
        Rc::downgrade(decoder),
    )
}

/// Tests that destroying a GLContextVirtual doesn't leave stale state that
/// prevents a new one from initializing.
#[test]
fn gl_context_virtual_reinitialize() {
    let platform = new_platform();
    let decoder = new_decoder();
    let surface = new_surface();
    {
        let (base, share_group, _stub) = new_base_context(&platform, &[]);
        let context = new_virtual_context(&platform, &share_group, &base, &decoder);
        assert!(context.initialize(&surface, &GlContextAttribs::default()));
        assert!(context.make_current(&surface));
    }
    {
        let (base, share_group, _stub) = new_base_context(&platform, &[]);
        let context = new_virtual_context(&platform, &share_group, &base, &decoder);
        assert!(context.initialize(&surface, &GlContextAttribs::default()));
        assert!(context.make_current(&surface));
    }
}

/// Tests that CheckStickyGraphicsResetStatus gets the state from the real
/// context, but "virtualizes" the guilty party (i.e. makes it unknown).
#[test]
fn gl_context_virtual_check_sticky_graphics_reset_status() {
    let platform = new_platform();
    let decoder = new_decoder();
    let surface = new_surface();
    let (base, share_group, stub) = new_base_context(&platform, &["GL_KHR_robustness"]);
    let context = new_virtual_context(&platform, &share_group, &base, &decoder);
    assert!(context.initialize(&surface, &GlContextAttribs::default()));
    assert!(context.make_current(&surface));

    // If no reset, GLContextVirtual should report no error.
    stub.script.borrow_mut().push_back(GL_NO_ERROR);
    assert_eq!(GL_NO_ERROR, context.check_sticky_graphics_reset_status());

    // If reset, GLContextVirtual should report an error, but with an unknown
    // guilty context.
    stub.script.borrow_mut().push_back(GL_GUILTY_CONTEXT_RESET);
    assert_eq!(
        GL_UNKNOWN_CONTEXT_RESET_EXT,
        context.check_sticky_graphics_reset_status()
    );
    // The underlying real context still knows, though.
    assert_eq!(
        GL_GUILTY_CONTEXT_RESET,
        base.check_sticky_graphics_reset_status()
    );
}

/// Tests that transform feedback is paused on the current context when
/// creating a new virtual context. The state restorer is not set up
/// when the new virtual context is made virtually current for the
/// first time, so transform feedback must be paused manually.
#[test]
fn gl_context_virtual_pause_transform_feedback_on_switch_to_uninitialized() {
    let platform = new_platform();
    let surface = new_surface();
    let decoder = new_decoder();
    let (base, share_group, _stub) = new_base_context(&platform, &[]);

    let context_a = new_virtual_context(&platform, &share_group, &base, &decoder);
    assert!(context_a.initialize(&surface, &GlContextAttribs::default()));
    assert!(context_a.make_current(&surface));

    let decoder_c = new_decoder();
    let context_c = new_virtual_context(&platform, &share_group, &base, &decoder_c);

    // As the C++ test, the expectation on `PauseTransformFeedback()` only
    // counts the calls made from here on. The pause that `context_a` made
    // while it became current above is not one of them.
    decoder.borrow().initialized.set(true);
    decoder_c.borrow().initialized.set(false);
    let pauses_before = decoder.borrow().pause_transform_feedback_calls.get();

    assert!(context_c.initialize(&surface, &GlContextAttribs::default()));
    assert_eq!(
        1,
        decoder.borrow().pause_transform_feedback_calls.get() - pauses_before
    );
}
