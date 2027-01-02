// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/compositor/image_transport_factory.{h,cc}`.
//!
//! The process-wide singleton is a thread-local here: the factory is created
//! and used on the UI thread.

use std::cell::RefCell;

/// `ui::ContextFactory`, from `ui/compositor`, which no crate has. Its methods
/// are not used by this file, so it is a marker trait.
pub trait ContextFactory {}

/// `content::ImageTransportFactory`.
pub trait ImageTransportFactory {
    /// `DisableGpuCompositing()`: does nothing if GPU compositing is already
    /// disabled.
    fn disable_gpu_compositing(&mut self);

    /// `GetContextFactory()`: the image transport factory as a context factory
    /// for the compositor. `None` when the factory has none.
    fn get_context_factory(&mut self) -> Option<&mut dyn ContextFactory>;
}

thread_local! {
    /// `g_image_transport_factory`.
    static IMAGE_TRANSPORT_FACTORY: RefCell<Option<Box<dyn ImageTransportFactory>>> =
        const { RefCell::new(None) };
}

/// `ImageTransportFactory::SetFactory(factory)`.
///
/// # Panics
///
/// Panics if a factory is already set (`CHECK` in the C++).
pub fn set_factory(factory: Box<dyn ImageTransportFactory>) {
    IMAGE_TRANSPORT_FACTORY.with(|slot| {
        let mut slot = slot.borrow_mut();
        assert!(
            slot.is_none(),
            "CHECK failed: image transport factory already set"
        );
        *slot = Some(factory);
    });
}

/// `ImageTransportFactory::Terminate()`: drops the factory, if any.
pub fn terminate() {
    let factory = IMAGE_TRANSPORT_FACTORY.with(|slot| slot.borrow_mut().take());
    drop(factory);
}

/// `ImageTransportFactory::GetInstance()`, with the factory lent for the call.
/// `f` receives `None` when no factory is set.
pub fn with_instance<R>(
    f: impl FnOnce(Option<&mut (dyn ImageTransportFactory + 'static)>) -> R,
) -> R {
    IMAGE_TRANSPORT_FACTORY.with(|slot| {
        let mut guard = slot.borrow_mut();
        let factory: Option<&mut (dyn ImageTransportFactory + 'static)> = guard.as_deref_mut();
        f(factory)
    })
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    struct FakeFactory {
        disabled: Rc<Cell<bool>>,
    }

    impl ImageTransportFactory for FakeFactory {
        fn disable_gpu_compositing(&mut self) {
            self.disabled.set(true);
        }

        fn get_context_factory(&mut self) -> Option<&mut dyn ContextFactory> {
            None
        }
    }

    #[test]
    fn set_get_and_terminate() {
        assert!(with_instance(|factory| factory.is_none()));
        let disabled = Rc::new(Cell::new(false));
        set_factory(Box::new(FakeFactory {
            disabled: Rc::clone(&disabled),
        }));
        with_instance(|factory| {
            let factory = factory.expect("a factory is set");
            factory.disable_gpu_compositing();
            assert!(factory.get_context_factory().is_none());
        });
        assert!(disabled.get());
        terminate();
        assert!(with_instance(|factory| factory.is_none()));
    }

    #[test]
    #[should_panic(expected = "already set")]
    fn second_set_factory_is_a_check_failure() {
        let disabled = Rc::new(Cell::new(false));
        set_factory(Box::new(FakeFactory {
            disabled: Rc::clone(&disabled),
        }));
        set_factory(Box::new(FakeFactory { disabled }));
    }
}
