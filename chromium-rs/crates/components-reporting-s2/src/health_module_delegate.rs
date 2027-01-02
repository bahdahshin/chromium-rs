// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/health/health_module_delegate.h` and `.cc`.
//!
//! The C++ class is a template method: the public methods call the private
//! virtual `Do*` methods, which a subclass implements. Here the subclass
//! implements [`HealthModuleDelegateImpl`], and [`HealthModuleDelegate`] holds
//! it together with the `initialized_` flag.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_proto::components::reporting::proto::synced::health::{
    ERPHealthData, HealthDataHistory,
};
use components_reporting_s1::status::Status;

/// `reporting::HealthCallback`: receives a copy of the health data.
pub type HealthCallback = Box<dyn FnOnce(ERPHealthData)>;

/// The `Do*` methods of `HealthModuleDelegate`, which are implemented by the
/// production code and by the tests.
pub trait HealthModuleDelegateImpl {
    /// `DoInit`: the initialization logic.
    fn do_init(&mut self) -> Status;

    /// `DoGetERPHealthData`: gets a copy of the health data and runs `cb`
    /// with it.
    fn do_get_erp_health_data(&self, cb: HealthCallback);

    /// `DoPostHealthRecord`: writes a history record.
    fn do_post_health_record(&mut self, history: HealthDataHistory);
}

/// `HealthModuleDelegate`: the interface between the Health Module and the
/// underlying data that needs to be stored.
///
/// The C++ class has a sequence checker, and `GetWeakPtr` returns a
/// `base::WeakPtr`. The delegate is used on one thread. Use
/// [`HealthModuleDelegate::get_weak_ptr`] for the weak pointer: it needs the
/// delegate to be in an `Rc<RefCell<_>>`.
pub struct HealthModuleDelegate<D: HealthModuleDelegateImpl> {
    implementation: D,
    initialized: bool,
}

impl<D: HealthModuleDelegateImpl> HealthModuleDelegate<D> {
    /// Creates a delegate that is not initialized yet.
    pub fn new(implementation: D) -> Self {
        Self {
            implementation,
            initialized: false,
        }
    }

    /// `Init`: runs `DoInit`. The delegate is initialized if it succeeds. On
    /// failure the C++ logs an error, which is not written here.
    pub fn init(&mut self) {
        let init_result = self.implementation.do_init();
        if !init_result.ok() {
            return;
        }
        self.initialized = true;
    }

    /// `IsInitialized`.
    pub fn is_initialized(&self) -> bool {
        self.initialized
    }

    /// `GetERPHealthData`: runs `DoGetERPHealthData`.
    pub fn get_erp_health_data(&self, cb: HealthCallback) {
        self.implementation.do_get_erp_health_data(cb);
    }

    /// `PostHealthRecord`: runs `DoPostHealthRecord`.
    pub fn post_health_record(&mut self, record: HealthDataHistory) {
        self.implementation.do_post_health_record(record);
    }

    /// `GetWeakPtr`: a weak pointer to the delegate, which does not keep it
    /// alive.
    pub fn get_weak_ptr(this: &Rc<RefCell<Self>>) -> Weak<RefCell<Self>> {
        Rc::downgrade(this)
    }

    /// Gives access to the implementation, for the tests of the
    /// implementation.
    pub fn implementation(&self) -> &D {
        &self.implementation
    }

    /// Gives mutable access to the implementation.
    pub fn implementation_mut(&mut self) -> &mut D {
        &mut self.implementation
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_reporting_s1::status::error;

    struct FakeImpl {
        init_status: Status,
        posted: Vec<HealthDataHistory>,
    }

    impl HealthModuleDelegateImpl for FakeImpl {
        fn do_init(&mut self) -> Status {
            self.init_status.clone()
        }

        fn do_get_erp_health_data(&self, cb: HealthCallback) {
            cb(ERPHealthData::default());
        }

        fn do_post_health_record(&mut self, history: HealthDataHistory) {
            self.posted.push(history);
        }
    }

    #[test]
    fn init_sets_initialized_only_on_success() {
        let mut ok = HealthModuleDelegate::new(FakeImpl {
            init_status: Status::status_ok().clone(),
            posted: Vec::new(),
        });
        assert!(!ok.is_initialized());
        ok.init();
        assert!(ok.is_initialized());

        let mut failing = HealthModuleDelegate::new(FakeImpl {
            init_status: Status::new(error::INTERNAL, "failed"),
            posted: Vec::new(),
        });
        failing.init();
        assert!(!failing.is_initialized());
    }

    #[test]
    fn post_and_get_reach_the_implementation() {
        let mut delegate = HealthModuleDelegate::new(FakeImpl {
            init_status: Status::status_ok().clone(),
            posted: Vec::new(),
        });
        delegate.post_health_record(HealthDataHistory::default());
        assert_eq!(1, delegate.implementation().posted.len());
        let called = Rc::new(RefCell::new(false));
        let called_in_callback = Rc::clone(&called);
        delegate.get_erp_health_data(Box::new(move |_| {
            *called_in_callback.borrow_mut() = true;
        }));
        assert!(*called.borrow());
    }

    #[test]
    fn weak_pointer_does_not_keep_the_delegate_alive() {
        let delegate = Rc::new(RefCell::new(HealthModuleDelegate::new(FakeImpl {
            init_status: Status::status_ok().clone(),
            posted: Vec::new(),
        })));
        let weak = HealthModuleDelegate::get_weak_ptr(&delegate);
        assert!(weak.upgrade().is_some());
        drop(delegate);
        assert!(weak.upgrade().is_none());
    }
}
