// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/renderer_factory_selector_unittest.cc`.

use super::*;
use crate::renderer_factory::RendererFactory;
use media_base_s4::overlay_info::RequestOverlayInfoCb;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use ui_gfx_s3::color_space::ColorSpace;

/// The C++ `FakeFactory`. It creates no renderer.
struct FakeFactory {
    renderer_type: RendererType,
}

impl FakeFactory {
    fn new(renderer_type: RendererType) -> Self {
        Self { renderer_type }
    }

    fn factory_type(&self) -> RendererType {
        self.renderer_type
    }
}

impl RendererFactory for FakeFactory {
    type Renderer = ();
    type TaskRunner = ();
    type AudioRendererSink = ();
    type VideoRendererSink = ();

    fn create_renderer(
        &mut self,
        _media_task_runner: Arc<()>,
        _worker_task_runner: Arc<()>,
        _audio_renderer_sink: Arc<()>,
        _video_renderer_sink: Arc<()>,
        _request_overlay_info_cb: RequestOverlayInfoCb,
        _target_color_space: &ColorSpace,
    ) -> Box<()> {
        Box::new(())
    }
}

/// The C++ `RendererFactorySelectorTest` fixture.
struct Fixture {
    selector: RendererFactorySelector<FakeFactory>,
    // The value that each conditional factory's callback returns.
    condition_met_map: BTreeMap<RendererType, Rc<Cell<bool>>>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            selector: RendererFactorySelector::default(),
            condition_met_map: BTreeMap::new(),
        }
    }

    fn add_base_factory(&mut self, renderer_type: RendererType) {
        self.selector
            .add_base_factory(renderer_type, FakeFactory::new(renderer_type));
    }

    fn add_factory(&mut self, renderer_type: RendererType) {
        self.selector
            .add_factory(renderer_type, FakeFactory::new(renderer_type));
    }

    fn add_conditional_factory(&mut self, renderer_type: RendererType) {
        let condition = Rc::new(Cell::new(false));
        self.condition_met_map
            .insert(renderer_type, Rc::clone(&condition));
        self.selector.add_conditional_factory(
            renderer_type,
            FakeFactory::new(renderer_type),
            Box::new(move || condition.get()),
        );
    }

    fn set_condition(&self, renderer_type: RendererType, met: bool) {
        if let Some(condition) = self.condition_met_map.get(&renderer_type) {
            condition.set(met);
        }
    }

    fn currently_selected_renderer_type(&mut self) -> Option<RendererType> {
        self.selector
            .get_current_factory()
            .map(|factory| factory.factory_type())
    }
}

#[test]
fn single_factory() {
    let mut f = Fixture::new();
    f.add_base_factory(RendererType::RendererImpl);
    assert_eq!(
        Some(RendererType::RendererImpl),
        f.currently_selected_renderer_type()
    );
}

#[test]
fn multiple_factory() {
    let mut f = Fixture::new();
    f.add_base_factory(RendererType::RendererImpl);
    f.add_factory(RendererType::Mojo);

    assert_eq!(
        Some(RendererType::RendererImpl),
        f.currently_selected_renderer_type()
    );

    f.selector.set_base_renderer_type(RendererType::Mojo);
    assert_eq!(
        Some(RendererType::Mojo),
        f.currently_selected_renderer_type()
    );
}

#[test]
fn conditional_factory() {
    let mut f = Fixture::new();
    f.add_base_factory(RendererType::RendererImpl);
    f.add_factory(RendererType::Mojo);
    f.add_conditional_factory(RendererType::Courier);

    assert_eq!(
        Some(RendererType::RendererImpl),
        f.currently_selected_renderer_type()
    );

    f.set_condition(RendererType::Courier, true);
    assert_eq!(
        Some(RendererType::Courier),
        f.currently_selected_renderer_type()
    );

    f.selector.set_base_renderer_type(RendererType::Mojo);
    assert_eq!(
        Some(RendererType::Courier),
        f.currently_selected_renderer_type()
    );

    f.set_condition(RendererType::Courier, false);
    assert_eq!(
        Some(RendererType::Mojo),
        f.currently_selected_renderer_type()
    );
}

#[test]
fn multiple_conditional_factories() {
    let mut f = Fixture::new();
    f.add_base_factory(RendererType::RendererImpl);
    f.add_conditional_factory(RendererType::Flinging);
    f.add_conditional_factory(RendererType::Courier);

    assert_eq!(
        Some(RendererType::RendererImpl),
        f.currently_selected_renderer_type()
    );

    f.set_condition(RendererType::Flinging, false);
    f.set_condition(RendererType::Courier, true);
    assert_eq!(
        Some(RendererType::Courier),
        f.currently_selected_renderer_type()
    );

    f.set_condition(RendererType::Flinging, true);
    f.set_condition(RendererType::Courier, false);
    assert_eq!(
        Some(RendererType::Flinging),
        f.currently_selected_renderer_type()
    );

    // It's up to the implementation detail to decide which one to use.
    f.set_condition(RendererType::Flinging, true);
    f.set_condition(RendererType::Courier, true);
    let selected = f.currently_selected_renderer_type();
    assert!(selected == Some(RendererType::Flinging) || selected == Some(RendererType::Courier));
}

#[test]
fn no_base_type_gives_no_factory() {
    let mut f = Fixture::new();
    f.add_factory(RendererType::Mojo);
    assert_eq!(None, f.selector.get_current_renderer_type());
    assert_eq!(None, f.currently_selected_renderer_type());
}
