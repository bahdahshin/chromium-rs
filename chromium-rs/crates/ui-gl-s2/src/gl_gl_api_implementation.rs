// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_gl_api_implementation.h` and `ui/gl/gl_gl_api_implementation.cc`:
//! the GL API of the context, which maps the formats of OpenGL ES clients to
//! the formats of the driver, and filters the extensions.
//!
//! The functions of the driver are generated in C++ (`GLApiBase`, the
//! `gl_bindings_api_autogen_gl.h` part of the class). They are not in this
//! slice, so the calls that the real API makes are the trait
//! [`GlBaseFunctions`], which the caller supplies.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use ui_gl_s1::gl_bindings::{GlApi, GlClampd};
use ui_gl_s1::gl_context::{get_thread_local_current_gl, set_thread_local_current_gl, CurrentGlOf};
use ui_gl_s1::gl_switches::ENABLE_GPU_SERVICE_LOGGING;
use ui_gl_s1::gl_version_info::GlVersionInfo;

use crate::gl_implementation::{
    filter_gl_extension_list, get_gl_implementation, split_extension_list, GlImplementation,
};

/// `GL_EXTENSIONS`.
pub const GL_EXTENSIONS: u32 = 0x1F03;
/// `GL_NUM_EXTENSIONS`.
const GL_NUM_EXTENSIONS: u32 = 0x821D;
/// `GL_REQUESTABLE_EXTENSIONS_ANGLE`, from ANGLE's GL headers.
pub const GL_REQUESTABLE_EXTENSIONS_ANGLE: u32 = 0x93A8;
/// `GL_NUM_REQUESTABLE_EXTENSIONS_ANGLE`, from ANGLE's GL headers.
const GL_NUM_REQUESTABLE_EXTENSIONS_ANGLE: u32 = 0x93A9;

const GL_RGB: u32 = 0x1907;
const GL_RGBA: u32 = 0x1908;
const GL_RED_EXT: u32 = 0x1903;
const GL_ALPHA: u32 = 0x1906;
const GL_LUMINANCE: u32 = 0x1909;
const GL_LUMINANCE_ALPHA: u32 = 0x190A;
const GL_UNSIGNED_BYTE: u32 = 0x1401;
const GL_UNSIGNED_SHORT: u32 = 0x1403;
const GL_FLOAT: u32 = 0x1406;
const GL_HALF_FLOAT: u32 = 0x140B;
const GL_BGRA_EXT: u32 = 0x80E1;
const GL_HALF_FLOAT_OES: u32 = 0x8D61;
const GL_RG_EXT: u32 = 0x8227;
const GL_R8_EXT: u32 = 0x8229;
const GL_R16_EXT: u32 = 0x822A;
const GL_RG8_EXT: u32 = 0x822B;
const GL_RG16_EXT: u32 = 0x822C;
const GL_R16F_EXT: u32 = 0x822D;
const GL_R32F_EXT: u32 = 0x822E;
const GL_RG16F_EXT: u32 = 0x822F;
const GL_RG32F_EXT: u32 = 0x8230;
const GL_SRGB_EXT: u32 = 0x8C40;
const GL_SRGB8: u32 = 0x8C41;
const GL_SRGB_ALPHA_EXT: u32 = 0x8C42;
const GL_SRGB8_ALPHA8: u32 = 0x8C43;
const GL_RGBA32F: u32 = 0x8814;
const GL_RGB32F: u32 = 0x8815;
const GL_RGBA16F: u32 = 0x881A;
const GL_RGB16F: u32 = 0x881B;

thread_local! {
    /// `g_no_context_current_gl`: the state for when no context is bound.
    /// `None` until [`initialize_static_gl_bindings_gl`] runs, or after
    /// [`clear_bindings_gl`].
    static NO_CONTEXT_CURRENT_GL: RefCell<Option<Rc<RefCell<CurrentGlOf>>>> =
        const { RefCell::new(None) };
    /// `g_null_draw_bindings_enabled`: whether clears and draws are skipped.
    static NULL_DRAW_BINDINGS_ENABLED: Cell<bool> = const { Cell::new(false) };
}

/// The GL functions of the driver that the base API calls. The generated
/// `DriverGL` implements it. Pixel data is given as an address, as in C++; the
/// address is `0` for a null pointer.
#[allow(clippy::too_many_arguments)]
pub trait GlBaseFunctions {
    /// `glGetIntegerv` for one value.
    fn get_integerv(&self, pname: u32) -> i32;
    /// `glGetString`. `None` is a null pointer.
    fn get_string(&self, name: u32) -> Option<String>;
    /// `glGetStringi`. `None` is a null pointer.
    fn get_string_i(&self, name: u32, index: u32) -> Option<String>;
    /// `glGenTextures` for `textures.len()` names.
    fn gen_textures(&self, textures: &mut [u32]);
    fn tex_image_2d(
        &self,
        target: u32,
        level: i32,
        internal_format: i32,
        width: i32,
        height: i32,
        border: i32,
        format: u32,
        type_: u32,
        pixels: usize,
    );
    fn tex_sub_image_2d(
        &self,
        target: u32,
        level: i32,
        xoffset: i32,
        yoffset: i32,
        width: i32,
        height: i32,
        format: u32,
        type_: u32,
        pixels: usize,
    );
    fn tex_storage_2d_ext(
        &self,
        target: u32,
        levels: i32,
        internal_format: u32,
        width: i32,
        height: i32,
    );
    fn tex_storage_mem_2d_ext(
        &self,
        target: u32,
        levels: i32,
        internal_format: u32,
        width: i32,
        height: i32,
        memory: u32,
        offset: u64,
    );
    #[allow(clippy::too_many_arguments)]
    fn tex_storage_mem_flags_2d_angle(
        &self,
        target: u32,
        levels: i32,
        internal_format: u32,
        width: i32,
        height: i32,
        memory: u32,
        offset: u64,
        create_flags: u32,
        usage_flags: u32,
        image_create_info_next: usize,
    );
    fn renderbuffer_storage_ext(&self, target: u32, internal_format: u32, width: i32, height: i32);
    fn renderbuffer_storage_multisample_ext(
        &self,
        target: u32,
        samples: i32,
        internal_format: u32,
        width: i32,
        height: i32,
    );
    fn renderbuffer_storage_multisample(
        &self,
        target: u32,
        samples: i32,
        internal_format: u32,
        width: i32,
        height: i32,
    );
    fn read_pixels(
        &self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        format: u32,
        type_: u32,
        pixels: usize,
    );
    fn clear(&self, mask: u32);
    fn draw_arrays(&self, mode: u32, first: i32, count: i32);
    fn draw_elements(&self, mode: u32, count: i32, type_: u32, indices: usize);
    /// `glClearDepthf`.
    fn clear_depthf(&self, depth: f32);
    /// `glClearDepth`.
    fn clear_depth(&self, depth: f64);
    /// `glDepthRangef`.
    fn depth_rangef(&self, z_near: f32, z_far: f32);
    /// `glDepthRange`.
    fn depth_range(&self, z_near: f64, z_far: f64);
    /// `glPixelStorei`.
    fn pixel_storei(&self, name: u32, value: i32);
    /// Whether `glGetGraphicsResetStatusARB` is loaded.
    fn has_graphics_reset_status_arb(&self) -> bool;
    /// `glGetGraphicsResetStatusARB`.
    fn graphics_reset_status_arb(&self) -> u32;
}

/// `GetInternalFormat`: the internal format the driver uses for `internal_format`.
/// On Mesa with ES 3, `GL_BGRA_EXT` becomes `GL_RGBA`.
pub fn get_internal_format(version: &GlVersionInfo, internal_format: u32) -> u32 {
    if version.is_es3 && version.is_mesa {
        // Mesa bug workaround: Mipmapping does not work when using GL_BGRA_EXT
        if internal_format == GL_BGRA_EXT {
            return GL_RGBA;
        }
    }
    internal_format
}

/// `GetTexInternalFormat`. An unexpected `type_` for `GL_RED_EXT` or `GL_RG_EXT`
/// is `NOTREACHED` in C++, and here the format is kept as it is.
fn get_tex_internal_format(
    version: &GlVersionInfo,
    internal_format: u32,
    _format: u32,
    type_: u32,
) -> u32 {
    let mut gl_internal_format = get_internal_format(version, internal_format);

    // g_version_info must be initialized when this function is bound.
    if version.is_es3 {
        if internal_format == GL_RED_EXT {
            // GL_EXT_texture_rg case in ES2.
            match type_ {
                GL_UNSIGNED_BYTE => gl_internal_format = GL_R8_EXT,
                GL_UNSIGNED_SHORT => gl_internal_format = GL_R16_EXT,
                GL_HALF_FLOAT_OES | GL_HALF_FLOAT => gl_internal_format = GL_R16F_EXT,
                GL_FLOAT => gl_internal_format = GL_R32F_EXT,
                _ => {}
            }
            return gl_internal_format;
        } else if internal_format == GL_RG_EXT {
            // GL_EXT_texture_rg case in ES2.
            match type_ {
                GL_UNSIGNED_BYTE => gl_internal_format = GL_RG8_EXT,
                GL_UNSIGNED_SHORT => gl_internal_format = GL_RG16_EXT,
                GL_HALF_FLOAT | GL_HALF_FLOAT_OES => gl_internal_format = GL_RG16F_EXT,
                GL_FLOAT => gl_internal_format = GL_RG32F_EXT,
                _ => {}
            }
            return gl_internal_format;
        }
    }

    if version.is_at_least_gles(3, 0) {
        match internal_format {
            GL_SRGB_EXT => gl_internal_format = GL_SRGB8,
            GL_SRGB_ALPHA_EXT => gl_internal_format = GL_SRGB8_ALPHA8,
            _ => {}
        }
    }

    if version.is_es2 {
        return gl_internal_format;
    }

    // For ES3, use sized float/half_float internal formats whenever posssible.
    if type_ == GL_FLOAT {
        match internal_format {
            // We need to map all the unsized internal formats from ES2 clients.
            GL_RGBA => gl_internal_format = GL_RGBA32F,
            GL_RGB => gl_internal_format = GL_RGB32F,
            // We can't assert here because if the client context is ES3,
            // all sized internal_format will reach here.
            _ => {}
        }
    } else if type_ == GL_HALF_FLOAT_OES || type_ == GL_HALF_FLOAT {
        match internal_format {
            GL_RGBA => gl_internal_format = GL_RGBA16F,
            GL_RGB => gl_internal_format = GL_RGB16F,
            _ => {}
        }
    }

    gl_internal_format
}

/// `GetTexFormat`: the format for `format`. ES 3 has no `GL_SRGB_EXT` formats,
/// they become `GL_RGB` and `GL_RGBA`.
fn get_tex_format(version: &GlVersionInfo, format: u32) -> u32 {
    let mut gl_format = format;
    if version.is_at_least_gles(3, 0) {
        match format {
            GL_SRGB_EXT => gl_format = GL_RGB,
            GL_SRGB_ALPHA_EXT => gl_format = GL_RGBA,
            _ => {}
        }
    }
    gl_format
}

/// `GetPixelType`: the pixel type for `type_`. ES 3 uses `GL_HALF_FLOAT`,
/// except for the luminance and alpha formats.
fn get_pixel_type(version: &GlVersionInfo, type_: u32, format: u32) -> u32 {
    if !version.is_es2 && type_ == GL_HALF_FLOAT_OES {
        // For ES3+, use HALF_FLOAT instead of HALF_FLOAT_OES whenever possible.
        return match format {
            GL_LUMINANCE | GL_LUMINANCE_ALPHA | GL_ALPHA => type_,
            _ => GL_HALF_FLOAT,
        };
    }
    type_
}

/// `InitializeStaticGLBindingsGL`: creates the state for when no context is
/// bound, on this thread.
pub fn initialize_static_gl_bindings_gl() {
    let state = CurrentGlOf {
        api: Some(Rc::new(NoContextGlApi)),
        driver: None,
        version: None,
    };
    NO_CONTEXT_CURRENT_GL.with(|c| *c.borrow_mut() = Some(Rc::new(RefCell::new(state))));
}

/// `GetThreadLocalCurrentGL`: the GL state that is current on this thread.
pub fn get_thread_local_current_gl_state() -> Option<Rc<RefCell<CurrentGlOf>>> {
    get_thread_local_current_gl()
}

/// `SetThreadLocalCurrentGL`. `None` makes the no-context state current, if
/// it was initialized.
pub fn set_thread_local_current_gl_state(current: Option<Rc<RefCell<CurrentGlOf>>>) {
    let state = current.or_else(|| NO_CONTEXT_CURRENT_GL.with(|c| c.borrow().clone()));
    set_thread_local_current_gl(state);
}

/// `ClearBindingsGL`: drops the no-context state and clears the current state
/// of this thread.
pub fn clear_bindings_gl() {
    NO_CONTEXT_CURRENT_GL.with(|c| *c.borrow_mut() = None);
    set_thread_local_current_gl(None);
}

/// `SetNullDrawGLBindingsEnabled`: returns the earlier setting.
pub fn set_null_draw_bindings_enabled(enabled: bool) -> bool {
    NULL_DRAW_BINDINGS_ENABLED.with(|c| c.replace(enabled))
}

/// `GetNullDrawBindingsEnabled`.
pub fn get_null_draw_bindings_enabled() -> bool {
    NULL_DRAW_BINDINGS_ENABLED.with(Cell::get)
}

/// `GLApiBase`: the base of the real API, which holds the driver. A call made
/// before the driver is set does nothing, where C++ dereferences a null
/// pointer.
pub struct GlApiBase {
    driver: RefCell<Option<Rc<dyn GlBaseFunctions>>>,
}

impl GlApiBase {
    /// `GLApiBase::GLApiBase`.
    pub fn new() -> Self {
        Self {
            driver: RefCell::new(None),
        }
    }

    /// `GLApiBase::InitializeBase`.
    pub fn initialize_base(&self, driver: Rc<dyn GlBaseFunctions>) {
        *self.driver.borrow_mut() = Some(driver);
    }

    /// Runs `call` on the driver, if one is set.
    fn with_driver(&self, call: impl FnOnce(&dyn GlBaseFunctions)) {
        let driver = self.driver.borrow().clone();
        if let Some(driver) = driver {
            call(driver.as_ref());
        }
    }

    /// The driver, or `None` before it is set.
    fn driver(&self) -> Option<Rc<dyn GlBaseFunctions>> {
        self.driver.borrow().clone()
    }
}

impl Default for GlApiBase {
    fn default() -> Self {
        Self::new()
    }
}

/// `RealGLApi`: the GL API of a real context. It converts the formats of the
/// client to the formats of the driver, skips draws when null draw bindings
/// are on, and reports only the extensions that are not disabled.
pub struct RealGlApi {
    base: GlApiBase,
    logging_enabled: bool,
    disabled_exts: RefCell<Vec<String>>,
    // Filtered GL_EXTENSIONS we return to glGetString(i) calls.
    filtered_exts: RefCell<Vec<String>>,
    filtered_exts_str: RefCell<String>,
    // Filtered GL_REQUESTABLE_EXTENSIONS_ANGLE we return to glGetString(i) calls.
    filtered_requestable_exts: RefCell<Vec<String>>,
    filtered_requestable_exts_str: RefCell<String>,
    // C++ holds a null pointer until set_version is called. Here the default
    // version is used until then.
    version: RefCell<GlVersionInfo>,
}

impl RealGlApi {
    /// `RealGLApi::RealGLApi`: logging is on when the command line asks for it.
    pub fn new(command_line: &CommandLine) -> Self {
        Self {
            base: GlApiBase::new(),
            logging_enabled: command_line.has_switch(ENABLE_GPU_SERVICE_LOGGING),
            disabled_exts: RefCell::new(Vec::new()),
            filtered_exts: RefCell::new(Vec::new()),
            filtered_exts_str: RefCell::new(String::new()),
            filtered_requestable_exts: RefCell::new(Vec::new()),
            filtered_requestable_exts_str: RefCell::new(String::new()),
            version: RefCell::new(GlVersionInfo::default()),
        }
    }

    /// `RealGLApi::Initialize`: binds the functions of `driver`.
    pub fn initialize(&self, driver: Rc<dyn GlBaseFunctions>) {
        self.base.initialize_base(driver);
    }

    /// `RealGLApi::SetDisabledExtensions`: the extensions in `disabled_extensions`,
    /// separated by commas, semicolons or spaces, are hidden from the client.
    pub fn set_disabled_extensions(&self, disabled_extensions: &str) {
        self.clear_cached_gl_extensions();
        self.disabled_exts.borrow_mut().clear();
        if disabled_extensions.is_empty() {
            return;
        }
        *self.disabled_exts.borrow_mut() = disabled_extensions
            .split([',', ' ', ';'])
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect();
    }

    /// `RealGLApi::ClearCachedGLExtensions`.
    pub fn clear_cached_gl_extensions(&self) {
        self.filtered_exts.borrow_mut().clear();
        self.filtered_exts_str.borrow_mut().clear();
        self.filtered_requestable_exts.borrow_mut().clear();
        self.filtered_requestable_exts_str.borrow_mut().clear();
    }

    /// Whether the command line asked for GPU service logging. The skipped
    /// draw calls are logged in C++ when it is on, and are not logged here.
    pub fn is_logging_enabled(&self) -> bool {
        self.logging_enabled
    }

    /// `RealGLApi::set_version`: the version that the conversions use.
    pub fn set_version(&self, version: GlVersionInfo) {
        *self.version.borrow_mut() = version;
    }

    /// `RealGLApi::glGetIntegervFn`.
    pub fn get_integerv_fn(&self, pname: u32) -> i32 {
        if !self.disabled_exts.borrow().is_empty() {
            if pname == GL_NUM_EXTENSIONS {
                self.initialize_filtered_extensions_if_needed();
                return self.filtered_exts.borrow().len() as i32;
            }
            if pname == GL_NUM_REQUESTABLE_EXTENSIONS_ANGLE {
                self.initialize_filtered_requestable_extensions_if_needed();
                return self.filtered_requestable_exts.borrow().len() as i32;
            }
        }
        let mut value = 0;
        self.base
            .with_driver(|driver| value = driver.get_integerv(pname));
        value
    }

    /// `RealGLApi::glGetStringFn`. `None` is a null pointer.
    pub fn get_string_fn(&self, name: u32) -> Option<String> {
        if !self.disabled_exts.borrow().is_empty() {
            if name == GL_EXTENSIONS {
                self.initialize_filtered_extensions_if_needed();
                return Some(self.filtered_exts_str.borrow().clone());
            }
            if name == GL_REQUESTABLE_EXTENSIONS_ANGLE {
                self.initialize_filtered_requestable_extensions_if_needed();
                return Some(self.filtered_requestable_exts_str.borrow().clone());
            }
        }
        self.base
            .driver()
            .and_then(|driver| driver.get_string(name))
    }

    /// `RealGLApi::glGetStringiFn`. `None` is a null pointer.
    pub fn get_stringi_fn(&self, name: u32, index: u32) -> Option<String> {
        if !self.disabled_exts.borrow().is_empty() {
            if name == GL_EXTENSIONS {
                self.initialize_filtered_extensions_if_needed();
                return self.filtered_exts.borrow().get(index as usize).cloned();
            }
            if name == GL_REQUESTABLE_EXTENSIONS_ANGLE {
                self.initialize_filtered_requestable_extensions_if_needed();
                return self
                    .filtered_requestable_exts
                    .borrow()
                    .get(index as usize)
                    .cloned();
            }
        }
        self.base
            .driver()
            .and_then(|driver| driver.get_string_i(name, index))
    }

    /// `RealGLApi::glGenTexturesFn`: generates `textures.len()` names. When the
    /// first name is 0 on a real driver, the reset status is checked.
    ///
    /// # Panics
    ///
    /// Panics if the first name is 0 and the driver has no
    /// `glGetGraphicsResetStatusARB`, or the reset status is `GL_NO_ERROR`.
    /// This is the C++ `CHECK`.
    pub fn gen_textures_fn(&self, textures: &mut [u32]) {
        self.base
            .with_driver(|driver| driver.gen_textures(textures));
        if get_gl_implementation() != GlImplementation::MockGl && textures.first() == Some(&0) {
            // On texture generation failure (id = 0), check the reset status. This
            // should not be GL_NO_ERROR.
            let driver = self.base.driver();
            assert!(
                driver
                    .as_ref()
                    .is_some_and(|driver| driver.has_graphics_reset_status_arb()),
                "glGetGraphicsResetStatusARB is not loaded"
            );
            let status = driver.map_or(0, |driver| driver.graphics_reset_status_arb());
            assert_ne!(status, /*GL_NO_ERROR*/ 0, "texture generation failed");
        }
    }

    /// `RealGLApi::glTexImage2DFn`.
    #[allow(clippy::too_many_arguments)]
    pub fn tex_image_2d_fn(
        &self,
        target: u32,
        level: i32,
        internalformat: i32,
        width: i32,
        height: i32,
        border: i32,
        format: u32,
        type_: u32,
        pixels: usize,
    ) {
        let version = self.version.borrow();
        let gl_internal_format =
            get_tex_internal_format(&version, internalformat as u32, format, type_);
        let gl_format = get_tex_format(&version, format);
        let gl_type = get_pixel_type(&version, type_, format);
        self.base.with_driver(|driver| {
            driver.tex_image_2d(
                target,
                level,
                gl_internal_format as i32,
                width,
                height,
                border,
                gl_format,
                gl_type,
                pixels,
            )
        });
    }

    /// `RealGLApi::glTexSubImage2DFn`.
    #[allow(clippy::too_many_arguments)]
    pub fn tex_sub_image_2d_fn(
        &self,
        target: u32,
        level: i32,
        xoffset: i32,
        yoffset: i32,
        width: i32,
        height: i32,
        format: u32,
        type_: u32,
        pixels: usize,
    ) {
        let version = self.version.borrow();
        let gl_format = get_tex_format(&version, format);
        let gl_type = get_pixel_type(&version, type_, format);
        self.base.with_driver(|driver| {
            driver.tex_sub_image_2d(
                target, level, xoffset, yoffset, width, height, gl_format, gl_type, pixels,
            )
        });
    }

    /// `RealGLApi::glTexStorage2DEXTFn`.
    pub fn tex_storage_2d_ext_fn(
        &self,
        target: u32,
        levels: i32,
        internalformat: u32,
        width: i32,
        height: i32,
    ) {
        let gl_internal_format = get_internal_format(&self.version.borrow(), internalformat);
        self.base.with_driver(|driver| {
            driver.tex_storage_2d_ext(target, levels, gl_internal_format, width, height)
        });
    }

    /// `RealGLApi::glTexStorageMem2DEXTFn`.
    #[allow(clippy::too_many_arguments)]
    pub fn tex_storage_mem_2d_ext_fn(
        &self,
        target: u32,
        levels: i32,
        internalformat: u32,
        width: i32,
        height: i32,
        memory: u32,
        offset: u64,
    ) {
        let internalformat = get_internal_format(&self.version.borrow(), internalformat);
        self.base.with_driver(|driver| {
            driver.tex_storage_mem_2d_ext(
                target,
                levels,
                internalformat,
                width,
                height,
                memory,
                offset,
            )
        });
    }

    /// `RealGLApi::glTexStorageMemFlags2DANGLEFn`.
    #[allow(clippy::too_many_arguments)]
    pub fn tex_storage_mem_flags_2d_angle_fn(
        &self,
        target: u32,
        levels: i32,
        internalformat: u32,
        width: i32,
        height: i32,
        memory: u32,
        offset: u64,
        create_flags: u32,
        usage_flags: u32,
        image_create_info_next: usize,
    ) {
        let internalformat = get_internal_format(&self.version.borrow(), internalformat);
        self.base.with_driver(|driver| {
            driver.tex_storage_mem_flags_2d_angle(
                target,
                levels,
                internalformat,
                width,
                height,
                memory,
                offset,
                create_flags,
                usage_flags,
                image_create_info_next,
            )
        });
    }

    /// `RealGLApi::glRenderbufferStorageEXTFn`.
    pub fn renderbuffer_storage_ext_fn(
        &self,
        target: u32,
        internalformat: u32,
        width: i32,
        height: i32,
    ) {
        let gl_internal_format = get_internal_format(&self.version.borrow(), internalformat);
        self.base.with_driver(|driver| {
            driver.renderbuffer_storage_ext(target, gl_internal_format, width, height)
        });
    }

    /// `RealGLApi::glRenderbufferStorageMultisampleEXTFn`. The ANGLE and IMG
    /// variants do not convert, since they do not support BGRA render buffers.
    pub fn renderbuffer_storage_multisample_ext_fn(
        &self,
        target: u32,
        samples: i32,
        internalformat: u32,
        width: i32,
        height: i32,
    ) {
        let gl_internal_format = get_internal_format(&self.version.borrow(), internalformat);
        self.base.with_driver(|driver| {
            driver.renderbuffer_storage_multisample_ext(
                target,
                samples,
                gl_internal_format,
                width,
                height,
            )
        });
    }

    /// `RealGLApi::glRenderbufferStorageMultisampleFn`.
    pub fn renderbuffer_storage_multisample_fn(
        &self,
        target: u32,
        samples: i32,
        internalformat: u32,
        width: i32,
        height: i32,
    ) {
        let gl_internal_format = get_internal_format(&self.version.borrow(), internalformat);
        self.base.with_driver(|driver| {
            driver.renderbuffer_storage_multisample(
                target,
                samples,
                gl_internal_format,
                width,
                height,
            )
        });
    }

    /// `RealGLApi::glReadPixelsFn`.
    #[allow(clippy::too_many_arguments)]
    pub fn read_pixels_fn(
        &self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        format: u32,
        type_: u32,
        pixels: usize,
    ) {
        let gl_type = get_pixel_type(&self.version.borrow(), type_, format);
        self.base
            .with_driver(|driver| driver.read_pixels(x, y, width, height, format, gl_type, pixels));
    }

    /// `RealGLApi::glClearFn`. With null draw bindings the clear is skipped.
    /// The C++ log line of a skipped call is not written here.
    pub fn clear_fn(&self, mask: u32) {
        if !get_null_draw_bindings_enabled() {
            self.base.with_driver(|driver| driver.clear(mask));
        }
    }

    /// `RealGLApi::glDrawArraysFn`. With null draw bindings the draw is skipped.
    pub fn draw_arrays_fn(&self, mode: u32, first: i32, count: i32) {
        if !get_null_draw_bindings_enabled() {
            self.base
                .with_driver(|driver| driver.draw_arrays(mode, first, count));
        }
    }

    /// `RealGLApi::glDrawElementsFn`. With null draw bindings the draw is skipped.
    pub fn draw_elements_fn(&self, mode: u32, count: i32, type_: u32, indices: usize) {
        if !get_null_draw_bindings_enabled() {
            self.base
                .with_driver(|driver| driver.draw_elements(mode, count, type_, indices));
        }
    }

    /// `RealGLApi::glClearDepthFn`. OpenGL ES only has `glClearDepthf`, so the
    /// value is passed on as a float, except for the mock API.
    pub fn clear_depth_fn(&self, depth: GlClampd) {
        if get_gl_implementation() != GlImplementation::MockGl {
            self.base
                .with_driver(|driver| driver.clear_depthf(depth as f32));
        } else {
            self.base.with_driver(|driver| driver.clear_depth(depth));
        }
    }

    /// `RealGLApi::glDepthRangeFn`. OpenGL ES only has `glDepthRangef`, so the
    /// values are passed on as floats, except for the mock API.
    pub fn depth_range_fn(&self, z_near: GlClampd, z_far: GlClampd) {
        if get_gl_implementation() != GlImplementation::MockGl {
            self.base
                .with_driver(|driver| driver.depth_rangef(z_near as f32, z_far as f32));
        } else {
            self.base
                .with_driver(|driver| driver.depth_range(z_near, z_far));
        }
    }

    /// `RealGLApi::InitializeFilteredExtensionsIfNeeded`.
    fn initialize_filtered_extensions_if_needed(&self) {
        if !self.filtered_exts.borrow().is_empty() {
            return;
        }
        let extensions = self
            .base
            .driver()
            .and_then(|driver| driver.get_string(GL_EXTENSIONS));
        let disabled = self.disabled_exts.borrow();
        let filtered = filter_gl_extension_list(extensions.as_deref(), &disabled);
        let parts: Vec<String> = split_extension_list(&filtered)
            .into_iter()
            .map(str::to_owned)
            .collect();
        *self.filtered_exts_str.borrow_mut() = filtered;
        *self.filtered_exts.borrow_mut() = parts;
    }

    /// `RealGLApi::InitializeFilteredRequestableExtensionsIfNeeded`.
    fn initialize_filtered_requestable_extensions_if_needed(&self) {
        if !self.filtered_requestable_exts.borrow().is_empty() {
            return;
        }
        let extensions = self
            .base
            .driver()
            .and_then(|driver| driver.get_string(GL_REQUESTABLE_EXTENSIONS_ANGLE));
        let disabled = self.disabled_exts.borrow();
        let filtered = filter_gl_extension_list(extensions.as_deref(), &disabled);
        let parts: Vec<String> = split_extension_list(&filtered)
            .into_iter()
            .map(str::to_owned)
            .collect();
        *self.filtered_requestable_exts_str.borrow_mut() = filtered;
        *self.filtered_requestable_exts.borrow_mut() = parts;
    }
}

impl GlApi for RealGlApi {
    fn get_string(&self, name: u32) -> Option<String> {
        self.get_string_fn(name)
    }

    fn current_extensions_string(&self) -> String {
        self.get_string_fn(GL_EXTENSIONS).unwrap_or_default()
    }

    fn get_integerv(&self, name: u32) -> i32 {
        self.get_integerv_fn(name)
    }

    fn pixel_storei(&self, name: u32, value: i32) {
        self.base
            .with_driver(|driver| driver.pixel_storei(name, value));
    }
}

/// `TraceGLApi`: the API that traces each call. The trace events are not
/// written here, so the calls go straight to the wrapped API.
pub struct TraceGlApi {
    gl_api: Box<dyn GlApi>,
}

impl TraceGlApi {
    /// `TraceGLApi::TraceGLApi`.
    pub fn new(gl_api: Box<dyn GlApi>) -> Self {
        Self { gl_api }
    }
}

impl GlApi for TraceGlApi {
    fn get_string(&self, name: u32) -> Option<String> {
        self.gl_api.get_string(name)
    }

    fn current_extensions_string(&self) -> String {
        self.gl_api.current_extensions_string()
    }

    fn get_integerv(&self, name: u32) -> i32 {
        self.gl_api.get_integerv(name)
    }

    fn pixel_storei(&self, name: u32, value: i32) {
        self.gl_api.pixel_storei(name, value);
    }
}

/// `LogGLApi`: the API that logs each call. The log lines are not written here,
/// so the calls go straight to the wrapped API.
pub struct LogGlApi {
    gl_api: Box<dyn GlApi>,
}

impl LogGlApi {
    /// `LogGLApi::LogGLApi`.
    pub fn new(gl_api: Box<dyn GlApi>) -> Self {
        Self { gl_api }
    }
}

impl GlApi for LogGlApi {
    fn get_string(&self, name: u32) -> Option<String> {
        self.gl_api.get_string(name)
    }

    fn current_extensions_string(&self) -> String {
        self.gl_api.current_extensions_string()
    }

    fn get_integerv(&self, name: u32) -> i32 {
        self.gl_api.get_integerv(name)
    }

    fn pixel_storei(&self, name: u32, value: i32) {
        self.gl_api.pixel_storei(name, value);
    }
}

/// `NoContextGLApi`: the API for when no context is bound. Its calls return
/// nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoContextGlApi;

impl GlApi for NoContextGlApi {
    fn get_string(&self, _name: u32) -> Option<String> {
        None
    }

    fn current_extensions_string(&self) -> String {
        String::new()
    }

    fn get_integerv(&self, _name: u32) -> i32 {
        0
    }

    fn pixel_storei(&self, _name: u32, _value: i32) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn version(es2: bool, es3: bool, mesa: bool) -> GlVersionInfo {
        GlVersionInfo {
            is_es2: es2,
            is_es3: es3,
            is_mesa: mesa,
            major_version: if es3 { 3 } else { 2 },
            minor_version: 0,
            ..GlVersionInfo::default()
        }
    }

    #[test]
    fn mesa_es3_maps_bgra_to_rgba() {
        assert_eq!(
            get_internal_format(&version(false, true, true), GL_BGRA_EXT),
            GL_RGBA
        );
        assert_eq!(
            get_internal_format(&version(false, true, false), GL_BGRA_EXT),
            GL_BGRA_EXT
        );
        assert_eq!(
            get_internal_format(&version(true, false, true), GL_BGRA_EXT),
            GL_BGRA_EXT
        );
    }

    #[test]
    fn es3_red_and_rg_use_sized_formats_by_type() {
        let v = version(false, true, false);
        assert_eq!(
            get_tex_internal_format(&v, GL_RED_EXT, GL_RED_EXT, GL_UNSIGNED_BYTE),
            GL_R8_EXT
        );
        assert_eq!(
            get_tex_internal_format(&v, GL_RED_EXT, GL_RED_EXT, GL_UNSIGNED_SHORT),
            GL_R16_EXT
        );
        assert_eq!(
            get_tex_internal_format(&v, GL_RED_EXT, GL_RED_EXT, GL_HALF_FLOAT_OES),
            GL_R16F_EXT
        );
        assert_eq!(
            get_tex_internal_format(&v, GL_RED_EXT, GL_RED_EXT, GL_FLOAT),
            GL_R32F_EXT
        );
        assert_eq!(
            get_tex_internal_format(&v, GL_RG_EXT, GL_RG_EXT, GL_UNSIGNED_BYTE),
            GL_RG8_EXT
        );
        assert_eq!(
            get_tex_internal_format(&v, GL_RG_EXT, GL_RG_EXT, GL_UNSIGNED_SHORT),
            GL_RG16_EXT
        );
        assert_eq!(
            get_tex_internal_format(&v, GL_RG_EXT, GL_RG_EXT, GL_HALF_FLOAT),
            GL_RG16F_EXT
        );
        assert_eq!(
            get_tex_internal_format(&v, GL_RG_EXT, GL_RG_EXT, GL_FLOAT),
            GL_RG32F_EXT
        );
    }

    #[test]
    fn unexpected_red_type_keeps_the_format() {
        let v = version(false, true, false);
        assert_eq!(
            get_tex_internal_format(&v, GL_RED_EXT, GL_RED_EXT, 0x1234),
            GL_RED_EXT
        );
    }

    #[test]
    fn srgb_and_float_internal_formats() {
        let v = version(false, true, false);
        assert_eq!(
            get_tex_internal_format(&v, GL_SRGB_EXT, GL_RGB, GL_UNSIGNED_BYTE),
            GL_SRGB8
        );
        assert_eq!(
            get_tex_internal_format(&v, GL_SRGB_ALPHA_EXT, GL_RGBA, GL_UNSIGNED_BYTE),
            GL_SRGB8_ALPHA8
        );
        assert_eq!(
            get_tex_internal_format(&v, GL_RGBA, GL_RGBA, GL_FLOAT),
            GL_RGBA32F
        );
        assert_eq!(
            get_tex_internal_format(&v, GL_RGB, GL_RGB, GL_FLOAT),
            GL_RGB32F
        );
        assert_eq!(
            get_tex_internal_format(&v, GL_RGBA, GL_RGBA, GL_HALF_FLOAT),
            GL_RGBA16F
        );
        assert_eq!(
            get_tex_internal_format(&v, GL_RGB, GL_RGB, GL_HALF_FLOAT_OES),
            GL_RGB16F
        );
        assert_eq!(
            get_tex_internal_format(&v, GL_RGB, GL_RGB, GL_UNSIGNED_BYTE),
            GL_RGB
        );
    }

    #[test]
    fn es2_keeps_the_unsized_formats() {
        let v = version(true, false, false);
        assert_eq!(
            get_tex_internal_format(&v, GL_RGBA, GL_RGBA, GL_FLOAT),
            GL_RGBA
        );
        assert_eq!(
            get_tex_internal_format(&v, GL_RED_EXT, GL_RED_EXT, GL_FLOAT),
            GL_RED_EXT
        );
    }

    #[test]
    fn tex_format_and_pixel_type() {
        let es3 = version(false, true, false);
        assert_eq!(get_tex_format(&es3, GL_SRGB_EXT), GL_RGB);
        assert_eq!(get_tex_format(&es3, GL_SRGB_ALPHA_EXT), GL_RGBA);
        assert_eq!(
            get_tex_format(&version(true, false, false), GL_SRGB_EXT),
            GL_SRGB_EXT
        );
        assert_eq!(
            get_pixel_type(&es3, GL_HALF_FLOAT_OES, GL_RGBA),
            GL_HALF_FLOAT
        );
        assert_eq!(
            get_pixel_type(&es3, GL_HALF_FLOAT_OES, GL_LUMINANCE),
            GL_HALF_FLOAT_OES
        );
        assert_eq!(
            get_pixel_type(&es3, GL_HALF_FLOAT_OES, GL_ALPHA),
            GL_HALF_FLOAT_OES
        );
        assert_eq!(
            get_pixel_type(&version(true, false, false), GL_HALF_FLOAT_OES, GL_RGBA),
            GL_HALF_FLOAT_OES
        );
        assert_eq!(
            get_pixel_type(&es3, GL_UNSIGNED_BYTE, GL_RGBA),
            GL_UNSIGNED_BYTE
        );
    }

    #[test]
    fn disabled_extensions_are_split_on_commas_spaces_and_semicolons() {
        let api = RealGlApi::new(&CommandLine::from_argv(["chrome"]));
        api.set_disabled_extensions("GL_A, GL_B;;GL_C");
        assert_eq!(
            *api.disabled_exts.borrow(),
            vec!["GL_A".to_owned(), "GL_B".to_owned(), "GL_C".to_owned()]
        );
        api.set_disabled_extensions("");
        assert!(api.disabled_exts.borrow().is_empty());
    }

    #[test]
    fn logging_switch_is_read_from_the_command_line() {
        let on = RealGlApi::new(&CommandLine::from_argv([
            "chrome",
            "--enable-gpu-service-logging",
        ]));
        assert!(on.logging_enabled);
        let off = RealGlApi::new(&CommandLine::from_argv(["chrome"]));
        assert!(!off.logging_enabled);
    }

    /// A driver that records the calls and returns fixed strings.
    #[derive(Default)]
    struct FakeDriver {
        calls: RefCell<Vec<String>>,
        extensions: Option<String>,
        reset_status: u32,
        reset_available: bool,
        texture_name: u32,
    }

    impl GlBaseFunctions for FakeDriver {
        fn get_integerv(&self, pname: u32) -> i32 {
            self.calls
                .borrow_mut()
                .push(format!("getintegerv {pname:#x}"));
            7
        }
        fn get_string(&self, name: u32) -> Option<String> {
            self.calls.borrow_mut().push(format!("getstring {name:#x}"));
            if name == GL_EXTENSIONS {
                self.extensions.clone()
            } else {
                Some("REQ_A REQ_B".to_owned())
            }
        }
        fn get_string_i(&self, name: u32, index: u32) -> Option<String> {
            self.calls
                .borrow_mut()
                .push(format!("getstringi {name:#x} {index}"));
            self.extensions
                .as_deref()
                .and_then(|s| s.split(' ').nth(index as usize))
                .map(str::to_owned)
        }
        fn gen_textures(&self, textures: &mut [u32]) {
            self.calls
                .borrow_mut()
                .push(format!("gentextures {}", textures.len()));
            for t in textures.iter_mut() {
                *t = self.texture_name;
            }
        }
        fn tex_image_2d(
            &self,
            target: u32,
            level: i32,
            internal_format: i32,
            width: i32,
            height: i32,
            border: i32,
            format: u32,
            type_: u32,
            pixels: usize,
        ) {
            self.calls.borrow_mut().push(format!(
                "teximage2d {target} {level} {internal_format} {width} {height} {border} {format:#x} {type_:#x} {pixels}"
            ));
        }
        fn tex_sub_image_2d(
            &self,
            target: u32,
            level: i32,
            xoffset: i32,
            yoffset: i32,
            width: i32,
            height: i32,
            format: u32,
            type_: u32,
            pixels: usize,
        ) {
            self.calls.borrow_mut().push(format!(
                "texsubimage2d {target} {level} {xoffset} {yoffset} {width} {height} {format:#x} {type_:#x} {pixels}"
            ));
        }
        fn tex_storage_2d_ext(
            &self,
            target: u32,
            levels: i32,
            internal_format: u32,
            width: i32,
            height: i32,
        ) {
            self.calls.borrow_mut().push(format!(
                "texstorage2d {target} {levels} {internal_format:#x} {width} {height}"
            ));
        }
        fn tex_storage_mem_2d_ext(
            &self,
            target: u32,
            levels: i32,
            internal_format: u32,
            width: i32,
            height: i32,
            memory: u32,
            offset: u64,
        ) {
            self.calls.borrow_mut().push(format!("texstoragemem2d {target} {levels} {internal_format:#x} {width} {height} {memory} {offset}"));
        }
        fn tex_storage_mem_flags_2d_angle(
            &self,
            target: u32,
            levels: i32,
            internal_format: u32,
            width: i32,
            height: i32,
            memory: u32,
            offset: u64,
            create_flags: u32,
            usage_flags: u32,
            image_create_info_next: usize,
        ) {
            self.calls.borrow_mut().push(format!("texstoragememflags {target} {levels} {internal_format:#x} {width} {height} {memory} {offset} {create_flags} {usage_flags} {image_create_info_next}"));
        }
        fn renderbuffer_storage_ext(
            &self,
            target: u32,
            internal_format: u32,
            width: i32,
            height: i32,
        ) {
            self.calls.borrow_mut().push(format!(
                "rbext {target} {internal_format:#x} {width} {height}"
            ));
        }
        fn renderbuffer_storage_multisample_ext(
            &self,
            target: u32,
            samples: i32,
            internal_format: u32,
            width: i32,
            height: i32,
        ) {
            self.calls.borrow_mut().push(format!(
                "rbmsext {target} {samples} {internal_format:#x} {width} {height}"
            ));
        }
        fn renderbuffer_storage_multisample(
            &self,
            target: u32,
            samples: i32,
            internal_format: u32,
            width: i32,
            height: i32,
        ) {
            self.calls.borrow_mut().push(format!(
                "rbms {target} {samples} {internal_format:#x} {width} {height}"
            ));
        }
        fn read_pixels(
            &self,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            format: u32,
            type_: u32,
            pixels: usize,
        ) {
            self.calls.borrow_mut().push(format!(
                "readpixels {x} {y} {width} {height} {format:#x} {type_:#x} {pixels}"
            ));
        }
        fn clear(&self, mask: u32) {
            self.calls.borrow_mut().push(format!("clear {mask:#x}"));
        }
        fn draw_arrays(&self, mode: u32, first: i32, count: i32) {
            self.calls
                .borrow_mut()
                .push(format!("drawarrays {mode:#x} {first} {count}"));
        }
        fn draw_elements(&self, mode: u32, count: i32, type_: u32, indices: usize) {
            self.calls.borrow_mut().push(format!(
                "drawelements {mode:#x} {count} {type_:#x} {indices}"
            ));
        }
        fn clear_depthf(&self, depth: f32) {
            self.calls.borrow_mut().push(format!("cleardepthf {depth}"));
        }
        fn clear_depth(&self, depth: f64) {
            self.calls.borrow_mut().push(format!("cleardepth {depth}"));
        }
        fn depth_rangef(&self, z_near: f32, z_far: f32) {
            self.calls
                .borrow_mut()
                .push(format!("depthrangef {z_near} {z_far}"));
        }
        fn depth_range(&self, z_near: f64, z_far: f64) {
            self.calls
                .borrow_mut()
                .push(format!("depthrange {z_near} {z_far}"));
        }
        fn pixel_storei(&self, name: u32, value: i32) {
            self.calls
                .borrow_mut()
                .push(format!("pixelstorei {name:#x} {value}"));
        }
        fn has_graphics_reset_status_arb(&self) -> bool {
            self.reset_available
        }
        fn graphics_reset_status_arb(&self) -> u32 {
            self.reset_status
        }
    }

    fn api_with(driver: Rc<FakeDriver>) -> RealGlApi {
        let api = RealGlApi::new(&CommandLine::from_argv(["chrome"]));
        api.initialize(driver);
        api
    }

    #[test]
    fn disabled_extensions_are_filtered_in_the_strings_and_counts() {
        let driver = Rc::new(FakeDriver {
            extensions: Some("GL_A GL_B GL_C".to_owned()),
            ..FakeDriver::default()
        });
        let api = api_with(driver.clone());
        api.set_disabled_extensions("GL_B");
        assert_eq!(api.get_integerv_fn(GL_NUM_EXTENSIONS), 2);
        assert_eq!(
            api.get_string_fn(GL_EXTENSIONS).as_deref(),
            Some("GL_A GL_C")
        );
        assert_eq!(
            api.get_stringi_fn(GL_EXTENSIONS, 1).as_deref(),
            Some("GL_C")
        );
        assert_eq!(api.get_stringi_fn(GL_EXTENSIONS, 2), None);
        // The filtered strings are kept, so GL is asked only once.
        let gets = driver
            .calls
            .borrow()
            .iter()
            .filter(|c| c.starts_with("getstring 0x1f03"))
            .count();
        assert_eq!(gets, 1);
    }

    #[test]
    fn requestable_extensions_are_filtered_separately() {
        let driver = Rc::new(FakeDriver::default());
        let api = api_with(driver);
        api.set_disabled_extensions("REQ_A");
        assert_eq!(api.get_integerv_fn(GL_NUM_REQUESTABLE_EXTENSIONS_ANGLE), 1);
        assert_eq!(
            api.get_string_fn(GL_REQUESTABLE_EXTENSIONS_ANGLE)
                .as_deref(),
            Some("REQ_B")
        );
        assert_eq!(
            api.get_stringi_fn(GL_REQUESTABLE_EXTENSIONS_ANGLE, 0)
                .as_deref(),
            Some("REQ_B")
        );
    }

    #[test]
    fn without_disabled_extensions_the_driver_answers() {
        let driver = Rc::new(FakeDriver::default());
        let api = api_with(driver.clone());
        assert_eq!(api.get_integerv_fn(GL_NUM_EXTENSIONS), 7);
        assert_eq!(api.get_string_fn(GL_EXTENSIONS), None);
        assert_eq!(driver.calls.borrow().len(), 2);
    }

    #[test]
    fn clear_and_draw_are_skipped_with_null_draw_bindings() {
        let driver = Rc::new(FakeDriver::default());
        let api = api_with(driver.clone());
        let previous = set_null_draw_bindings_enabled(true);
        api.clear_fn(0x4000);
        api.draw_arrays_fn(4, 0, 3);
        api.draw_elements_fn(4, 3, 0x1403, 0);
        set_null_draw_bindings_enabled(previous);
        assert!(driver.calls.borrow().is_empty());
        api.clear_fn(0x4000);
        assert_eq!(driver.calls.borrow().as_slice(), ["clear 0x4000"]);
    }

    #[test]
    fn tex_image_converts_the_formats_for_es3() {
        let driver = Rc::new(FakeDriver::default());
        let api = api_with(driver.clone());
        api.set_version(version(false, true, false));
        api.tex_image_2d_fn(0x0DE1, 0, GL_RGBA as i32, 2, 3, 0, GL_RGBA, GL_FLOAT, 0);
        assert_eq!(
            driver.calls.borrow()[0],
            format!(
                "teximage2d {} 0 {} 2 3 0 0x1908 0x1406 0",
                0x0DE1, GL_RGBA32F as i32
            )
        );
    }

    #[test]
    fn tex_sub_image_and_read_pixels_convert_the_pixel_type() {
        let driver = Rc::new(FakeDriver::default());
        let api = api_with(driver.clone());
        api.set_version(version(false, true, false));
        api.tex_sub_image_2d_fn(
            0x0DE1,
            0,
            1,
            2,
            3,
            4,
            GL_SRGB_ALPHA_EXT,
            GL_HALF_FLOAT_OES,
            9,
        );
        api.read_pixels_fn(0, 0, 1, 1, GL_RGBA, GL_HALF_FLOAT_OES, 5);
        let calls = driver.calls.borrow();
        assert_eq!(calls[0], "texsubimage2d 3553 0 1 2 3 4 0x1908 0x140b 9");
        assert_eq!(calls[1], "readpixels 0 0 1 1 0x1908 0x140b 5");
    }

    #[test]
    fn storage_and_renderbuffer_formats_are_converted() {
        let driver = Rc::new(FakeDriver::default());
        let api = api_with(driver.clone());
        api.set_version(version(false, true, true));
        api.tex_storage_2d_ext_fn(1, 1, GL_BGRA_EXT, 4, 4);
        api.tex_storage_mem_2d_ext_fn(1, 1, GL_BGRA_EXT, 4, 4, 2, 3);
        api.tex_storage_mem_flags_2d_angle_fn(1, 1, GL_BGRA_EXT, 4, 4, 2, 3, 5, 6, 7);
        api.renderbuffer_storage_ext_fn(1, GL_BGRA_EXT, 4, 4);
        api.renderbuffer_storage_multisample_ext_fn(1, 4, GL_BGRA_EXT, 4, 4);
        api.renderbuffer_storage_multisample_fn(1, 4, GL_BGRA_EXT, 4, 4);
        let calls = driver.calls.borrow();
        assert_eq!(calls[0], "texstorage2d 1 1 0x1908 4 4");
        assert_eq!(calls[1], "texstoragemem2d 1 1 0x1908 4 4 2 3");
        assert_eq!(calls[2], "texstoragememflags 1 1 0x1908 4 4 2 3 5 6 7");
        assert_eq!(calls[3], "rbext 1 0x1908 4 4");
        assert_eq!(calls[4], "rbmsext 1 4 0x1908 4 4");
        assert_eq!(calls[5], "rbms 1 4 0x1908 4 4");
    }

    #[test]
    fn depth_calls_use_floats_except_for_the_mock() {
        let driver = Rc::new(FakeDriver::default());
        let api = api_with(driver.clone());
        api.clear_depth_fn(0.5);
        api.depth_range_fn(0.25, 0.75);
        assert_eq!(driver.calls.borrow()[0], "cleardepthf 0.5");
        assert_eq!(driver.calls.borrow()[1], "depthrangef 0.25 0.75");
    }

    #[test]
    fn gen_textures_checks_the_reset_status_on_failure() {
        let ok = Rc::new(FakeDriver {
            texture_name: 3,
            ..FakeDriver::default()
        });
        let api = api_with(ok);
        let mut names = [0u32; 2];
        api.gen_textures_fn(&mut names);
        assert_eq!(names, [3, 3]);
    }

    #[test]
    #[should_panic(expected = "texture generation failed")]
    fn gen_textures_panics_when_reset_status_is_no_error() {
        let driver = Rc::new(FakeDriver {
            texture_name: 0,
            reset_available: true,
            reset_status: 0,
            ..FakeDriver::default()
        });
        let api = api_with(driver);
        let mut names = [0u32; 1];
        api.gen_textures_fn(&mut names);
    }

    #[test]
    fn no_context_state_and_clear_bindings() {
        initialize_static_gl_bindings_gl();
        set_thread_local_current_gl_state(None);
        let current = get_thread_local_current_gl_state();
        assert!(current.is_some());
        clear_bindings_gl();
        assert!(get_thread_local_current_gl_state().is_none());
    }

    #[test]
    fn trace_and_log_forward_to_the_wrapped_api() {
        let traced = TraceGlApi::new(Box::new(NoContextGlApi));
        assert_eq!(traced.get_integerv(1), 0);
        let logged = LogGlApi::new(Box::new(traced));
        assert_eq!(logged.get_string(GL_EXTENSIONS), None);
        assert_eq!(logged.current_extensions_string(), "");
    }
}
