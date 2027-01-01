// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/global_media_controls/media_item_manager_impl.cc` and `.h`: the
//! manager of the media items. `create` is `MediaItemManager::Create()`.
//!
//! The C++ class keeps raw pointers to its observers, producers and dialog
//! delegate. Here they are `Weak` references, and an entry whose object has
//! been dropped counts as absent, as a null pointer does in the C++ lookups.
//! The producers are kept in insertion order, not in pointer order.

use std::collections::{BTreeSet, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use components_download_s1::media_notification_item::{
    MediaNotificationItem, SOURCE_HISTOGRAM_NAME,
};

use crate::media_item_manager::{
    MediaDialogDelegate, MediaItemManager, MediaItemManagerObserver, MediaItemProducer,
};

/// `media_message_center::kCountHistogramName`, recorded by
/// `RecordConcurrentNotificationCount()`.
pub const COUNT_HISTOGRAM_NAME: &str = "Media.Notification.Count";

/// `MediaItemManager::Create()`: a new, empty manager that records its
/// histograms into `histograms`.
pub fn create<O, P, D>(
    histograms: Histograms,
) -> Box<dyn MediaItemManager<Observer = O, ItemProducer = P, DialogDelegate = D>>
where
    O: MediaItemManagerObserver + ?Sized + 'static,
    P: MediaItemProducer + 'static,
    D: MediaDialogDelegate<Item = P::Item, ItemUi = P::ItemUi> + ?Sized + 'static,
{
    Box::new(MediaItemManagerImpl::<O, P, D>::new(histograms))
}

/// `global_media_controls::MediaItemManagerImpl`.
pub struct MediaItemManagerImpl<O: ?Sized, P: ?Sized, D: ?Sized> {
    /// `dialog_delegate_`.
    dialog_delegate: Option<Weak<D>>,
    /// `dialog_opened_for_single_item_`.
    dialog_opened_for_single_item: bool,
    /// `item_producers_`.
    item_producers: Vec<Weak<P>>,
    /// `observers_`.
    observers: ObserverList<O>,
    histograms: Histograms,
}

/// `CHECK(value)`: ends the program when there is no value.
fn check_some<T>(value: Option<T>, what: &str) -> T {
    match value {
        Some(value) => value,
        None => panic!("CHECK failed: {what}"),
    }
}

impl<O: ?Sized, P: ?Sized, D: ?Sized> MediaItemManagerImpl<O, P, D> {
    /// `MediaItemManagerImpl()`.
    pub fn new(histograms: Histograms) -> Self {
        Self {
            dialog_delegate: None,
            dialog_opened_for_single_item: false,
            item_producers: Vec::new(),
            observers: ObserverList::default(),
            histograms,
        }
    }
}

impl<O, P, D> MediaItemManagerImpl<O, P, D>
where
    O: MediaItemManagerObserver + ?Sized,
    P: MediaItemProducer + ?Sized,
    D: MediaDialogDelegate<Item = P::Item, ItemUi = P::ItemUi> + ?Sized,
{
    /// The producers that are still alive, in insertion order.
    fn live_producers(&self) -> Vec<Rc<P>> {
        self.item_producers
            .iter()
            .filter_map(Weak::upgrade)
            .collect()
    }

    /// The dialog delegate, if it is set and still alive.
    fn live_dialog(&self) -> Option<Rc<D>> {
        self.dialog_delegate.as_ref().and_then(Weak::upgrade)
    }

    /// `GetItem()`: the first item that a producer has, if any.
    fn get_item(&self, id: &str) -> Option<Rc<P::Item>> {
        self.live_producers()
            .iter()
            .find_map(|producer| producer.get_media_item(id)?.upgrade())
    }

    /// `GetItemProducer()`: the first producer that has the item, if any.
    fn get_item_producer(&self, item_id: &str) -> Option<Rc<P>> {
        self.live_producers().into_iter().find(|producer| {
            producer
                .get_media_item(item_id)
                .is_some_and(|item| item.upgrade().is_some())
        })
    }

    /// `ShowMediaItemUI()`: shows the item in the open dialog. Returns false
    /// when there is no such item.
    fn show_media_item_ui(&self, id: &str) -> bool {
        let Some(item) = self.get_item(id) else {
            return false;
        };
        let delegate = check_some(self.live_dialog(), "dialog_delegate_");
        let item_ui = delegate.show_media_item(id, Rc::downgrade(&item));
        let producer = check_some(self.get_item_producer(id), "producer");
        producer.on_item_shown(id, item_ui);
        self.histograms
            .record(SOURCE_HISTOGRAM_NAME, item.get_source() as i64);
        true
    }

    /// `SetDialogDelegateCommon()`: sets the delegate and tells the observers.
    fn set_dialog_delegate_common(&mut self, delegate: Option<Weak<D>>) {
        debug_assert!(
            delegate.is_none() || self.live_dialog().is_none(),
            "DCHECK(!delegate || !dialog_delegate_)"
        );
        let opened = delegate.is_some();
        self.dialog_delegate = delegate;
        if opened {
            self.observers
                .notify(|observer| observer.on_media_dialog_opened());
        } else {
            self.observers
                .notify(|observer| observer.on_media_dialog_closed());
        }
    }

    /// `HasOpenDialogForItem()`.
    fn has_open_dialog_for_item(&self) -> bool {
        self.live_dialog().is_some() && self.dialog_opened_for_single_item
    }
}

impl<O, P, D> MediaItemManager for MediaItemManagerImpl<O, P, D>
where
    O: MediaItemManagerObserver + ?Sized,
    P: MediaItemProducer + ?Sized,
    D: MediaDialogDelegate<Item = P::Item, ItemUi = P::ItemUi> + ?Sized,
{
    type Observer = O;
    type ItemProducer = P;
    type DialogDelegate = D;

    /// `AddObserver()`. An observer that is added again has no effect.
    fn add_observer(&mut self, observer: Weak<O>) {
        if let Some(observer) = observer.upgrade() {
            self.observers.add(&observer);
        }
    }

    /// `RemoveObserver()`.
    fn remove_observer(&mut self, observer: &Weak<O>) {
        if let Some(observer) = observer.upgrade() {
            self.observers.remove(&observer);
        }
    }

    /// `AddItemProducer()`. A producer that is added again has no effect.
    fn add_item_producer(&mut self, producer: Weak<P>) {
        self.item_producers.retain(|p| p.strong_count() > 0);
        if !self
            .item_producers
            .iter()
            .any(|p| Weak::ptr_eq(p, &producer))
        {
            self.item_producers.push(producer);
        }
    }

    /// `RemoveItemProducer()`.
    fn remove_item_producer(&mut self, producer: &Weak<P>) {
        self.item_producers.retain(|p| !Weak::ptr_eq(p, producer));
    }

    /// `ShowItem()`.
    fn show_item(&mut self, id: &str) {
        // If new items come up while the dialog is open for a particular item,
        // do not show the new items.
        if !self.has_open_dialog_for_item() {
            self.on_items_changed();
            if self.live_dialog().is_none() {
                return;
            }
            self.show_media_item_ui(id);
        }
    }

    /// `HideItem()`.
    fn hide_item(&mut self, id: &str) {
        self.on_items_changed();
        if let Some(delegate) = self.live_dialog() {
            delegate.hide_media_item(id);
        }
    }

    /// `RefreshItem()`.
    fn refresh_item(&mut self, id: &str) {
        if let Some(delegate) = self.live_dialog() {
            let item = self.get_item(id).map(|item| Rc::downgrade(&item));
            delegate.refresh_media_item(id, item);
        }
    }

    /// `OnItemsChanged()`.
    fn on_items_changed(&mut self) {
        self.observers
            .notify(|observer| observer.on_item_list_changed());
    }

    /// `SetDialogDelegate()`.
    fn set_dialog_delegate(&mut self, delegate: Option<Weak<D>>) {
        self.dialog_opened_for_single_item = false;
        self.set_dialog_delegate_common(delegate);
        if self.live_dialog().is_none() {
            return;
        }
        let item_ids = self.get_active_item_ids();
        for id in &item_ids {
            self.show_media_item_ui(id);
        }
        for producer in self.live_producers() {
            producer.on_dialog_displayed();
        }
        self.histograms
            .record(COUNT_HISTOGRAM_NAME, item_ids.len() as i64);
    }

    /// `SetDialogDelegateForId()`.
    fn set_dialog_delegate_for_id(&mut self, delegate: Option<Weak<D>>, id: &str) {
        self.set_dialog_delegate_common(delegate);
        if self.live_dialog().is_none() {
            return;
        }
        if self.show_media_item_ui(id) {
            self.dialog_opened_for_single_item = true;
        }
    }

    /// `FocusDialog()`.
    fn focus_dialog(&mut self) {
        if let Some(delegate) = self.live_dialog() {
            delegate.focus();
        }
    }

    /// `HideDialog()`.
    fn hide_dialog(&mut self) {
        if let Some(delegate) = self.live_dialog() {
            delegate.hide_media_dialog();
        }
    }

    /// `HasActiveItems()`.
    fn has_active_items(&self) -> bool {
        !self.get_active_item_ids().is_empty()
    }

    /// `HasFrozenItems()`.
    fn has_frozen_items(&self) -> bool {
        self.live_producers()
            .iter()
            .any(|producer| producer.has_frozen_items())
    }

    /// `HasOpenDialog()`.
    fn has_open_dialog(&self) -> bool {
        self.live_dialog().is_some()
    }

    /// `GetActiveItemIds()`. The IDs are de-duplicated. Actively playing items
    /// come first.
    fn get_active_item_ids(&self) -> Vec<String> {
        // Get all the active item IDs and remove duplicates.
        let mut item_ids: BTreeSet<String> = BTreeSet::new();
        for producer in self.live_producers() {
            item_ids.extend(producer.get_active_controllable_item_ids());
        }

        // Sort the item IDs.
        let mut sorted_item_ids: VecDeque<String> = VecDeque::new();
        for id in item_ids {
            let producer = self.get_item_producer(&id);
            debug_assert!(producer.is_some(), "DCHECK(item_producer)");
            let Some(producer) = producer else {
                continue;
            };
            if producer.is_item_actively_playing(&id) {
                sorted_item_ids.push_front(id);
            } else {
                sorted_item_ids.push_back(id);
            }
        }
        Vec::from(sorted_item_ids)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::{BTreeMap, BTreeSet};
    use std::rc::{Rc, Weak};

    use chromium_base::metrics::Histograms;
    use chromium_base::time::TimeDelta;
    use chromium_mojom::services::media_session::public::mojom::media_session::MediaSessionAction;
    use components_download_s1::media_notification_item::{
        MediaNotificationItem, Source, SourceType, SOURCE_HISTOGRAM_NAME,
    };

    use super::*;
    use crate::media_item_manager::{
        MediaDialogDelegate, MediaItemManager, MediaItemManagerObserver, MediaItemProducer,
    };

    /// The notification item that a fake producer hands out.
    struct FakeItem;

    impl MediaNotificationItem for FakeItem {
        type View = ();

        fn set_view(&mut self, _view: Option<&()>) {}

        fn on_media_session_action_button_pressed(&mut self, _action: MediaSessionAction) {}

        fn seek_to(&mut self, _time: TimeDelta) {}

        fn dismiss(&mut self) {}

        fn set_volume(&mut self, _volume: f32) {}

        fn set_mute(&mut self, _mute: bool) {}

        fn request_media_remoting(&mut self) -> bool {
            false
        }

        fn get_source(&self) -> Source {
            Source::Web
        }

        fn get_source_type(&self) -> SourceType {
            SourceType::LocalMediaSession
        }

        fn get_source_id(&self) -> Option<chromium_base::token::UnguessableToken> {
            None
        }
    }

    /// `test::MockMediaItemObserver`: counts the calls.
    #[derive(Default)]
    struct FakeObserver {
        list_changed: Cell<u32>,
        opened: Cell<u32>,
        closed: Cell<u32>,
    }

    impl MediaItemManagerObserver for FakeObserver {
        fn on_item_list_changed(&self) {
            self.list_changed.set(self.list_changed.get() + 1);
        }
        fn on_media_dialog_opened(&self) {
            self.opened.set(self.opened.get() + 1);
        }
        fn on_media_dialog_closed(&self) {
            self.closed.set(self.closed.get() + 1);
        }
    }

    struct FakeEntry {
        active: bool,
        frozen: bool,
        playing: bool,
        item: Rc<FakeItem>,
    }

    /// `test::MockMediaItemProducer`: the items are added with `add_item`.
    #[derive(Default)]
    struct FakeProducer {
        items: RefCell<BTreeMap<String, FakeEntry>>,
        displayed: Cell<u32>,
    }

    impl FakeProducer {
        fn add_item(&self, id: &str, active: bool, frozen: bool, playing: bool) {
            self.items.borrow_mut().insert(
                id.to_owned(),
                FakeEntry {
                    active,
                    frozen,
                    playing,
                    item: Rc::new(FakeItem),
                },
            );
        }
    }

    impl MediaItemProducer for FakeProducer {
        type Item = FakeItem;
        type ItemUi = ();

        fn get_media_item(&self, id: &str) -> Option<Weak<FakeItem>> {
            self.items
                .borrow()
                .get(id)
                .map(|entry| Rc::downgrade(&entry.item))
        }

        fn get_active_controllable_item_ids(&self) -> BTreeSet<String> {
            self.items
                .borrow()
                .iter()
                .filter(|(_, entry)| entry.active)
                .map(|(id, _)| id.clone())
                .collect()
        }

        fn has_frozen_items(&self) -> bool {
            self.items.borrow().values().any(|entry| entry.frozen)
        }

        fn on_dialog_displayed(&self) {
            self.displayed.set(self.displayed.get() + 1);
        }

        fn is_item_actively_playing(&self, id: &str) -> bool {
            self.items
                .borrow()
                .get(id)
                .is_some_and(|entry| entry.playing)
        }
    }

    /// `test::MockMediaDialogDelegate`: records the IDs it is given.
    #[derive(Default)]
    struct FakeDelegate {
        shown: RefCell<Vec<String>>,
        refreshed: RefCell<Vec<String>>,
        hidden: RefCell<Vec<String>>,
        focused: Cell<u32>,
        dialog_hidden: Cell<u32>,
    }

    impl MediaDialogDelegate for FakeDelegate {
        type Item = FakeItem;
        type ItemUi = ();

        fn show_media_item(&self, id: &str, _item: Weak<FakeItem>) -> Option<Weak<()>> {
            self.shown.borrow_mut().push(id.to_owned());
            None
        }

        fn hide_media_item(&self, id: &str) {
            self.hidden.borrow_mut().push(id.to_owned());
        }

        fn refresh_media_item(&self, id: &str, _item: Option<Weak<FakeItem>>) {
            self.refreshed.borrow_mut().push(id.to_owned());
        }

        fn hide_media_dialog(&self) {
            self.dialog_hidden.set(self.dialog_hidden.get() + 1);
        }

        fn focus(&self) {
            self.focused.set(self.focused.get() + 1);
        }
    }

    type Manager = MediaItemManagerImpl<FakeObserver, FakeProducer, FakeDelegate>;

    /// The manager of `SetUp()`, with the observer added.
    struct Fixture {
        observer: Rc<FakeObserver>,
        histograms: Histograms,
        manager: Manager,
    }

    fn set_up() -> Fixture {
        let observer = Rc::new(FakeObserver::default());
        let histograms = Histograms::default();
        let mut manager = Manager::new(histograms.clone());
        manager.add_observer(Rc::downgrade(&observer));
        Fixture {
            observer,
            histograms,
            manager,
        }
    }

    fn sorted(mut ids: Vec<String>) -> Vec<String> {
        ids.sort();
        ids
    }

    #[test]
    fn shows_items_from_all_producers() {
        let mut f = set_up();
        // Before there are any active items, the item manager should not say
        // there are active items.
        let producer1 = Rc::new(FakeProducer::default());
        let producer2 = Rc::new(FakeProducer::default());
        f.manager.add_item_producer(Rc::downgrade(&producer1));
        f.manager.add_item_producer(Rc::downgrade(&producer2));

        assert!(!f.manager.has_active_items());

        // Once there are active items, the item manager should say so.
        producer1.add_item("foo", true, false, false);
        producer1.add_item("foo2", true, false, false);
        producer2.add_item("bar", true, false, false);

        assert!(f.manager.has_active_items());

        // It should inform observers of this change.
        f.manager.on_items_changed();
        assert_eq!(f.observer.list_changed.get(), 1);

        // When a dialog is opened, it should receive all the items.
        let dialog_delegate = Rc::new(FakeDelegate::default());
        f.manager
            .set_dialog_delegate(Some(Rc::downgrade(&dialog_delegate)));
        assert_eq!(
            sorted(dialog_delegate.shown.borrow().clone()),
            ["bar", "foo", "foo2"]
        );
        assert_eq!(f.observer.opened.get(), 1);
        assert_eq!(producer1.displayed.get(), 1);
        assert_eq!(producer2.displayed.get(), 1);

        // Ensure that we properly recorded the number of active sessions shown.
        assert_eq!(f.histograms.count(COUNT_HISTOGRAM_NAME, 3), 1);

        f.manager.set_dialog_delegate(None);
        assert_eq!(f.observer.closed.get(), 1);
    }

    #[test]
    fn new_media_session_while_dialog_open() {
        let mut f = set_up();
        // First, start playing active media.
        let producer = Rc::new(FakeProducer::default());
        f.manager.add_item_producer(Rc::downgrade(&producer));
        producer.add_item("foo", true, false, false);
        assert!(f.manager.has_active_items());

        // Then, open a dialog.
        let dialog_delegate = Rc::new(FakeDelegate::default());
        f.manager
            .set_dialog_delegate(Some(Rc::downgrade(&dialog_delegate)));
        assert_eq!(*dialog_delegate.shown.borrow(), ["foo"]);
        assert_eq!(f.histograms.count(COUNT_HISTOGRAM_NAME, 1), 1);
        dialog_delegate.shown.borrow_mut().clear();

        // Then, have a new item start while the dialog is opened. This should
        // update the dialog.
        producer.add_item("bar", true, false, false);
        f.manager.show_item("bar");
        assert_eq!(*dialog_delegate.shown.borrow(), ["bar"]);

        // If we close this dialog and open a new one, the new one should
        // receive both media sessions immediately.
        f.manager.set_dialog_delegate(None);
        let new_dialog = Rc::new(FakeDelegate::default());
        f.manager
            .set_dialog_delegate(Some(Rc::downgrade(&new_dialog)));
        assert_eq!(sorted(new_dialog.shown.borrow().clone()), ["bar", "foo"]);
        assert_eq!(f.histograms.count(COUNT_HISTOGRAM_NAME, 1), 1);
        assert_eq!(f.histograms.count(COUNT_HISTOGRAM_NAME, 2), 1);
        f.manager.set_dialog_delegate(None);
    }

    #[test]
    fn can_open_dialog_for_specific_item() {
        let mut f = set_up();
        // Set up multiple producers with multiple items.
        let producer1 = Rc::new(FakeProducer::default());
        let producer2 = Rc::new(FakeProducer::default());
        f.manager.add_item_producer(Rc::downgrade(&producer1));
        f.manager.add_item_producer(Rc::downgrade(&producer2));
        producer1.add_item("foo", true, false, false);
        producer1.add_item("foo2", true, false, false);
        producer2.add_item("bar", true, false, false);
        producer2.add_item("bar2", true, false, false);

        // If we open a dialog for a specific item, it should only receive that
        // item.
        let dialog_delegate = Rc::new(FakeDelegate::default());
        f.manager
            .set_dialog_delegate_for_id(Some(Rc::downgrade(&dialog_delegate)), "foo2");
        assert_eq!(*dialog_delegate.shown.borrow(), ["foo2"]);

        // The producers shouldn't be informed of dialog opens for a specific
        // item, but the observer still should be.
        assert_eq!(producer1.displayed.get(), 0);
        assert_eq!(producer2.displayed.get(), 0);
        assert_eq!(f.observer.opened.get(), 1);

        // We should not have recorded any histograms for item count.
        assert_eq!(f.histograms.count(COUNT_HISTOGRAM_NAME, 1), 0);

        // If a new item becomes active while the dialog is opened for a
        // specific item, that new item should not show up in the dialog.
        producer1.add_item("foo3", true, false, false);
        f.manager.show_item("foo3");
        assert_eq!(*dialog_delegate.shown.borrow(), ["foo2"]);

        f.manager.set_dialog_delegate(None);
    }

    #[test]
    fn refresh_items() {
        let mut f = set_up();
        let producer = Rc::new(FakeProducer::default());
        f.manager.add_item_producer(Rc::downgrade(&producer));
        producer.add_item("foo", true, false, false);
        f.manager.show_item("foo");

        // Then, open a dialog.
        let dialog_delegate = Rc::new(FakeDelegate::default());
        f.manager
            .set_dialog_delegate(Some(Rc::downgrade(&dialog_delegate)));
        assert_eq!(*dialog_delegate.shown.borrow(), ["foo"]);
        dialog_delegate.shown.borrow_mut().clear();

        // Refresh this item.
        f.manager.refresh_item("foo");
        assert_eq!(*dialog_delegate.refreshed.borrow(), ["foo"]);
        assert!(dialog_delegate.shown.borrow().is_empty());

        f.manager.set_dialog_delegate(None);
    }

    #[test]
    fn hides_and_focuses_the_dialog_and_reports_frozen_items() {
        let mut f = set_up();
        let producer = Rc::new(FakeProducer::default());
        f.manager.add_item_producer(Rc::downgrade(&producer));
        producer.add_item("foo", false, true, false);
        producer.add_item("bar", true, false, true);

        assert!(f.manager.has_frozen_items());
        assert_eq!(f.manager.get_active_item_ids(), ["bar"]);
        assert!(!f.manager.has_open_dialog());

        let dialog_delegate = Rc::new(FakeDelegate::default());
        f.manager
            .set_dialog_delegate(Some(Rc::downgrade(&dialog_delegate)));
        assert!(f.manager.has_open_dialog());

        f.manager.hide_item("foo");
        assert_eq!(f.observer.list_changed.get(), 1);
        assert_eq!(*dialog_delegate.hidden.borrow(), ["foo"]);

        f.manager.focus_dialog();
        f.manager.hide_dialog();
        assert_eq!(dialog_delegate.focused.get(), 1);
        assert_eq!(dialog_delegate.dialog_hidden.get(), 1);

        f.manager.set_dialog_delegate(None);
        assert!(!f.manager.has_open_dialog());
    }

    #[test]
    fn actively_playing_items_come_first() {
        let mut f = set_up();
        let producer = Rc::new(FakeProducer::default());
        f.manager.add_item_producer(Rc::downgrade(&producer));
        producer.add_item("a", true, false, false);
        producer.add_item("b", true, false, true);
        producer.add_item("c", true, false, true);

        // The IDs are sorted; each playing item is put in front of the others.
        assert_eq!(f.manager.get_active_item_ids(), ["c", "b", "a"]);
    }

    #[test]
    fn dropped_producer_is_not_used() {
        let mut f = set_up();
        let producer = Rc::new(FakeProducer::default());
        f.manager.add_item_producer(Rc::downgrade(&producer));
        producer.add_item("foo", true, false, false);
        assert!(f.manager.has_active_items());
        drop(producer);
        assert!(!f.manager.has_active_items());
        assert!(f.manager.get_active_item_ids().is_empty());
    }

    #[test]
    fn source_histogram_is_recorded_when_an_item_is_shown() {
        let mut f = set_up();
        let producer = Rc::new(FakeProducer::default());
        f.manager.add_item_producer(Rc::downgrade(&producer));
        producer.add_item("foo", true, false, false);
        let dialog_delegate = Rc::new(FakeDelegate::default());
        f.manager
            .set_dialog_delegate_for_id(Some(Rc::downgrade(&dialog_delegate)), "foo");
        assert_eq!(
            f.histograms.samples(SOURCE_HISTOGRAM_NAME),
            [Source::Web as i64]
        );
        f.manager.set_dialog_delegate(None);
    }
}
