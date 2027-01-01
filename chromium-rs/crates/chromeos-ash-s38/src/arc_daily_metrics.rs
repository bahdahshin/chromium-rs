// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/experiences/arc/metrics/arc_daily_metrics.h` and `.cc`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::value::{Dict, Value};
use components_metrics_s6::daily_event::{DailyEvent, DailyEventObserver, IntervalType};
use components_prefs_s2::pref_service::PrefService;

use crate::arc_prefs::{ARC_DAILY_METRICS_KILLS, ARC_DAILY_METRICS_SAMPLE};
use crate::uma::{histograms, uma_histogram_exact_linear};

/// The name of the histogram used to report that the daily event happened.
pub const DAILY_EVENT_HISTOGRAM_NAME: &str = "Arc.DailyEventInterval";

/// The VM types that kills are counted for. Every other VM type of the concierge
/// response is `Unknown`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VmType {
    ArcVm,
    Borealis,
    PluginVm,
    Termina,
    Unknown,
}

/// One VM of a concierge `ListVmsResponse`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VmEntry {
    /// `None` when the entry has no `vm_info`.
    pub vm_info: Option<VmType>,
}

/// The concierge `ListVmsResponse`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListVmsResponse {
    pub success: bool,
    pub vms: Vec<VmEntry>,
}

const KILL_COUNT_ALL: usize = 0;
const KILL_COUNT_ONLY_ARC: usize = 1;
/// Background VMs are all treated the same, so name the first one. They are, in
/// order: Crostini (`Termina`), Plugin VM, Steam (`Borealis`), and unknown VMs.
const KILL_COUNT_FIRST_BACKGROUND_VM: usize = 2;
/// Keep count last so we can easily iterate.
const KILL_COUNT_NUM: usize = 6;

/// The VM type that each background kill counter counts.
const KILL_COUNT_TYPE_VM: [VmType; KILL_COUNT_NUM] = [
    VmType::Unknown,  // kKillCountAll not used
    VmType::Unknown,  // kKillCountOnlyArc not used
    VmType::Termina,  // kKillCountCrostini
    VmType::PluginVm, // kKillCountPluginVm
    VmType::Borealis, // kKillCountSteam
    VmType::Unknown,  // kKillCountUnknownVm
];

/// Counts of low memory kills for one group of VMs.
struct KillCounts {
    pref_prefix: &'static str,
    hist_prefix: &'static str,
    oom: i32,
    foreground: i32,
    perceptible: i32,
    cached: i32,
}

impl KillCounts {
    fn new(pref_prefix: &'static str, hist_prefix: &'static str) -> Self {
        Self {
            pref_prefix,
            hist_prefix,
            oom: 0,
            foreground: 0,
            perceptible: 0,
            cached: 0,
        }
    }

    fn load(&mut self, pref: &Dict) {
        self.oom = find_int(pref, self.pref_prefix, "oom");
        self.foreground = find_int(pref, self.pref_prefix, "foreground");
        self.perceptible = find_int(pref, self.pref_prefix, "perceptible");
        self.cached = find_int(pref, self.pref_prefix, "cached");
    }

    fn save(&self, out_pref: &mut Dict) {
        // Only save counter values that are non-zero, to reduce the size of prefs.
        let entries = [
            ("oom", self.oom),
            ("foreground", self.foreground),
            ("perceptible", self.perceptible),
            ("cached", self.cached),
        ];
        for (name, value) in entries {
            if value > 0 {
                out_pref.insert(format!("{}{name}", self.pref_prefix), Value::Int(value));
            }
        }
    }

    fn increment(&mut self, oom: i32, foreground: i32, perceptible: i32, cached: i32) {
        self.oom = self.oom.saturating_add(oom);
        self.foreground = self.foreground.saturating_add(foreground);
        self.perceptible = self.perceptible.saturating_add(perceptible);
        self.cached = self.cached.saturating_add(cached);
    }

    fn update_uma_daily(&mut self) {
        let hist = self.hist_prefix;
        uma_histogram_exact_linear(
            &format!("Arc.App.LowMemoryKills{hist}.OomDaily"),
            i64::from(self.oom),
            50,
        );
        uma_histogram_exact_linear(
            &format!("Arc.App.LowMemoryKills{hist}.ForegroundDaily"),
            i64::from(self.foreground),
            50,
        );
        uma_histogram_exact_linear(
            &format!("Arc.App.LowMemoryKills{hist}.PerceptibleDaily"),
            i64::from(self.perceptible),
            50,
        );
        uma_histogram_exact_linear(
            &format!("Arc.App.LowMemoryKills{hist}.CachedDaily"),
            i64::from(self.cached),
            50,
        );

        // Reset the counts for the next day. ArcDailyMetrics is responsible for
        // resetting the cached values in prefs.
        self.oom = 0;
        self.foreground = 0;
        self.perceptible = 0;
        self.cached = 0;
    }
}

/// `base::DictValue::FindInt(prefix + name).value_or(0)`.
fn find_int(pref: &Dict, prefix: &str, name: &str) -> i32 {
    pref.get(&format!("{prefix}{name}"))
        .and_then(Value::as_int)
        .unwrap_or(0)
}

/// The state that the observer of the daily event changes.
struct State {
    prefs: Rc<PrefService>,
    kills_prev_vms: HashSet<VmType>,
    kills: [KillCounts; KILL_COUNT_NUM],
}

impl State {
    fn on_daily_event(&mut self) {
        for kill_counts in &mut self.kills {
            kill_counts.update_uma_daily();
        }

        // Reset counters.
        self.prefs.set_dict(ARC_DAILY_METRICS_KILLS, Dict::new());
    }
}

/// Calls `ArcDailyMetrics::OnDailyEvent`. It holds only a weak reference, so the
/// daily event, which the metrics own, does not keep the state alive.
struct DailyObserver {
    state: Weak<RefCell<State>>,
}

impl DailyEventObserver for DailyObserver {
    fn on_daily_event(&mut self, _interval_type: IntervalType) {
        if let Some(state) = self.state.upgrade() {
            state.borrow_mut().on_daily_event();
        }
    }
}

/// The clock of the daily event: the system time, and the monotonic time of
/// this process.
struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Time {
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
        Time::from_origin(TimeDelta::from_micros(micros))
    }

    fn now_ticks(&self) -> TimeTicks {
        static START: OnceLock<Instant> = OnceLock::new();
        let start = START.get_or_init(Instant::now);
        let micros = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
        TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }
}

/// Keeps track of daily metrics logged by ArcMetricsService, so that values can
/// be restored after restarts.
pub struct ArcDailyMetrics {
    state: Rc<RefCell<State>>,
    daily_event: DailyEvent,
}

impl ArcDailyMetrics {
    /// Restores the kill counts from `prefs`, and starts the daily event.
    pub fn new(prefs: Rc<PrefService>) -> Self {
        let mut daily_event = DailyEvent::new(
            Rc::clone(&prefs),
            ARC_DAILY_METRICS_SAMPLE,
            DAILY_EVENT_HISTOGRAM_NAME,
            Rc::new(SystemClock),
            histograms(),
        );

        // Restore kill counts.
        let pref = prefs.get_dict(ARC_DAILY_METRICS_KILLS);
        let mut kills = [
            KillCounts::new("", ""),
            KillCounts::new("arc_", ".OnlyArc"),
            KillCounts::new("crostini_", ".Crostini"),
            KillCounts::new("plugin_", ".PluginVm"),
            KillCounts::new("steam_", ".Steam"),
            KillCounts::new("unknown_", ".UnknownVm"),
        ];
        for kill_counts in &mut kills {
            kill_counts.load(&pref);
        }
        let state = Rc::new(RefCell::new(State {
            prefs,
            kills_prev_vms: HashSet::new(),
            kills,
        }));

        // Set up daily event.
        daily_event.add_observer(Box::new(DailyObserver {
            state: Rc::downgrade(&state),
        }));
        daily_event.check_interval();

        Self { state, daily_event }
    }

    /// Receives the number of kills by priority since the last call.
    pub fn on_low_memory_kill_counts(
        &mut self,
        vms_list: Option<&ListVmsResponse>,
        oom: i32,
        foreground: i32,
        perceptible: i32,
        cached: i32,
    ) {
        {
            let mut state = self.state.borrow_mut();

            // Build set of VMs running now.
            let mut curr_vms = HashSet::new();
            if let Some(vms_list) = vms_list.filter(|list| list.success) {
                for vm in &vms_list.vms {
                    // A VM with no vm_info is skipped, with a warning in the C++.
                    if let Some(vm_type) = vm.vm_info {
                        curr_vms.insert(vm_type);
                    }
                }
            }

            // Which VMs are context for a kill is the union of the VMs running now, and
            // the VMs running at the end of the last sample.
            let vms: HashSet<VmType> = curr_vms.union(&state.kills_prev_vms).copied().collect();
            state.kills_prev_vms = curr_vms;

            state.kills[KILL_COUNT_ALL].increment(oom, foreground, perceptible, cached);

            // If ARCVM is the only VM.
            if vms.contains(&VmType::ArcVm) && vms.len() == 1 {
                state.kills[KILL_COUNT_ONLY_ARC].increment(oom, foreground, perceptible, cached);
            }

            // All background VM counters don't care what other VMs are running.
            for i in KILL_COUNT_FIRST_BACKGROUND_VM..KILL_COUNT_NUM {
                if let Some(vm_type) = KILL_COUNT_TYPE_VM.get(i) {
                    if vms.contains(vm_type) {
                        state.kills[i].increment(oom, foreground, perceptible, cached);
                    }
                }
            }
            // Updating prefs is not free, so skip it if we didn't have any kill counts.
            if oom != 0 || foreground != 0 || perceptible != 0 || cached != 0 {
                let mut pref = Dict::new();
                for kill_counts in &state.kills {
                    kill_counts.save(&mut pref);
                }
                state.prefs.set_dict(ARC_DAILY_METRICS_KILLS, pref);
            }
        }

        self.daily_event.check_interval();
    }

    /// Replaces the daily event, for tests.
    pub fn set_daily_event_for_testing(&mut self, daily_event: DailyEvent) {
        self.daily_event = daily_event;
        self.daily_event.add_observer(Box::new(DailyObserver {
            state: Rc::downgrade(&self.state),
        }));
    }

    /// The daily event, for tests.
    pub fn get_daily_event_for_testing(&mut self) -> &mut DailyEvent {
        &mut self.daily_event
    }

    /// `OnDailyEvent`: writes the daily kill counts to the histograms, and
    /// resets the kill counts in the prefs.
    pub fn on_daily_event(&self, _interval_type: IntervalType) {
        self.state.borrow_mut().on_daily_event();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kill_counts_save_skips_zero_counters() {
        let mut kills = KillCounts::new("arc_", ".OnlyArc");
        kills.increment(2, 0, 3, 0);
        let mut pref = Dict::new();
        kills.save(&mut pref);
        assert_eq!(pref.get("arc_oom"), Some(&Value::Int(2)));
        assert_eq!(pref.get("arc_perceptible"), Some(&Value::Int(3)));
        assert!(!pref.contains_key("arc_foreground"));
        assert!(!pref.contains_key("arc_cached"));
    }

    #[test]
    fn kill_counts_load_restores_values() {
        let mut pref = Dict::new();
        pref.insert("crostini_foreground".to_owned(), Value::Int(4));
        let mut kills = KillCounts::new("crostini_", ".Crostini");
        kills.load(&pref);
        assert_eq!(kills.foreground, 4);
        assert_eq!(kills.oom, 0);
    }

    #[test]
    fn update_uma_daily_resets_counts() {
        let mut kills = KillCounts::new("", "");
        kills.increment(1, 2, 3, 4);
        kills.update_uma_daily();
        assert_eq!(
            (kills.oom, kills.foreground, kills.perceptible, kills.cached),
            (0, 0, 0, 0)
        );
        assert_eq!(
            crate::uma::histograms().count("Arc.App.LowMemoryKills.OomDaily", 1),
            1
        );
        assert_eq!(
            crate::uma::histograms().count("Arc.App.LowMemoryKills.CachedDaily", 4),
            1
        );
    }
}
