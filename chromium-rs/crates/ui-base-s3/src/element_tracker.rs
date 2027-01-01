// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/interaction/element_tracker.h` and `element_tracker.cc`.
//!
//! The [`ElementTracker`] keeps the elements that are shown, and calls the
//! callbacks that were added for them when they are shown, activated, hidden,
//! or send a custom event.
//!
//! Ownership differs from C++. The C++ tracker keeps raw pointers to elements
//! that their owners destroy. Here an element is an `Rc<dyn TrackedElement>`,
//! and the tracker keeps `Weak` references. An element that is dropped without
//! being hidden is never returned again. [`ElementTracker`] is per thread: each
//! thread has its own instance, as the C++ has one per process.
//!
//! No `RefCell` borrow of the tracker is held while a callback runs, so a
//! callback may show, hide, or subscribe elements, or drop subscriptions.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use ui_gfx_s1::native_ui_types::NativeView;
use ui_gfx_s2::geometry::Rect;

use crate::callback_list::CallbackList;
pub use crate::callback_list::Subscription;
use crate::element_identifier::{ElementContext, ElementIdentifier};
use crate::safe_castable::{SafeCastTarget, SafeCastable, SafeCastableExt};
use crate::unique_identifier::UniqueIdentifier;

crate::unique_identifier_type!(
    /// `CustomElementEventType`: names an event that an element sends.
    pub CustomElementEventType
);

/// The argument of a callback: the element, or none if it was hidden during an
/// earlier callback of the same notification.
pub type ElementArg = Option<Rc<dyn TrackedElement>>;

/// `ElementTracker::Callback`: `RepeatingCallback<void(TrackedElement*)>`.
pub type Callback = Rc<dyn Fn(ElementArg)>;

/// `ElementTracker::ElementList`.
pub type ElementList = Vec<Rc<dyn TrackedElement>>;

/// `ElementTracker::Contexts`.
pub type Contexts = BTreeSet<ElementContext>;

/// `TrackedElement`: an element of the user interface that the tracker knows.
///
/// The methods that the C++ subclasses override have defaults here. The
/// C++ `ToString()` of `TrackedElement` is [`describe_tracked_element`].
pub trait TrackedElement: SafeCastable {
    /// `identifier()`: the identifier that names the element.
    fn identifier(&self) -> ElementIdentifier;

    /// `context()`: the context in which the element is shown.
    fn context(&self) -> ElementContext;

    /// `GetScreenBounds()`: an empty rectangle by default.
    fn get_screen_bounds(&self) -> Rect {
        Rect::default()
    }

    /// `GetNativeView()`: the null view by default.
    fn get_native_view(&self) -> NativeView<()> {
        NativeView::null()
    }

    /// `GetSecondaryIdentifier()`: distinguishes elements that share an
    /// identifier and a context. By default it is the address of the object.
    fn get_secondary_identifier(&self) -> String {
        format!("address:{:#x}", address_of(self))
    }
}

/// The address of an object, which identifies it in the tracker.
fn address_of<T: ?Sized>(object: &T) -> usize {
    std::ptr::from_ref(object).cast::<()>() as usize
}

/// `TrackedElement::ToString()`: the class name, the identifier, the secondary
/// identifier, and the context.
pub fn describe_tracked_element(element: &dyn TrackedElement) -> String {
    format!(
        "{}({} [{}], {})",
        element.safe_castable_class_name(),
        element.identifier(),
        element.get_secondary_identifier(),
        element.context()
    )
}

/// `ElementTrackerFrameworkDelegate`: the calls that a framework makes when an
/// element changes.
pub trait ElementTrackerFrameworkDelegate {
    /// `NotifyElementShown`.
    fn notify_element_shown(&self, element: &Rc<dyn TrackedElement>);
    /// `NotifyElementActivated`.
    fn notify_element_activated(&self, element: &Rc<dyn TrackedElement>);
    /// `NotifyElementHidden`.
    fn notify_element_hidden(&self, element: &Rc<dyn TrackedElement>);
    /// `NotifyCustomEvent`.
    fn notify_custom_event(
        &self,
        element: &Rc<dyn TrackedElement>,
        event_type: CustomElementEventType,
    );
}

/// The key of an element list: an identifier and a context. A null context
/// matches every context.
type LookupKey = (UniqueIdentifier, ElementContext);

type ElementCallbackList = CallbackList<ElementArg>;

/// The four kinds of callback that an element list keeps.
#[derive(Clone, Copy)]
enum CallbackKind {
    Shown,
    Activated,
    Hidden,
    CustomEvent,
}

#[derive(Clone, Default)]
struct ElementCallbacks {
    shown: ElementCallbackList,
    activated: ElementCallbackList,
    hidden: ElementCallbackList,
    custom_event: ElementCallbackList,
}

impl ElementCallbacks {
    fn get(&self, kind: CallbackKind) -> &ElementCallbackList {
        match kind {
            CallbackKind::Shown => &self.shown,
            CallbackKind::Activated => &self.activated,
            CallbackKind::Hidden => &self.hidden,
            CallbackKind::CustomEvent => &self.custom_event,
        }
    }

    fn is_empty(&self) -> bool {
        self.shown.is_empty()
            && self.activated.is_empty()
            && self.hidden.is_empty()
            && self.custom_event.is_empty()
    }
}

/// An element in a list, by address, with a weak reference to it.
#[derive(Clone)]
struct ElementRef {
    address: usize,
    element: Weak<dyn TrackedElement>,
}

/// `ElementTracker::ElementData`: the elements shown for one key, and the
/// callbacks of that key.
struct ElementData {
    identifier: UniqueIdentifier,
    context: ElementContext,
    elements: Vec<ElementRef>,
    callbacks: ElementCallbacks,
}

impl ElementData {
    /// `ElementData::identifier`: the identifier of the key.
    fn identifier(&self) -> UniqueIdentifier {
        self.identifier
    }

    /// `ElementData::context`: the context of the key.
    fn context(&self) -> ElementContext {
        self.context
    }

    /// `ElementData::num_elements`. An element that was dropped without being
    /// hidden does not count.
    fn num_elements(&self) -> usize {
        self.elements
            .iter()
            .filter(|e| e.element.strong_count() > 0)
            .count()
    }

    /// The first element that was not dropped.
    fn first_element(&self) -> Option<Rc<dyn TrackedElement>> {
        self.elements.iter().find_map(|e| e.element.upgrade())
    }

    fn is_empty(&self) -> bool {
        self.elements.is_empty() && self.callbacks.is_empty()
    }

    fn has_element(&self, address: usize) -> bool {
        self.elements.iter().any(|e| e.address == address)
    }

    /// Removes an element. Returns false if it was not in the list.
    fn remove_element(&mut self, address: usize) -> bool {
        match self.elements.iter().position(|e| e.address == address) {
            Some(index) => {
                self.elements.remove(index);
                true
            }
            None => false,
        }
    }

    fn snapshot(&self) -> ElementList {
        self.elements
            .iter()
            .filter_map(|e| e.element.upgrade())
            .collect()
    }
}

/// `ElementTracker::GarbageCollector`: removes the empty element lists when the
/// outermost notification ends, so that callbacks can change the lists.
#[derive(Default)]
struct GarbageCollectorState {
    frame_count: i32,
    candidates: BTreeSet<LookupKey>,
}

/// `ElementTracker::GarbageCollector::Frame`: holds a frame open while it lives.
struct GcFrame<'a> {
    tracker: &'a ElementTracker,
}

impl<'a> GcFrame<'a> {
    fn new(tracker: &'a ElementTracker) -> Self {
        tracker.gc_increment_frame_count();
        Self { tracker }
    }

    fn add(&self, key: LookupKey) {
        self.tracker.gc_add_candidate(key);
    }
}

impl Drop for GcFrame<'_> {
    fn drop(&mut self) {
        self.tracker.gc_decrement_frame_count();
    }
}

thread_local! {
    /// `ElementTracker::GetElementTracker()`: one tracker per thread.
    static ELEMENT_TRACKER: Rc<ElementTracker> = ElementTracker::new();
}

/// `ui::ElementTracker`: keeps the shown elements and their callbacks.
pub struct ElementTracker {
    this: Weak<ElementTracker>,
    /// `notification_elements_`: the elements of the notifications that are in
    /// progress. An entry is cleared when its element is hidden during the
    /// notification.
    notification_elements: RefCell<Vec<Option<Rc<dyn TrackedElement>>>>,
    element_data: RefCell<BTreeMap<LookupKey, ElementData>>,
    any_element_shown_callbacks: ElementCallbackList,
    gc: RefCell<GarbageCollectorState>,
}

impl ElementTracker {
    /// Creates a tracker. The C++ constructor is private; the tests use this.
    pub(crate) fn new() -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            notification_elements: RefCell::new(Vec::new()),
            element_data: RefCell::new(BTreeMap::new()),
            any_element_shown_callbacks: CallbackList::default(),
            gc: RefCell::new(GarbageCollectorState::default()),
        })
    }

    /// `GetElementTracker()`: the tracker of this thread.
    pub fn get_element_tracker() -> Rc<ElementTracker> {
        ELEMENT_TRACKER.with(Rc::clone)
    }

    /// `GetFrameworkDelegate()`: the tracker as the framework delegate.
    pub fn get_framework_delegate() -> Rc<dyn ElementTrackerFrameworkDelegate> {
        let tracker: Rc<dyn ElementTrackerFrameworkDelegate> = Self::get_element_tracker();
        tracker
    }

    /// `GetUniqueElement`: the only element for the key, or none. In debug
    /// builds, there must not be more than one.
    pub fn get_unique_element(
        &self,
        id: ElementIdentifier,
        context: ElementContext,
    ) -> Option<Rc<dyn TrackedElement>> {
        let data = self.element_data.borrow();
        let entry = data.get(&(id.identifier(), context))?;
        debug_assert!(entry.num_elements() <= 1);
        entry.first_element()
    }

    /// `GetFirstMatchingElement`: the first element for the key, or none.
    pub fn get_first_matching_element(
        &self,
        id: ElementIdentifier,
        context: ElementContext,
    ) -> Option<Rc<dyn TrackedElement>> {
        let data = self.element_data.borrow();
        data.get(&(id.identifier(), context))?.first_element()
    }

    /// `GetElementInAnyContext`: the first element with the identifier, in any
    /// context.
    pub fn get_element_in_any_context(
        &self,
        id: ElementIdentifier,
    ) -> Option<Rc<dyn TrackedElement>> {
        let data = self.element_data.borrow();
        data.iter()
            .filter(|(key, _)| key.0 == id.identifier())
            .find_map(|(_, entry)| entry.first_element())
    }

    /// `GetAllMatchingElements`: the elements for the key, in the order in which
    /// they were shown.
    pub fn get_all_matching_elements(
        &self,
        id: ElementIdentifier,
        context: ElementContext,
    ) -> ElementList {
        let data = self.element_data.borrow();
        data.get(&(id.identifier(), context))
            .map(ElementData::snapshot)
            .unwrap_or_default()
    }

    /// `GetAllMatchingElementsInAnyContext`.
    pub fn get_all_matching_elements_in_any_context(&self, id: ElementIdentifier) -> ElementList {
        let data = self.element_data.borrow();
        data.iter()
            .filter(|(key, _)| key.0 == id.identifier())
            .flat_map(|(_, entry)| entry.snapshot())
            .collect()
    }

    /// `IsElementVisible`: whether an element is shown for the key.
    pub fn is_element_visible(&self, id: ElementIdentifier, context: ElementContext) -> bool {
        self.element_data
            .borrow()
            .get(&(id.identifier(), context))
            .is_some_and(|entry| entry.num_elements() > 0)
    }

    /// `AddElementShownCallback`.
    ///
    /// # Panics
    ///
    /// Panics if `id` or `context` is null.
    pub fn add_element_shown_callback(
        &self,
        id: ElementIdentifier,
        context: ElementContext,
        callback: Callback,
    ) -> Subscription {
        assert!(id.is_set() && context.is_set());
        self.subscribe(id.identifier(), context, CallbackKind::Shown, callback)
    }

    /// `AddElementShownInAnyContextCallback`.
    ///
    /// # Panics
    ///
    /// Panics if `id` is null.
    pub fn add_element_shown_in_any_context_callback(
        &self,
        id: ElementIdentifier,
        callback: Callback,
    ) -> Subscription {
        assert!(id.is_set());
        self.subscribe(
            id.identifier(),
            ElementContext::default(),
            CallbackKind::Shown,
            callback,
        )
    }

    /// `AddElementActivatedCallback`.
    ///
    /// # Panics
    ///
    /// Panics if `id` or `context` is null.
    pub fn add_element_activated_callback(
        &self,
        id: ElementIdentifier,
        context: ElementContext,
        callback: Callback,
    ) -> Subscription {
        assert!(id.is_set() && context.is_set());
        self.subscribe(id.identifier(), context, CallbackKind::Activated, callback)
    }

    /// `AddElementActivatedInAnyContextCallback`.
    ///
    /// # Panics
    ///
    /// Panics if `id` is null.
    pub fn add_element_activated_in_any_context_callback(
        &self,
        id: ElementIdentifier,
        callback: Callback,
    ) -> Subscription {
        assert!(id.is_set());
        self.subscribe(
            id.identifier(),
            ElementContext::default(),
            CallbackKind::Activated,
            callback,
        )
    }

    /// `AddElementHiddenCallback`.
    ///
    /// # Panics
    ///
    /// Panics if `id` or `context` is null.
    pub fn add_element_hidden_callback(
        &self,
        id: ElementIdentifier,
        context: ElementContext,
        callback: Callback,
    ) -> Subscription {
        assert!(id.is_set() && context.is_set());
        self.subscribe(id.identifier(), context, CallbackKind::Hidden, callback)
    }

    /// `AddElementHiddenInAnyContextCallback`.
    ///
    /// # Panics
    ///
    /// Panics if `id` is null.
    pub fn add_element_hidden_in_any_context_callback(
        &self,
        id: ElementIdentifier,
        callback: Callback,
    ) -> Subscription {
        assert!(id.is_set());
        self.subscribe(
            id.identifier(),
            ElementContext::default(),
            CallbackKind::Hidden,
            callback,
        )
    }

    /// `AddCustomEventCallback(event_type, context, callback)`.
    ///
    /// # Panics
    ///
    /// Panics if `event_type` or `context` is null.
    pub fn add_custom_event_callback(
        &self,
        event_type: CustomElementEventType,
        context: ElementContext,
        callback: Callback,
    ) -> Subscription {
        assert!(event_type.is_set() && context.is_set());
        self.subscribe(
            event_type.identifier(),
            context,
            CallbackKind::CustomEvent,
            callback,
        )
    }

    /// `AddCustomEventInAnyContextCallback(event_type, callback)`.
    ///
    /// # Panics
    ///
    /// Panics if `event_type` is null.
    pub fn add_custom_event_in_any_context_callback(
        &self,
        event_type: CustomElementEventType,
        callback: Callback,
    ) -> Subscription {
        assert!(event_type.is_set());
        self.subscribe(
            event_type.identifier(),
            ElementContext::default(),
            CallbackKind::CustomEvent,
            callback,
        )
    }

    /// `AddCustomEventCallback(event_type, id, context, callback)`: the callback
    /// is called only for elements with identifier `id`. The C++ overload is
    /// named `add_custom_event_callback_with_id` here.
    ///
    /// # Panics
    ///
    /// Panics if `event_type` or `context` is null.
    pub fn add_custom_event_callback_with_id(
        &self,
        event_type: CustomElementEventType,
        id: ElementIdentifier,
        context: ElementContext,
        callback: Callback,
    ) -> Subscription {
        assert!(event_type.is_set() && context.is_set());
        self.subscribe(
            event_type.identifier(),
            context,
            CallbackKind::CustomEvent,
            filter_callback(callback, id),
        )
    }

    /// `AddCustomEventInAnyContextCallback(event_type, id, callback)`.
    ///
    /// # Panics
    ///
    /// Panics if `event_type` is null.
    pub fn add_custom_event_in_any_context_callback_with_id(
        &self,
        event_type: CustomElementEventType,
        id: ElementIdentifier,
        callback: Callback,
    ) -> Subscription {
        assert!(event_type.is_set());
        self.subscribe(
            event_type.identifier(),
            ElementContext::default(),
            CallbackKind::CustomEvent,
            filter_callback(callback, id),
        )
    }

    /// `GetAllContextsForTesting`: the non-null contexts of all lists.
    pub fn get_all_contexts_for_testing(&self) -> Contexts {
        self.element_data
            .borrow()
            .keys()
            .map(|key| key.1)
            .filter(|context| context.is_set())
            .collect()
    }

    /// `GetAllElementsForTesting`: the elements in all contexts, or only in
    /// `in_context` when it is given.
    pub fn get_all_elements_for_testing(&self, in_context: Option<ElementContext>) -> ElementList {
        self.element_data
            .borrow()
            .iter()
            .filter(|(key, _)| in_context.is_none_or(|context| context == key.1))
            .flat_map(|(_, entry)| entry.snapshot())
            .collect()
    }

    /// `AddAnyElementShownCallbackForTesting`: called for every shown element.
    pub fn add_any_element_shown_callback_for_testing(&self, callback: Callback) -> Subscription {
        self.any_element_shown_callbacks.add(callback)
    }

    /// `GetOrAddElementData` followed by a subscription to one of its lists.
    fn subscribe(
        &self,
        id: UniqueIdentifier,
        context: ElementContext,
        kind: CallbackKind,
        callback: Callback,
    ) -> Subscription {
        let key = self.get_or_add_element_data(id, context);
        let list = self
            .element_data
            .borrow()
            .get(&key)
            .map(|entry| entry.callbacks.get(kind).clone());
        list.map(|list| list.add(callback)).unwrap_or_default()
    }

    /// `GetOrAddElementData`: returns the key, after making sure its list exists.
    fn get_or_add_element_data(&self, id: UniqueIdentifier, context: ElementContext) -> LookupKey {
        let key = (id, context);
        let added = {
            let mut data = self.element_data.borrow_mut();
            match data.entry(key) {
                std::collections::btree_map::Entry::Occupied(_) => false,
                std::collections::btree_map::Entry::Vacant(vacant) => {
                    vacant.insert(self.new_element_data(key));
                    true
                }
            }
        };
        if added {
            UniqueIdentifier::register_known_identifier(id);
        }
        key
    }

    /// The `ElementData` for a new key. When any of its callbacks is removed, the
    /// list is checked for cleanup.
    fn new_element_data(&self, key: LookupKey) -> ElementData {
        let callbacks = ElementCallbacks::default();
        let tracker = self.this.clone();
        let removal: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(tracker) = tracker.upgrade() {
                tracker.maybe_cleanup(key);
            }
        });
        for kind in [
            CallbackKind::Shown,
            CallbackKind::Activated,
            CallbackKind::Hidden,
            CallbackKind::CustomEvent,
        ] {
            callbacks
                .get(kind)
                .set_removal_callback(Rc::clone(&removal));
        }
        ElementData {
            identifier: key.0,
            context: key.1,
            elements: Vec::new(),
            callbacks,
        }
    }

    /// The callbacks of a key, if its list exists. The lists are cloned, so no
    /// borrow of the tracker is held while they are called.
    fn callbacks_at(&self, key: LookupKey) -> Option<ElementCallbacks> {
        self.element_data
            .borrow()
            .get(&key)
            .map(|entry| entry.callbacks.clone())
    }

    fn data_has_element(&self, key: LookupKey, address: usize) -> bool {
        self.element_data
            .borrow()
            .get(&key)
            .is_some_and(|entry| entry.has_element(address))
    }

    /// `MaybeCleanup`: the list of a key is removed when it is empty.
    fn maybe_cleanup(&self, key: LookupKey) {
        let frame = GcFrame::new(self);
        frame.add(key);
    }

    fn push_notification(&self, element: Rc<dyn TrackedElement>) -> usize {
        let mut notifications = self.notification_elements.borrow_mut();
        notifications.push(Some(element));
        notifications.len() - 1
    }

    fn pop_notification(&self) {
        self.notification_elements.borrow_mut().pop();
    }

    /// The element in a notification slot, or none if it was cleared.
    fn notification_value(&self, slot: usize) -> ElementArg {
        self.notification_elements
            .borrow()
            .get(slot)
            .cloned()
            .flatten()
    }

    fn notify_shown(&self, element: &Rc<dyn TrackedElement>) {
        // `CHECK(id)` and `CHECK(context)` of the `TrackedElement` constructor. A
        // trait has no constructor, so they run when the element is shown.
        assert!(element.identifier().is_set(), "CHECK(id) failed");
        assert!(element.context().is_set(), "CHECK(context) failed");
        let slot = self.push_notification(Rc::clone(element));
        let _frame = GcFrame::new(self);
        let id = element.identifier().identifier();
        let context = element.context();
        let key = self.get_or_add_element_data(id, context);
        assert!(!self.data_has_element(key, address_of(element.as_ref())));
        self.notify_shown_in_data(key, slot);
        if self.notification_value(slot).is_some() {
            // `element_data_` for the null context.
            let any_key = (id, ElementContext::default());
            if self.callbacks_at(any_key).is_some() {
                self.notify_shown_in_data(any_key, slot);
            }
        }
        if self.notification_value(slot).is_some() {
            self.any_element_shown_callbacks
                .notify_with(|| Some(Rc::clone(element)));
        }
        self.pop_notification();
    }

    /// `ElementData::NotifyElementShown`: adds the element to the list of `key`
    /// if the context is set, then calls the shown callbacks.
    fn notify_shown_in_data(&self, key: LookupKey, slot: usize) {
        let Some(element) = self.notification_value(slot) else {
            panic!("CHECK(element) failed in NotifyElementShown");
        };
        let Some(callbacks) = self.callbacks_at(key) else {
            return;
        };
        if key.1.is_set() {
            let address = address_of(element.as_ref());
            let element_ref = ElementRef {
                address,
                element: Rc::downgrade(&element),
            };
            // The methods of the element are interface calls, so they run with no
            // borrow of the tracker held.
            let element_identifier = element.identifier().identifier();
            let element_context = element.context();
            let shown_in_list = self
                .element_data
                .borrow()
                .get(&key)
                .map(ElementData::snapshot)
                .unwrap_or_default();
            debug_assert!(
                !shown_in_list.iter().any(|other| {
                    other.get_secondary_identifier() == element.get_secondary_identifier()
                }),
                "Duplicate secondary ID found for {}",
                describe_tracked_element(element.as_ref())
            );
            let mut data = self.element_data.borrow_mut();
            if let Some(entry) = data.get_mut(&key) {
                assert_eq!(entry.identifier(), element_identifier);
                assert_eq!(entry.context(), element_context);
                assert!(!entry.has_element(address));
                entry.elements.push(element_ref);
            }
        }
        callbacks
            .shown
            .notify_with(|| self.notification_value(slot));
    }

    fn notify_activated(&self, element: &Rc<dyn TrackedElement>) {
        let slot = self.push_notification(Rc::clone(element));
        let _frame = GcFrame::new(self);
        let id = element.identifier().identifier();
        let context = element.context();
        let key = (id, context);
        let address = address_of(element.as_ref());
        let Some(callbacks) = self.callbacks_at(key) else {
            panic!("CHECK(it != element_data_.end()) failed in NotifyElementActivated");
        };
        assert!(!context.is_set() || self.data_has_element(key, address));
        callbacks
            .activated
            .notify_with(|| self.notification_value(slot));
        if self.notification_value(slot).is_some() {
            let any_key = (id, ElementContext::default());
            if let Some(callbacks) = self.callbacks_at(any_key) {
                callbacks
                    .activated
                    .notify_with(|| self.notification_value(slot));
            }
        }
        self.pop_notification();
    }

    fn notify_hidden(&self, element: &Rc<dyn TrackedElement>) {
        self.notify_hidden_parts(
            element.identifier().identifier(),
            element.context(),
            address_of(element.as_ref()),
            Some(Rc::clone(element)),
        );
    }

    /// `NotifyElementHidden`, from the parts of the element. `element` is what
    /// the callbacks receive. A dropped element has no `Rc`, so it sends none.
    fn notify_hidden_parts(
        &self,
        id: UniqueIdentifier,
        context: ElementContext,
        address: usize,
        element: ElementArg,
    ) {
        {
            let mut notifications = self.notification_elements.borrow_mut();
            for slot in notifications.iter_mut() {
                if slot
                    .as_ref()
                    .is_some_and(|shown| address_of(shown.as_ref()) == address)
                {
                    *slot = None;
                }
            }
        }
        let frame = GcFrame::new(self);
        let key = (id, context);
        let Some(callbacks) = self.callbacks_at(key) else {
            panic!("CHECK(it != element_data_.end()) failed in NotifyElementHidden");
        };
        if context.is_set() {
            let removed = self
                .element_data
                .borrow_mut()
                .get_mut(&key)
                .is_some_and(|entry| entry.remove_element(address));
            assert!(removed, "CHECK(it != element_lookup_.end()) failed");
        }
        callbacks.hidden.notify_with(|| element.clone());
        frame.add(key);
        let any_key = (id, ElementContext::default());
        if let Some(callbacks) = self.callbacks_at(any_key) {
            callbacks.hidden.notify_with(|| element.clone());
        }
    }

    fn notify_custom(&self, element: &Rc<dyn TrackedElement>, event_type: CustomElementEventType) {
        let _frame = GcFrame::new(self);
        let context = element.context();
        let address = address_of(element.as_ref());
        let key = (element.identifier().identifier(), context);
        assert!(
            self.callbacks_at(key).is_some() && self.data_has_element(key, address),
            "CHECK(entry != element_data_.end()) failed in NotifyCustomEvent"
        );
        let slot = self.push_notification(Rc::clone(element));
        let event_id = event_type.identifier();
        if let Some(callbacks) = self.callbacks_at((event_id, context)) {
            callbacks
                .custom_event
                .notify_with(|| self.notification_value(slot));
        }
        if let Some(callbacks) = self.callbacks_at((event_id, ElementContext::default())) {
            callbacks
                .custom_event
                .notify_with(|| self.notification_value(slot));
        }
        self.pop_notification();
    }

    fn gc_increment_frame_count(&self) {
        self.gc.borrow_mut().frame_count += 1;
    }

    fn gc_add_candidate(&self, key: LookupKey) {
        let mut gc = self.gc.borrow_mut();
        assert!(gc.frame_count >= 0);
        gc.candidates.insert(key);
    }

    /// Ends a frame. When the outermost frame ends, the empty lists among the
    /// candidates are removed. The removed lists are dropped after every borrow
    /// ends, since dropping a callback can drop a subscription.
    fn gc_decrement_frame_count(&self) {
        let candidates = {
            let mut gc = self.gc.borrow_mut();
            assert!(gc.frame_count >= 0);
            gc.frame_count -= 1;
            if gc.frame_count > 0 {
                return;
            }
            std::mem::take(&mut gc.candidates)
        };
        let mut removed = Vec::new();
        {
            let mut data = self.element_data.borrow_mut();
            for key in candidates {
                if data.get(&key).is_some_and(ElementData::is_empty) {
                    removed.extend(data.remove(&key));
                }
            }
        }
        drop(removed);
    }
}

/// `FilterCallback`: calls `callback` only for elements with identifier `id`.
fn filter_callback(callback: Callback, id: ElementIdentifier) -> Callback {
    Rc::new(move |element: ElementArg| {
        let matches = element
            .as_ref()
            .is_some_and(|shown| shown.identifier() == id);
        if matches {
            callback(element);
        }
    })
}

impl ElementTrackerFrameworkDelegate for ElementTracker {
    fn notify_element_shown(&self, element: &Rc<dyn TrackedElement>) {
        self.notify_shown(element);
    }

    fn notify_element_activated(&self, element: &Rc<dyn TrackedElement>) {
        self.notify_activated(element);
    }

    fn notify_element_hidden(&self, element: &Rc<dyn TrackedElement>) {
        self.notify_hidden(element);
    }

    fn notify_custom_event(
        &self,
        element: &Rc<dyn TrackedElement>,
        event_type: CustomElementEventType,
    ) {
        self.notify_custom(element, event_type);
    }
}

/// The shared state of a [`SafeElementReference`].
#[derive(Default)]
struct SafeElementState {
    subscription: Subscription,
    element: Option<Weak<dyn TrackedElement>>,
}

/// `ui::SafeElementReference`: a reference to an element that is cleared when
/// the element is hidden.
///
/// The C++ copies and moves re-subscribe, since the callback points at the
/// object. Here the state is shared, so a move needs no subscription, and a
/// copy makes a new state that subscribes.
#[derive(Default)]
pub struct SafeElementReference {
    state: Rc<RefCell<SafeElementState>>,
}

impl SafeElementReference {
    /// `SafeElementReference(TrackedElement* element)`.
    pub fn from_element(element: &Rc<dyn TrackedElement>) -> Self {
        let reference = Self::default();
        reference.set(Some(element));
        reference
    }

    /// `get()`: the element, or none if it is not set or was hidden.
    pub fn get(&self) -> Option<Rc<dyn TrackedElement>> {
        self.state.borrow().element.as_ref().and_then(Weak::upgrade)
    }

    /// `operator bool`: whether an element is referenced.
    pub fn is_set(&self) -> bool {
        self.get().is_some()
    }

    /// `operator=(TrackedElement*)`. Subscribes to the element when it changes.
    pub fn set(&self, element: Option<&Rc<dyn TrackedElement>>) {
        let changed = !same_element(self.get().as_ref(), element);
        if changed {
            self.state.borrow_mut().element = element.map(Rc::downgrade);
            subscribe(&self.state);
        }
    }

    /// `operator==(const TrackedElement*)`.
    pub fn eq_element(&self, other: Option<&Rc<dyn TrackedElement>>) -> bool {
        same_element(self.get().as_ref(), other)
    }

    /// `get_as<T>()`: calls `f` with the element as a `T`, if it is one. The
    /// reference is not returned, since the element is held only for the call.
    pub fn with_as<T: SafeCastTarget, R>(&self, f: impl FnOnce(&T) -> R) -> Option<R> {
        let element = self.get()?;
        element.as_a::<T>().map(f)
    }
}

impl Clone for SafeElementReference {
    fn clone(&self) -> Self {
        let reference = Self::default();
        reference.set(self.get().as_ref());
        reference
    }
}

impl PartialEq for SafeElementReference {
    fn eq(&self, other: &Self) -> bool {
        self.eq_element(other.get().as_ref())
    }
}

fn same_element(a: Option<&Rc<dyn TrackedElement>>, b: Option<&Rc<dyn TrackedElement>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
        _ => false,
    }
}

/// `SafeElementReference::Subscribe()`: subscribes to hiding of the element, with
/// the identifier and the context of the element. Drops the old subscription.
fn subscribe(state: &Rc<RefCell<SafeElementState>>) {
    let element = state.borrow().element.as_ref().and_then(Weak::upgrade);
    let Some(element) = element else {
        let old = std::mem::take(&mut state.borrow_mut().subscription);
        drop(old);
        return;
    };
    let weak_state = Rc::downgrade(state);
    let callback: Callback = Rc::new(move |hidden: ElementArg| {
        if let Some(state) = weak_state.upgrade() {
            on_element_hidden(&state, hidden.as_ref());
        }
    });
    let subscription = ElementTracker::get_element_tracker().add_element_hidden_callback(
        element.identifier(),
        element.context(),
        callback,
    );
    let old = std::mem::replace(&mut state.borrow_mut().subscription, subscription);
    drop(old);
}

/// `SafeElementReference::OnElementHidden`.
fn on_element_hidden(
    state: &Rc<RefCell<SafeElementState>>,
    element: Option<&Rc<dyn TrackedElement>>,
) {
    let current = state.borrow().element.as_ref().and_then(Weak::upgrade);
    if !same_element(current.as_ref(), element) {
        return;
    }
    let old = {
        let mut state = state.borrow_mut();
        state.element = None;
        std::mem::take(&mut state.subscription)
    };
    drop(old);
}

#[cfg(test)]
mod tests;
