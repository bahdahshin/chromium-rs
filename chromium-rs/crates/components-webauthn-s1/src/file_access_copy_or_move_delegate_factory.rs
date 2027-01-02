// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/file_access/file_access_copy_or_move_delegate_factory.{h,cc}`.
//!
//! The C++ keeps one factory per process in a static pointer. Creating a new
//! factory replaces the old one, which is deleted, and `DeleteInstance` deletes
//! the current one. Here the registry is a `static` with a `Mutex`, and it owns
//! the factory as an `Arc`.

use std::sync::{Arc, Mutex};

use services_network_s9::copy_or_move_hook_delegate::CopyOrMoveHookDelegate;

/// `FileAccessCopyOrMoveDelegateFactory`: makes the hooks of copy and move
/// operations that restrict data transfer.
pub trait FileAccessCopyOrMoveDelegateFactory: Send + Sync {
    /// `MakeHook`. `None` is the C++ `nullptr`.
    fn make_hook(&self) -> Option<Box<dyn CopyOrMoveHookDelegate>>;
}

/// The one factory of the process. The `Option` is the C++ null pointer.
static INSTANCE: Mutex<Option<Arc<dyn FileAccessCopyOrMoveDelegateFactory>>> = Mutex::new(None);

fn lock_instance(
) -> std::sync::MutexGuard<'static, Option<Arc<dyn FileAccessCopyOrMoveDelegateFactory>>> {
    match INSTANCE.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// `FileAccessCopyOrMoveDelegateFactory::Get`: the existing instance, if any.
pub fn get() -> Option<Arc<dyn FileAccessCopyOrMoveDelegateFactory>> {
    lock_instance().clone()
}

/// `FileAccessCopyOrMoveDelegateFactory::HasInstance`: whether an instance
/// exists, without forcing an initialization.
pub fn has_instance() -> bool {
    lock_instance().is_some()
}

/// `FileAccessCopyOrMoveDelegateFactory::DeleteInstance`: deletes the existing
/// instance, if any. Restricting data transfer is no longer required.
pub fn delete_instance() {
    // The previous instance is dropped after the lock is released.
    let previous = lock_instance().take();
    drop(previous);
}

/// The constructor of a factory: the new instance becomes the one of the
/// process. The instance that was there before is deleted.
pub fn install(factory: Arc<dyn FileAccessCopyOrMoveDelegateFactory>) {
    let previous = lock_instance().replace(factory);
    drop(previous);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicI32, Ordering};
    use std::sync::MutexGuard;

    /// Counts the live test instances, as `FactoryTestInstance::instance_counter`.
    static INSTANCE_COUNTER: AtomicI32 = AtomicI32::new(0);

    /// The registry is global, so the tests run one at a time.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    struct FactoryTestInstance;

    impl FactoryTestInstance {
        fn make() -> Arc<dyn FileAccessCopyOrMoveDelegateFactory> {
            INSTANCE_COUNTER.fetch_add(1, Ordering::SeqCst);
            Arc::new(FactoryTestInstance)
        }
    }

    impl Drop for FactoryTestInstance {
        fn drop(&mut self) {
            INSTANCE_COUNTER.fetch_sub(1, Ordering::SeqCst);
        }
    }

    impl FileAccessCopyOrMoveDelegateFactory for FactoryTestInstance {
        fn make_hook(&self) -> Option<Box<dyn CopyOrMoveHookDelegate>> {
            None
        }
    }

    /// Takes the test lock and resets the global state, as the C++ SetUp does.
    fn set_up() -> MutexGuard<'static, ()> {
        let guard = match TEST_LOCK.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        delete_instance();
        INSTANCE_COUNTER.store(0, Ordering::SeqCst);
        guard
    }

    #[test]
    fn get_empty_singleton() {
        let _guard = set_up();
        assert!(get().is_none());
    }

    #[test]
    fn has_empty_singleton() {
        let _guard = set_up();
        assert!(!has_instance());
    }

    #[test]
    fn instance_get_instance() {
        let _guard = set_up();
        install(FactoryTestInstance::make());
        assert!(get().is_some());
    }

    #[test]
    fn instance_has_instance() {
        let _guard = set_up();
        install(FactoryTestInstance::make());
        assert!(has_instance());
    }

    #[test]
    fn delete_instance_get_instance() {
        let _guard = set_up();
        install(FactoryTestInstance::make());
        delete_instance();
        assert!(get().is_none());
    }

    #[test]
    fn delete_instance_has_instance() {
        let _guard = set_up();
        install(FactoryTestInstance::make());
        delete_instance();
        assert!(!has_instance());
    }

    #[test]
    fn delete_empty_instance() {
        let _guard = set_up();
        delete_instance();
        assert!(!has_instance());
    }

    #[test]
    fn delete_instance_destruct() {
        let _guard = set_up();
        install(FactoryTestInstance::make());
        delete_instance();
        assert_eq!(INSTANCE_COUNTER.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn multi_set_instance() {
        let _guard = set_up();
        install(FactoryTestInstance::make());
        install(FactoryTestInstance::make());
        assert_eq!(INSTANCE_COUNTER.load(Ordering::SeqCst), 1);
    }
}
