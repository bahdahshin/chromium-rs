//! Port of `components/metrics/content/extensions_helper.h`.
//!
//! `content::RenderProcessHost` is a type that the caller supplies as `R`,
//! so this code does not depend on the content layer.

/// `metrics::ExtensionsHelper`: tells whether a render process hosts an
/// extension. It is separate from the content stability provider, so that
/// the provider does not depend on extensions.
pub trait ExtensionsHelper<R: ?Sized> {
    /// Returns true if `render_process_host` is hosting an extension.
    fn is_extension_process(&mut self, render_process_host: &R) -> bool;
}
