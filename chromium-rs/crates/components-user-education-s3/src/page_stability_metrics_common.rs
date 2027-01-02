// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/actor/core/page_stability_metrics_common.h` and
//! `page_stability_metrics_common.cc`: the outcomes and histogram names of the
//! renderer page stability metrics of the actor.

/// `actor::PageStabilityOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum PageStabilityOutcome {
    /// The outcome is not known.
    Unknown = 0,
    /// The network and the main thread became idle.
    NetworkAndMainThread = 1,
    /// The network and the main thread became idle after a delay.
    NetworkAndMainThreadDelayed = 2,
    /// The first paint of the page was stable.
    Paint = 3,
    /// The first paint of the page was stable after a delay.
    PaintDelayed = 4,
    /// The stability check timed out.
    Timeout = 5,
    /// The render frame went away.
    RenderFrameGoingAway = 6,
    /// The Mojo connection was lost.
    MojoDisconnected = 7,
}

impl PageStabilityOutcome {
    /// `kMaxValue`.
    pub const MAX_VALUE: PageStabilityOutcome = PageStabilityOutcome::MojoDisconnected;
}

/// `kActorRendererPageStabilityExitedStartDelayOnFirstPaintMetricName`.
pub const ACTOR_RENDERER_PAGE_STABILITY_EXITED_START_DELAY_ON_FIRST_PAINT_METRIC_NAME: &str =
    "Actor.RendererPageStability.ExitedStartDelayOnFirstPaint";
/// `kActorRendererPageStabilityOutcomeMetricName`.
pub const ACTOR_RENDERER_PAGE_STABILITY_OUTCOME_METRIC_NAME: &str =
    "Actor.RendererPageStability.Outcome";
/// `kActorRendererPageStabilityTotalTimeToStableMetricName`.
pub const ACTOR_RENDERER_PAGE_STABILITY_TOTAL_TIME_TO_STABLE_METRIC_NAME: &str =
    "Actor.RendererPageStability.TotalTimeToStable";
/// `kActorRendererPageStabilityTotalTimeToPaintStabilityMetricName`.
pub const ACTOR_RENDERER_PAGE_STABILITY_TOTAL_TIME_TO_PAINT_STABILITY_METRIC_NAME: &str =
    "Actor.RendererPageStability.TotalTimeToPaintStability";
/// `kActorRendererPageStabilityTotalTimeToRenderFrameGoingAwayMetricName`.
pub const ACTOR_RENDERER_PAGE_STABILITY_TOTAL_TIME_TO_RENDER_FRAME_GOING_AWAY_METRIC_NAME: &str =
    "Actor.RendererPageStability.TotalTimeToRenderFrameGoingAway";
/// `kActorRendererPageStabilityTimeFromMonitoringToStableMetricName`.
pub const ACTOR_RENDERER_PAGE_STABILITY_TIME_FROM_MONITORING_TO_STABLE_METRIC_NAME: &str =
    "Actor.RendererPageStability.TimeFromMonitoringToStable";
/// `kActorRendererPageStabilityTimeFromMonitoringToPaintStabilityMetricName`.
pub const ACTOR_RENDERER_PAGE_STABILITY_TIME_FROM_MONITORING_TO_PAINT_STABILITY_METRIC_NAME: &str =
    "Actor.RendererPageStability.TimeFromMonitoringToPaintStability";
/// `kActorRendererPageStabilityTimeFromMonitoringToNetworkAndMainThreadIdleMetricName`.
pub const ACTOR_RENDERER_PAGE_STABILITY_TIME_FROM_MONITORING_TO_NETWORK_AND_MAIN_THREAD_IDLE_METRIC_NAME: &str =
    "Actor.RendererPageStability.TimeFromMonitoringToNetworkAndMainThreadIdle";
/// `kActorRendererPaintStabilityTimeToFirstInteractionContentfulPaintMetricName`.
pub const ACTOR_RENDERER_PAINT_STABILITY_TIME_TO_FIRST_INTERACTION_CONTENTFUL_PAINT_METRIC_NAME:
    &str = "Actor.RendererPaintStability.TimeToFirstInteractionContentfulPaint";
/// `kActorRendererPaintStabilityTimeBetweenInteractionContentfulPaintsMetricName`.
pub const ACTOR_RENDERER_PAINT_STABILITY_TIME_BETWEEN_INTERACTION_CONTENTFUL_PAINTS_METRIC_NAME:
    &str = "Actor.RendererPaintStability.TimeBetweenInteractionContentfulPaints";
/// `kActorRendererPaintStabilitySubsequentInteractionContentfulPaintCountMetricName`.
pub const ACTOR_RENDERER_PAINT_STABILITY_SUBSEQUENT_INTERACTION_CONTENTFUL_PAINT_COUNT_METRIC_NAME:
    &str = "Actor.RendererPaintStability.SubsequentInteractionContentfulPaintCount";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcome_values_match_the_cpp() {
        assert_eq!(0, PageStabilityOutcome::Unknown as u8);
        assert_eq!(3, PageStabilityOutcome::Paint as u8);
        assert_eq!(7, PageStabilityOutcome::MojoDisconnected as u8);
        assert_eq!(
            PageStabilityOutcome::MojoDisconnected,
            PageStabilityOutcome::MAX_VALUE
        );
    }

    #[test]
    fn metric_names_match_the_cpp() {
        assert_eq!(
            "Actor.RendererPaintStability.SubsequentInteractionContentfulPaintCount",
            ACTOR_RENDERER_PAINT_STABILITY_SUBSEQUENT_INTERACTION_CONTENTFUL_PAINT_COUNT_METRIC_NAME
        );
        assert_eq!(
            "Actor.RendererPageStability.TimeFromMonitoringToNetworkAndMainThreadIdle",
            ACTOR_RENDERER_PAGE_STABILITY_TIME_FROM_MONITORING_TO_NETWORK_AND_MAIN_THREAD_IDLE_METRIC_NAME
        );
    }
}
