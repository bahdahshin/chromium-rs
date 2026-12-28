// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_implementation.h` and `ui/gl/gl_implementation.cc`: which GL
//! implementation is in use, its names on the command line, the native
//! libraries that it loads, and the GL extension lists.
//!
//! The global state of C++ (the current implementation, the loaded libraries
//! and the function lookup) is per thread here, so that tests on several
//! threads do not share it.

use chromium_base::strings::trim_ascii_whitespace;
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use ui_gl_s1::angle_implementation::ANGLEImplementation;
use ui_gl_s1::gl_bindings::{GlFunctionPointerType, GlGetProcAddressProc};
use ui_gl_s1::gl_context::{get_thread_local_current_gl, OwnedExtensions};
use ui_gl_s1::gl_switches::{
    ANGLE_IMPLEMENTATION_D3D11ON12_NAME, ANGLE_IMPLEMENTATION_D3D11_NAME,
    ANGLE_IMPLEMENTATION_D3D11_NULL_NAME, ANGLE_IMPLEMENTATION_D3D11_WARP_FOR_WEBGL_NAME,
    ANGLE_IMPLEMENTATION_D3D11_WARP_NAME, ANGLE_IMPLEMENTATION_DEFAULT_NAME,
    ANGLE_IMPLEMENTATION_METAL_NAME, ANGLE_IMPLEMENTATION_METAL_NULL_NAME,
    ANGLE_IMPLEMENTATION_NONE_NAME, ANGLE_IMPLEMENTATION_NULL_NAME,
    ANGLE_IMPLEMENTATION_OPENGLES_EGL_NAME, ANGLE_IMPLEMENTATION_OPENGLES_NAME,
    ANGLE_IMPLEMENTATION_OPENGLES_NULL_NAME, ANGLE_IMPLEMENTATION_OPENGL_EGL_NAME,
    ANGLE_IMPLEMENTATION_OPENGL_NAME, ANGLE_IMPLEMENTATION_OPENGL_NULL_NAME,
    ANGLE_IMPLEMENTATION_SWIFT_SHADER_FOR_WEBGL_NAME, ANGLE_IMPLEMENTATION_SWIFT_SHADER_NAME,
    ANGLE_IMPLEMENTATION_VULKAN_NAME, ANGLE_IMPLEMENTATION_VULKAN_NULL_NAME,
    GL_IMPLEMENTATION_ANGLE_NAME, GL_IMPLEMENTATION_DISABLED_NAME, GL_IMPLEMENTATION_EGL_NAME,
    GL_IMPLEMENTATION_MOCK_NAME, GL_IMPLEMENTATION_STUB_NAME, OVERRIDE_USE_SOFTWARE_GL_FOR_TESTS,
    USE_ANGLE, USE_GL,
};
use ui_gl_s4::gl_features::{is_swiftshader_allowed, is_warp_allowed};

use crate::gl_gl_api_implementation::{
    get_null_draw_bindings_enabled, set_null_draw_bindings_enabled, GL_EXTENSIONS,
    GL_REQUESTABLE_EXTENSIONS_ANGLE,
};

/// `GLImplementation`. The values are used in histograms, so they are fixed.
/// Values 1 to 4 are not used any more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum GlImplementation {
    #[default]
    None = 0,
    /// Native EGL and GLES 2.
    EglGles2 = 5,
    MockGl = 6,
    StubGl = 7,
    Disabled = 8,
    /// EGL and GL, implemented by ANGLE.
    EglAngle = 9,
}

impl GlImplementation {
    /// `kMaxValue`, the last value of the enum.
    pub const MAX_VALUE: GlImplementation = GlImplementation::EglAngle;
}

/// The GL implementation and the ANGLE back end, as one value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlImplementationParts {
    pub gl: GlImplementation,
    pub angle: ANGLEImplementation,
}

/// `MakeANGLEImplementation`: the ANGLE back end that goes with `gl_impl`.
const fn make_angle_implementation(
    gl_impl: GlImplementation,
    angle_impl: ANGLEImplementation,
) -> ANGLEImplementation {
    if matches!(gl_impl, GlImplementation::EglAngle) {
        if matches!(angle_impl, ANGLEImplementation::None) {
            ANGLEImplementation::Default
        } else {
            angle_impl
        }
    } else {
        ANGLEImplementation::None
    }
}

impl GlImplementationParts {
    /// `GLImplementationParts(ANGLEImplementation)`: the ANGLE implementation,
    /// with `GlImplementation::EglAngle`.
    pub const fn from_angle(angle_impl: ANGLEImplementation) -> Self {
        Self {
            gl: GlImplementation::EglAngle,
            angle: make_angle_implementation(GlImplementation::EglAngle, angle_impl),
        }
    }

    /// `GLImplementationParts(GLImplementation)`.
    pub const fn from_gl(gl_impl: GlImplementation) -> Self {
        Self {
            gl: gl_impl,
            angle: make_angle_implementation(gl_impl, ANGLEImplementation::Default),
        }
    }

    /// `operator==(ANGLEImplementation)`.
    pub fn equals_angle(&self, angle_impl: ANGLEImplementation) -> bool {
        *self == Self::from_angle(angle_impl)
    }

    /// `operator==(GLImplementation)`.
    pub fn equals_gl(&self, gl_impl: GlImplementation) -> bool {
        *self == Self::from_gl(gl_impl)
    }

    /// `IsValid`: an ANGLE back end goes with `EglAngle`, and only with it.
    pub fn is_valid(&self) -> bool {
        if matches!(self.angle, ANGLEImplementation::None) {
            self.gl != GlImplementation::EglAngle
        } else {
            self.gl == GlImplementation::EglAngle
        }
    }

    /// `IsAllowed`: whether this implementation is in `allowed_impls`. Any
    /// ANGLE `Default` in the list allows any ANGLE back end, and a `Default`
    /// of this implementation allows any ANGLE back end in the list.
    pub fn is_allowed(&self, allowed_impls: &[GlImplementationParts]) -> bool {
        for impl_iter in allowed_impls {
            if self.gl == GlImplementation::EglAngle && impl_iter.gl == GlImplementation::EglAngle {
                if impl_iter.angle == ANGLEImplementation::Default
                    || self.angle == ANGLEImplementation::Default
                    || self.angle == impl_iter.angle
                {
                    return true;
                }
            } else if self.gl == impl_iter.gl {
                return true;
            }
        }
        false
    }

    /// `ToString`: `(gl=...,angle=...)`.
    pub fn to_debug_string(&self) -> String {
        format!("(gl={},angle={})", self.gl_string(), self.angle_string())
    }

    /// `GLString`.
    pub fn gl_string(&self) -> &'static str {
        match self.gl {
            GlImplementation::None => "none",
            GlImplementation::EglGles2 => "egl-gles2",
            GlImplementation::MockGl => "mock-gl",
            GlImplementation::StubGl => "stub-gl",
            GlImplementation::Disabled => "disabled",
            GlImplementation::EglAngle => "egl-angle",
        }
    }

    /// `ANGLEString`.
    pub fn angle_string(&self) -> &'static str {
        match self.angle {
            ANGLEImplementation::None => "none",
            ANGLEImplementation::D3D11 => "d3d11",
            ANGLEImplementation::OpenGL => "opengl",
            ANGLEImplementation::OpenGLES => "opengles",
            ANGLEImplementation::Null => "null",
            ANGLEImplementation::Vulkan => "vulkan",
            ANGLEImplementation::SwiftShader => "swiftshader",
            ANGLEImplementation::Metal => "metal",
            ANGLEImplementation::D3D11Warp => "d3d11-warp",
            ANGLEImplementation::Default => "default",
        }
    }
}

/// `GLWindowSystemBindingInfo`: the vendor, version and extensions of the
/// window system's GL binding. All strings are empty by default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GlWindowSystemBindingInfo {
    pub vendor: String,
    pub version: String,
    pub extensions: String,
    pub direct_rendering_version: String,
}

/// `GLFunctionPointerType` of the function lookup. Here it is a plain function
/// pointer, which is `GlFunctionPointerType` of `ui-gl-s1`.
pub type GlFunctionPointer = GlFunctionPointerType;

/// A dynamic library that holds GL functions. `base::NativeLibrary` is an
/// operating system handle, which the caller supplies through this trait.
pub trait GlNativeLibrary {
    /// `base::GetFunctionPointerFromNativeLibrary`: the function named `name`,
    /// if the library has it.
    fn get_function_pointer(&self, name: &str) -> Option<GlFunctionPointer>;

    /// `base::UnloadNativeLibrary`.
    fn unload(&self);
}

/// `base::LoadNativeLibrary`: loads the library at `filename`. The error text
/// is returned, where C++ gives it to `base::NativeLibraryLoadError::ToString`.
pub trait NativeLibraryLoader {
    fn load(&self, filename: &str) -> Result<Rc<dyn GlNativeLibrary>, String>;
}

/// The name table of `kGLImplementationNamePairs`, in the same order. Where
/// several entries match an implementation, the first one gives its names.
const GL_IMPLEMENTATION_NAME_PAIRS: &[(&str, &str, GlImplementationParts)] = &[
    (
        GL_IMPLEMENTATION_EGL_NAME,
        ANGLE_IMPLEMENTATION_NONE_NAME,
        GlImplementationParts::from_gl(GlImplementation::EglGles2),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_NONE_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::Default),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_DEFAULT_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::Default),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_D3D11_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::D3D11),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_D3D11ON12_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::D3D11),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_D3D11_WARP_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::D3D11Warp),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_D3D11_WARP_FOR_WEBGL_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::D3D11Warp),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_D3D11_NULL_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::D3D11),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_OPENGL_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::OpenGL),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_OPENGL_EGL_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::OpenGL),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_OPENGL_NULL_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::OpenGL),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_OPENGLES_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::OpenGLES),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_OPENGLES_EGL_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::OpenGLES),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_OPENGLES_NULL_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::OpenGLES),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_VULKAN_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::Vulkan),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_VULKAN_NULL_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::Vulkan),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_METAL_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::Metal),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_METAL_NULL_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::Metal),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_SWIFT_SHADER_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::SwiftShader),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_SWIFT_SHADER_FOR_WEBGL_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::SwiftShader),
    ),
    (
        GL_IMPLEMENTATION_ANGLE_NAME,
        ANGLE_IMPLEMENTATION_NULL_NAME,
        GlImplementationParts::from_angle(ANGLEImplementation::Null),
    ),
    (
        GL_IMPLEMENTATION_MOCK_NAME,
        ANGLE_IMPLEMENTATION_NONE_NAME,
        GlImplementationParts::from_gl(GlImplementation::MockGl),
    ),
    (
        GL_IMPLEMENTATION_STUB_NAME,
        ANGLE_IMPLEMENTATION_NONE_NAME,
        GlImplementationParts::from_gl(GlImplementation::StubGl),
    ),
    (
        GL_IMPLEMENTATION_DISABLED_NAME,
        ANGLE_IMPLEMENTATION_NONE_NAME,
        GlImplementationParts::from_gl(GlImplementation::Disabled),
    ),
];

thread_local! {
    /// `g_gl_implementation`: the implementation in use.
    static GL_IMPLEMENTATION: Cell<GlImplementationParts> = const {
        Cell::new(GlImplementationParts::from_gl(GlImplementation::None))
    };
    /// `g_libraries`. `None` is the C++ null pointer: no library was added.
    static NATIVE_LIBRARIES: RefCell<Option<Vec<Rc<dyn GlNativeLibrary>>>> =
        const { RefCell::new(None) };
    /// `g_get_proc_address`.
    static GET_PROC_ADDRESS: Cell<Option<GlGetProcAddressProc>> = const { Cell::new(None) };
}

/// `GetNamedGLImplementation`: the implementation with these names, or
/// `GLImplementation::None` when no pair matches.
pub fn get_named_gl_implementation(gl_name: &str, angle_name: &str) -> GlImplementationParts {
    for (pair_gl, pair_angle, implementation) in GL_IMPLEMENTATION_NAME_PAIRS {
        if gl_name == *pair_gl && angle_name == *pair_angle {
            return *implementation;
        }
    }
    GlImplementationParts::from_gl(GlImplementation::None)
}

/// `GetSoftwareGLImplementation`: SwiftShader when it is allowed, then WARP
/// when it is allowed, and SwiftShader otherwise.
pub fn get_software_gl_implementation(command_line: &CommandLine) -> GlImplementationParts {
    if is_swiftshader_allowed(command_line) {
        return GlImplementationParts::from_angle(ANGLEImplementation::SwiftShader);
    }
    if is_warp_allowed(command_line) {
        return GlImplementationParts::from_angle(ANGLEImplementation::D3D11Warp);
    }
    // Note (crbug.com/40277080): Return ANGLEImplementation::kNone in the fallback
    // case and handle all tests relies on fallback to SwiftShader behaviour.
    GlImplementationParts::from_angle(ANGLEImplementation::SwiftShader)
}

/// `IsSoftwareGLImplementation`: SwiftShader or WARP.
pub fn is_software_gl_implementation(implementation: GlImplementationParts) -> bool {
    implementation.angle == ANGLEImplementation::SwiftShader
        || implementation.angle == ANGLEImplementation::D3D11Warp
}

/// `IsSwiftShaderGLImplementation`.
pub fn is_swiftshader_gl_implementation(implementation: GlImplementationParts) -> bool {
    implementation.angle == ANGLEImplementation::SwiftShader
}

/// `IsWARPGLImplementation`.
pub fn is_warp_gl_implementation(implementation: GlImplementationParts) -> bool {
    implementation.angle == ANGLEImplementation::D3D11Warp
}

/// `SetGLImplementationCommandLineSwitches`: replaces the `--use-gl` and
/// `--use-angle` switches with the names of `implementation`.
pub fn set_gl_implementation_command_line_switches(
    implementation: &GlImplementationParts,
    command_line: &mut CommandLine,
) {
    // Avoid duplicating the GL implementation switches. Multiples are not
    // handled.
    command_line.remove_switch(USE_GL);
    command_line.remove_switch(USE_ANGLE);
    command_line.append_switch(USE_GL, get_gl_implementation_gl_name(*implementation));
    command_line.append_switch(USE_ANGLE, get_gl_implementation_angle_name(*implementation));
}

/// `SetSoftwareGLCommandLineSwitches`.
pub fn set_software_gl_command_line_switches(command_line: &mut CommandLine) {
    let implementation = get_software_gl_implementation(command_line);
    set_gl_implementation_command_line_switches(&implementation, command_line);
}

/// `SetSoftwareWebGLCommandLineSwitches`: the switches for WebGL, which use
/// the `-webgl` names of the ANGLE back ends.
pub fn set_software_webgl_command_line_switches(command_line: &mut CommandLine) {
    // Avoid duplicating the GL implementation switches. Multiples are not
    // handled.
    command_line.remove_switch(USE_GL);
    command_line.remove_switch(USE_ANGLE);

    // Software WebGL switch appending logic:
    // 1. If SwiftShader is allowed (via policy or command line), use SwiftShader.
    // 2. If WARP is allowed (via policy), use D3D11 WARP for better compatibility
    //    on Windows.
    // 3. Otherwise, use SwiftShader implementation.
    if is_swiftshader_allowed(command_line) {
        command_line.append_switch(USE_GL, GL_IMPLEMENTATION_ANGLE_NAME);
        command_line.append_switch(USE_ANGLE, ANGLE_IMPLEMENTATION_SWIFT_SHADER_FOR_WEBGL_NAME);
        return;
    }
    if is_warp_allowed(command_line) {
        command_line.append_switch(USE_GL, GL_IMPLEMENTATION_ANGLE_NAME);
        command_line.append_switch(USE_ANGLE, ANGLE_IMPLEMENTATION_D3D11_WARP_FOR_WEBGL_NAME);
        return;
    }

    // Note (crbug.com/40277080): Return kANGLEImplementationNoneName in the
    // fallback case and handle all tests relies on fallback to SwiftShader
    // behaviour.
    command_line.append_switch(USE_GL, GL_IMPLEMENTATION_ANGLE_NAME);
    command_line.append_switch(USE_ANGLE, ANGLE_IMPLEMENTATION_SWIFT_SHADER_FOR_WEBGL_NAME);
}

/// `HasRequestedSoftwareGLImplementationFromCommandLine`.
pub fn has_requested_software_gl_implementation_from_command_line(
    command_line: &CommandLine,
) -> bool {
    match get_requested_gl_implementation_from_command_line(command_line) {
        Some(requested_impl) => is_software_gl_implementation(requested_impl),
        None => false,
    }
}

/// `GetRequestedGLImplementationFromCommandLine`: the implementation that the
/// switches ask for, or `None` when they ask for none.
pub fn get_requested_gl_implementation_from_command_line(
    command_line: &CommandLine,
) -> Option<GlImplementationParts> {
    let mut override_use_software_gl = command_line.has_switch(OVERRIDE_USE_SOFTWARE_GL_FOR_TESTS);
    if cfg!(target_os = "linux") && std::env::var_os("RUNNING_UNDER_RR").is_some() {
        // https://rr-project.org/ is a Linux-only record-and-replay debugger that
        // is unhappy when things like GPU drivers write directly into the
        // process's address space.  Using swiftshader helps ensure that doesn't
        // happen and keeps Chrome and linux-chromeos usable with rr.
        override_use_software_gl = true;
    }

    if override_use_software_gl {
        return Some(get_software_gl_implementation(command_line));
    }

    if !command_line.has_switch(USE_GL) && !command_line.has_switch(USE_ANGLE) {
        return None;
    }

    let mut gl_name = command_line.switch_value(USE_GL);
    let angle_name = command_line.switch_value(USE_ANGLE);

    // If --use-angle was specified but --use-gl was not, assume --use-gl=angle
    if command_line.has_switch(USE_ANGLE) && !command_line.has_switch(USE_GL) {
        gl_name = GL_IMPLEMENTATION_ANGLE_NAME;
    }

    Some(get_named_gl_implementation(gl_name, angle_name))
}

/// `GetGLImplementationGLName`: the `--use-gl` name, or `"unknown"`.
pub fn get_gl_implementation_gl_name(implementation: GlImplementationParts) -> &'static str {
    for (gl_name, _, pair) in GL_IMPLEMENTATION_NAME_PAIRS {
        if implementation.gl == pair.gl && implementation.angle == pair.angle {
            return gl_name;
        }
    }
    "unknown"
}

/// `GetGLImplementationANGLEName`: the `--use-angle` name, or `"not defined"`.
pub fn get_gl_implementation_angle_name(implementation: GlImplementationParts) -> &'static str {
    for (_, angle_name, pair) in GL_IMPLEMENTATION_NAME_PAIRS {
        if implementation.gl == pair.gl && implementation.angle == pair.angle {
            return angle_name;
        }
    }
    "not defined"
}

/// `SetGLImplementationParts`.
pub fn set_gl_implementation_parts(implementation: GlImplementationParts) {
    GL_IMPLEMENTATION.with(|c| c.set(implementation));
}

/// `GetGLImplementationParts`.
pub fn get_gl_implementation_parts() -> GlImplementationParts {
    GL_IMPLEMENTATION.with(Cell::get)
}

/// `SetGLImplementation`: sets the implementation, with the ANGLE back end
/// that goes with it.
pub fn set_gl_implementation(implementation: GlImplementation) {
    set_gl_implementation_parts(GlImplementationParts::from_gl(implementation));
}

/// `GetGLImplementation`: the `gl` part of the implementation in use.
pub fn get_gl_implementation() -> GlImplementation {
    get_gl_implementation_parts().gl
}

/// `SetANGLEImplementation`.
pub fn set_angle_implementation(implementation: ANGLEImplementation) {
    set_gl_implementation_parts(GlImplementationParts::from_angle(implementation));
}

/// `GetANGLEImplementation`: the `angle` part of the implementation in use.
pub fn get_angle_implementation() -> ANGLEImplementation {
    get_gl_implementation_parts().angle
}

/// `AddGLNativeLibrary`: keeps `library` loaded until the libraries are
/// unloaded.
pub fn add_gl_native_library(library: Rc<dyn GlNativeLibrary>) {
    NATIVE_LIBRARIES.with(|libraries| {
        libraries
            .borrow_mut()
            .get_or_insert_with(Vec::new)
            .push(library);
    });
}

/// `CleanupNativeLibraries`. The libraries are unloaded only when they were
/// used for a fallback, since unloading libGL without closing the X display is
/// not allowed (https://crbug.com/250813). The list is cleared either way.
fn cleanup_native_libraries(due_to_fallback: bool) {
    let libraries = NATIVE_LIBRARIES.with(|libraries| libraries.borrow_mut().take());
    if let Some(libraries) = libraries {
        if due_to_fallback {
            for library in &libraries {
                library.unload();
            }
        }
    }
}

/// `UnloadGLNativeLibraries`.
pub fn unload_gl_native_libraries(due_to_fallback: bool) {
    cleanup_native_libraries(due_to_fallback);
}

/// `SetGLGetProcAddressProc`.
pub fn set_gl_get_proc_address_proc(proc_: GlGetProcAddressProc) {
    GET_PROC_ADDRESS.with(|c| c.set(Some(proc_)));
}

/// `GetGLProcAddress`: the function `name` from the loaded libraries, and
/// otherwise from the function lookup. `None` is the C++ null pointer.
pub fn get_gl_proc_address(name: &str) -> Option<GlFunctionPointer> {
    // The libraries are copied out first, so that no borrow is held while a
    // library runs its lookup.
    let libraries: Vec<Rc<dyn GlNativeLibrary>> =
        NATIVE_LIBRARIES.with(|libraries| libraries.borrow().as_ref().cloned().unwrap_or_default());
    let found = libraries
        .iter()
        .find_map(|library| library.get_function_pointer(name));
    if found.is_some() {
        return found;
    }
    match GET_PROC_ADDRESS.with(Cell::get) {
        Some(get_proc_address) => get_proc_address(name),
        None => None,
    }
}

/// `SetNullDrawGLBindings`.
pub fn set_null_draw_gl_bindings(enabled: bool) {
    set_null_draw_bindings_enabled(enabled);
}

/// `HasInitializedNullDrawGLBindings`.
pub fn has_initialized_null_draw_gl_bindings() -> bool {
    get_null_draw_bindings_enabled()
}

/// Splits `s` at each space, trims each part, and keeps the empty parts. The
/// empty string gives no parts. This is `base::SplitStringPiece` with
/// `" "`, `TRIM_WHITESPACE` and `SPLIT_WANT_ALL`.
pub(crate) fn split_extension_list(s: &str) -> Vec<&str> {
    if s.is_empty() {
        return Vec::new();
    }
    s.split(' ').map(trim_ascii_whitespace).collect()
}

/// `FilterGLExtensionList`: the extensions of `extensions` (a space separated
/// list) that are not in `disabled_extensions`, joined with spaces.
pub fn filter_gl_extension_list(
    extensions: Option<&str>,
    disabled_extensions: &[String],
) -> String {
    let Some(extensions) = extensions else {
        return String::new();
    };
    let kept: Vec<&str> = split_extension_list(extensions)
        .into_iter()
        .filter(|ext| !disabled_extensions.iter().any(|disabled| disabled == ext))
        .collect();
    kept.join(" ")
}

/// `DisableNullDrawGLBindings`: turns the null draw bindings off while it
/// lives, and restores the earlier setting when it is dropped.
pub struct DisableNullDrawGlBindings {
    initial_enabled: bool,
}

impl DisableNullDrawGlBindings {
    pub fn new() -> Self {
        Self {
            initial_enabled: set_null_draw_bindings_enabled(false),
        }
    }
}

impl Default for DisableNullDrawGlBindings {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for DisableNullDrawGlBindings {
    fn drop(&mut self) {
        set_null_draw_bindings_enabled(self.initial_enabled);
    }
}

/// `GetGLExtensionsFromCurrentContext(GLApi*, GLenum)`: the extensions that
/// `extensions_enum` names, as a set. The set is empty when GL returns none.
fn get_gl_extensions_from_api(
    api: &dyn ui_gl_s1::gl_bindings::GlApi,
    extensions_enum: u32,
) -> OwnedExtensions {
    match api.get_string(extensions_enum) {
        Some(extensions) => extensions
            .split(' ')
            .filter(|ext| !ext.is_empty())
            .map(str::to_owned)
            .collect::<BTreeSet<String>>(),
        None => BTreeSet::new(),
    }
}

/// The API that is current on this thread, if there is one.
fn current_gl_api() -> Option<Rc<dyn ui_gl_s1::gl_bindings::GlApi>> {
    get_thread_local_current_gl().and_then(|current| current.borrow().api.clone())
}

/// `GetGLExtensionsFromCurrentContext()`: the `GL_EXTENSIONS` string of the
/// current API. It is empty when there is no current API.
pub fn get_gl_extensions_from_current_context() -> String {
    match current_gl_api() {
        Some(api) => get_gl_extensions_string(api.as_ref()),
        None => String::new(),
    }
}

/// `GetGLExtensionsFromCurrentContext(GLApi*)`: the `GL_EXTENSIONS` string.
pub fn get_gl_extensions_string(api: &dyn ui_gl_s1::gl_bindings::GlApi) -> String {
    api.get_string(GL_EXTENSIONS).unwrap_or_default()
}

/// `GetRequestableGLExtensionsFromCurrentContext()`: the requestable
/// extensions of the current API. The set is empty when there is no current API.
pub fn get_requestable_gl_extensions_from_current_context() -> OwnedExtensions {
    match current_gl_api() {
        Some(api) => get_requestable_gl_extensions(api.as_ref()),
        None => BTreeSet::new(),
    }
}

/// `GetRequestableGLExtensionsFromCurrentContext(GLApi*)`.
pub fn get_requestable_gl_extensions(api: &dyn ui_gl_s1::gl_bindings::GlApi) -> OwnedExtensions {
    get_gl_extensions_from_api(api, GL_REQUESTABLE_EXTENSIONS_ANGLE)
}

/// `LoadLibraryAndPrintError`: loads the library at `filename`. On failure the
/// message that C++ logs is returned, as `Failed to load <filename>: <error>`.
pub fn load_library_and_print_error(
    loader: &dyn NativeLibraryLoader,
    filename: &str,
) -> Result<Rc<dyn GlNativeLibrary>, String> {
    loader
        .load(filename)
        .map_err(|error| format!("Failed to load {filename}: {error}"))
}

/// `TerminateFrame`, for the API trace build. It calls the function
/// `glFrameTerminatorGREMEDY`. When the function is not found, nothing is
/// called, where C++ calls a null pointer.
pub fn terminate_frame() {
    if let Some(frame_terminator) = get_gl_proc_address("glFrameTerminatorGREMEDY") {
        frame_terminator();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(gl: GlImplementation, angle: ANGLEImplementation) -> GlImplementationParts {
        GlImplementationParts { gl, angle }
    }

    #[test]
    fn angle_constructor_sets_the_gl_and_default_back_end() {
        let p = GlImplementationParts::from_angle(ANGLEImplementation::None);
        assert_eq!(p.gl, GlImplementation::EglAngle);
        assert_eq!(p.angle, ANGLEImplementation::Default);
        let q = GlImplementationParts::from_angle(ANGLEImplementation::Vulkan);
        assert_eq!(q.angle, ANGLEImplementation::Vulkan);
    }

    #[test]
    fn gl_constructor_has_no_back_end_unless_angle() {
        assert_eq!(
            GlImplementationParts::from_gl(GlImplementation::MockGl).angle,
            ANGLEImplementation::None
        );
        assert_eq!(
            GlImplementationParts::from_gl(GlImplementation::EglAngle).angle,
            ANGLEImplementation::Default
        );
    }

    #[test]
    fn validity_matches_the_back_end() {
        assert!(GlImplementationParts::from_gl(GlImplementation::EglGles2).is_valid());
        assert!(GlImplementationParts::from_angle(ANGLEImplementation::D3D11).is_valid());
        assert!(!parts(GlImplementation::EglGles2, ANGLEImplementation::D3D11).is_valid());
        assert!(!parts(GlImplementation::EglAngle, ANGLEImplementation::None).is_valid());
    }

    #[test]
    fn allowed_list_matches_default_back_ends() {
        let allowed = [GlImplementationParts::from_angle(
            ANGLEImplementation::Default,
        )];
        assert!(
            GlImplementationParts::from_angle(ANGLEImplementation::Vulkan).is_allowed(&allowed)
        );
        let vulkan = [GlImplementationParts::from_angle(
            ANGLEImplementation::Vulkan,
        )];
        assert!(
            GlImplementationParts::from_angle(ANGLEImplementation::Default).is_allowed(&vulkan)
        );
        assert!(!GlImplementationParts::from_angle(ANGLEImplementation::D3D11).is_allowed(&vulkan));
        let mock = [GlImplementationParts::from_gl(GlImplementation::MockGl)];
        assert!(GlImplementationParts::from_gl(GlImplementation::MockGl).is_allowed(&mock));
        assert!(!GlImplementationParts::from_gl(GlImplementation::StubGl).is_allowed(&mock));
    }

    #[test]
    fn strings_of_parts() {
        let p = GlImplementationParts::from_angle(ANGLEImplementation::D3D11Warp);
        assert_eq!(p.to_debug_string(), "(gl=egl-angle,angle=d3d11-warp)");
        assert_eq!(
            GlImplementationParts::from_gl(GlImplementation::Disabled).gl_string(),
            "disabled"
        );
        assert_eq!(p.angle_string(), "d3d11-warp");
    }

    #[test]
    fn names_are_found_in_table_order() {
        assert_eq!(
            get_named_gl_implementation("angle", "default"),
            GlImplementationParts::from_angle(ANGLEImplementation::Default)
        );
        assert_eq!(
            get_named_gl_implementation("angle", ""),
            GlImplementationParts::from_angle(ANGLEImplementation::Default)
        );
        assert_eq!(
            get_named_gl_implementation("egl", ""),
            GlImplementationParts::from_gl(GlImplementation::EglGles2)
        );
        assert_eq!(
            get_named_gl_implementation("nope", ""),
            GlImplementationParts::from_gl(GlImplementation::None)
        );
    }

    #[test]
    fn gl_and_angle_names_of_implementations() {
        let angle = GlImplementationParts::from_angle(ANGLEImplementation::Default);
        assert_eq!(get_gl_implementation_gl_name(angle), "angle");
        assert_eq!(get_gl_implementation_angle_name(angle), "");
        let swift = GlImplementationParts::from_angle(ANGLEImplementation::SwiftShader);
        assert_eq!(get_gl_implementation_angle_name(swift), "swiftshader");
        let none = GlImplementationParts::from_gl(GlImplementation::None);
        assert_eq!(get_gl_implementation_gl_name(none), "unknown");
        assert_eq!(get_gl_implementation_angle_name(none), "not defined");
    }

    #[test]
    fn software_implementations() {
        assert!(is_software_gl_implementation(
            GlImplementationParts::from_angle(ANGLEImplementation::SwiftShader)
        ));
        assert!(is_software_gl_implementation(
            GlImplementationParts::from_angle(ANGLEImplementation::D3D11Warp)
        ));
        assert!(!is_software_gl_implementation(
            GlImplementationParts::from_angle(ANGLEImplementation::Vulkan)
        ));
        assert!(is_swiftshader_gl_implementation(
            GlImplementationParts::from_angle(ANGLEImplementation::SwiftShader)
        ));
        assert!(is_warp_gl_implementation(
            GlImplementationParts::from_angle(ANGLEImplementation::D3D11Warp)
        ));
    }

    #[test]
    fn switches_of_an_implementation() {
        let mut cl = CommandLine::from_argv(["chrome", "--use-gl=stub", "--other"]);
        set_gl_implementation_command_line_switches(
            &GlImplementationParts::from_angle(ANGLEImplementation::Vulkan),
            &mut cl,
        );
        assert_eq!(cl.switch_value(USE_GL), "angle");
        assert_eq!(cl.switch_value(USE_ANGLE), "vulkan");
        assert!(cl.has_switch("other"));
    }

    #[test]
    fn requested_implementation_from_switches() {
        let none = CommandLine::from_argv(["chrome"]);
        assert_eq!(
            get_requested_gl_implementation_from_command_line(&none),
            None
        );
        assert!(!has_requested_software_gl_implementation_from_command_line(
            &none
        ));

        let angle_only = CommandLine::from_argv(["chrome", "--use-angle=vulkan"]);
        assert_eq!(
            get_requested_gl_implementation_from_command_line(&angle_only),
            Some(GlImplementationParts::from_angle(
                ANGLEImplementation::Vulkan
            ))
        );

        let mock = CommandLine::from_argv(["chrome", "--use-gl=mock"]);
        assert_eq!(
            get_requested_gl_implementation_from_command_line(&mock),
            Some(GlImplementationParts::from_gl(GlImplementation::MockGl))
        );
    }

    #[test]
    fn overriding_software_gl_for_tests_selects_software() {
        let cl = CommandLine::from_argv(["chrome", "--override-use-software-gl-for-tests"]);
        assert!(has_requested_software_gl_implementation_from_command_line(
            &cl
        ));
    }

    #[test]
    fn filtered_extension_list_keeps_empty_parts() {
        let disabled = vec!["GL_B".to_owned()];
        assert_eq!(
            filter_gl_extension_list(Some("GL_A  GL_B GL_C"), &disabled),
            "GL_A  GL_C"
        );
        assert_eq!(filter_gl_extension_list(None, &disabled), "");
        assert_eq!(filter_gl_extension_list(Some(""), &disabled), "");
    }

    #[test]
    fn null_draw_bindings_are_restored_by_guard() {
        set_null_draw_gl_bindings(true);
        {
            let _guard = DisableNullDrawGlBindings::new();
            assert!(!has_initialized_null_draw_gl_bindings());
        }
        assert!(has_initialized_null_draw_gl_bindings());
        set_null_draw_gl_bindings(false);
    }

    struct FailingLoader;

    impl NativeLibraryLoader for FailingLoader {
        fn load(&self, _filename: &str) -> Result<Rc<dyn GlNativeLibrary>, String> {
            Err("no such file".to_owned())
        }
    }

    #[test]
    fn load_failure_reports_the_file_and_the_error() {
        let result = load_library_and_print_error(&FailingLoader, "libGL.so");
        assert_eq!(
            result.err().as_deref(),
            Some("Failed to load libGL.so: no such file")
        );
    }

    #[test]
    fn current_implementation_is_per_thread_state() {
        set_gl_implementation(GlImplementation::MockGl);
        assert_eq!(get_gl_implementation(), GlImplementation::MockGl);
        set_angle_implementation(ANGLEImplementation::OpenGL);
        assert_eq!(get_angle_implementation(), ANGLEImplementation::OpenGL);
        assert_eq!(get_gl_implementation(), GlImplementation::EglAngle);
        set_gl_implementation_parts(GlImplementationParts::from_gl(GlImplementation::None));
        assert_eq!(get_gl_implementation_parts().gl, GlImplementation::None);
    }
}
