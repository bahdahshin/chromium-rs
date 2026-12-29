// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/tracing/public/mojom/trace_config_mojom_traits.{h,cc}.
//!
//! Each C++ `StructTraits` getter is a field here, or a method where the C++
//! getter computes its value. The C++ `Read` is `from_mojom`, which returns
//! `None` where the C++ returns false. The mojom form is `to_mojom`, which the
//! C++ generated code builds with the getters.

use chromium_base::time::TimeDelta;
use chromium_base::token::{Token, UnguessableToken};
use chromium_mojom::mojo::public::mojom::base::token as mojom_token;
use chromium_mojom::mojo::public::mojom::base::unguessable_token as mojom_unguessable_token;
use chromium_mojom::services::tracing::public::mojom::perfetto_service as wire;

use crate::perfetto::trace_config::{
    BufferConfig, BuiltinDataSource, DataSource, FillPolicy, IncrementalStateConfig,
};
use crate::perfetto::TraceConfig;

impl FillPolicy {
    /// `EnumTraits::ToMojom`.
    pub fn to_mojom(self) -> wire::BufferFillPolicy {
        match self {
            FillPolicy::Unspecified => wire::BufferFillPolicy::kUnspecified,
            FillPolicy::RingBuffer => wire::BufferFillPolicy::kRingBuffer,
            FillPolicy::Discard => wire::BufferFillPolicy::kDiscard,
        }
    }

    /// `EnumTraits::FromMojom`.
    pub fn from_mojom(input: wire::BufferFillPolicy) -> FillPolicy {
        match input {
            wire::BufferFillPolicy::kUnspecified => FillPolicy::Unspecified,
            wire::BufferFillPolicy::kRingBuffer => FillPolicy::RingBuffer,
            wire::BufferFillPolicy::kDiscard => FillPolicy::Discard,
        }
    }
}

impl BufferConfig {
    /// The mojom form, built from the getters `size_kb` and `fill_policy`.
    pub fn to_mojom(&self) -> wire::BufferConfig {
        wire::BufferConfig {
            size_kb: self.size_kb,
            fill_policy: self.fill_policy.to_mojom(),
        }
    }

    /// `StructTraits::Read`. The fill policy is a typed enum here, so the read
    /// cannot fail.
    pub fn from_mojom(data: wire::BufferConfig) -> BufferConfig {
        BufferConfig {
            size_kb: data.size_kb,
            fill_policy: FillPolicy::from_mojom(data.fill_policy),
        }
    }
}

impl DataSource {
    /// The mojom form, built from the getters `config` and `producer_name_filter`.
    pub fn to_mojom(&self) -> wire::DataSource {
        wire::DataSource {
            config: self.config.to_mojom(),
            producer_name_filter: self.producer_name_filter.clone(),
        }
    }

    /// `StructTraits::Read`. `None` if the config does not read.
    pub fn from_mojom(data: wire::DataSource) -> Option<DataSource> {
        Some(DataSource {
            config: crate::perfetto::DataSourceConfig::from_mojom(data.config)?,
            producer_name_filter: data.producer_name_filter,
        })
    }
}

impl BuiltinDataSource {
    /// The mojom form, built from the fields that the C++ getters return.
    pub fn to_mojom(&self) -> wire::PerfettoBuiltinDataSource {
        wire::PerfettoBuiltinDataSource {
            disable_clock_snapshotting: self.disable_clock_snapshotting,
            disable_trace_config: self.disable_trace_config,
            disable_system_info: self.disable_system_info,
            disable_service_events: self.disable_service_events,
            primary_trace_clock_id: self.primary_trace_clock,
        }
    }

    /// `StructTraits::Read`. Reading cannot fail: the fields are already typed.
    pub fn from_mojom(data: wire::PerfettoBuiltinDataSource) -> BuiltinDataSource {
        BuiltinDataSource {
            disable_clock_snapshotting: data.disable_clock_snapshotting,
            disable_trace_config: data.disable_trace_config,
            disable_system_info: data.disable_system_info,
            disable_service_events: data.disable_service_events,
            primary_trace_clock: data.primary_trace_clock_id,
        }
    }
}

impl IncrementalStateConfig {
    /// The mojom form, built from the field `clear_period_ms`.
    pub fn to_mojom(&self) -> wire::IncrementalStateConfig {
        wire::IncrementalStateConfig {
            clear_period_ms: self.clear_period_ms,
        }
    }

    /// `StructTraits::Read`. Reading cannot fail.
    pub fn from_mojom(data: wire::IncrementalStateConfig) -> IncrementalStateConfig {
        IncrementalStateConfig {
            clear_period_ms: data.clear_period_ms,
        }
    }
}

/// `saturated_cast<uint32_t>` of a positive number of milliseconds.
fn saturated_millis(delta: TimeDelta) -> u32 {
    u32::try_from(delta.in_millis()).unwrap_or(u32::MAX)
}

impl TraceConfig {
    /// `flush_period()`: `Milliseconds(flush_period_ms)`.
    pub fn flush_period(&self) -> TimeDelta {
        TimeDelta::from_millis(i64::from(self.flush_period_ms))
    }

    /// `flush_timeout()`: `Milliseconds(flush_timeout_ms)`.
    pub fn flush_timeout(&self) -> TimeDelta {
        TimeDelta::from_millis(i64::from(self.flush_timeout_ms))
    }

    /// `trace_uuid()`: a token if either half of the UUID is set.
    pub fn trace_uuid(&self) -> Option<Token> {
        if self.trace_uuid_msb.is_some() || self.trace_uuid_lsb.is_some() {
            Some(Token {
                high: self.trace_uuid_msb.unwrap_or(0),
                low: self.trace_uuid_lsb.unwrap_or(0),
            })
        } else {
            None
        }
    }

    /// `unique_session_name()`: the name parsed as a token. `None` if it is
    /// not set or does not parse.
    pub fn unique_session_name(&self) -> Option<UnguessableToken> {
        let text = self.unique_session_name.as_deref()?;
        let token = Token::from_string(text)?;
        UnguessableToken::deserialize(token.high, token.low)
    }

    /// The mojom form, built from the getters of the C++ traits.
    pub fn to_mojom(&self) -> wire::TraceConfig {
        wire::TraceConfig {
            data_sources: self.data_sources.iter().map(DataSource::to_mojom).collect(),
            perfetto_builtin_data_source: self.builtin_data_sources.to_mojom(),
            buffers: self.buffers.iter().map(BufferConfig::to_mojom).collect(),
            incremental_state_config: self.incremental_state_config.to_mojom(),
            duration_ms: self.duration_ms,
            flush_period: self.flush_period(),
            flush_timeout: self.flush_timeout(),
            write_into_file: self.write_into_file,
            trace_uuid: self.trace_uuid().map(|token| mojom_token::Token {
                high: token.high,
                low: token.low,
            }),
            unique_session_name: self.unique_session_name().map(|token| {
                let token = token.token();
                mojom_unguessable_token::UnguessableToken {
                    high: token.high,
                    low: token.low,
                }
            }),
        }
    }

    /// `StructTraits::Read`. `None` where the C++ returns false: a nested
    /// message does not read, a flush period or timeout is negative, or the
    /// unique session name is zero.
    pub fn from_mojom(data: wire::TraceConfig) -> Option<TraceConfig> {
        let data_sources = data
            .data_sources
            .into_iter()
            .map(DataSource::from_mojom)
            .collect::<Option<Vec<_>>>()?;
        let buffers = data
            .buffers
            .into_iter()
            .map(BufferConfig::from_mojom)
            .collect();
        let builtin_data_sources = BuiltinDataSource::from_mojom(data.perfetto_builtin_data_source);
        let incremental_state_config =
            IncrementalStateConfig::from_mojom(data.incremental_state_config);
        let trace_uuid = data.trace_uuid;
        let unique_session_name = match data.unique_session_name {
            Some(token) => {
                // A zero token does not deserialize, so the read fails.
                let token = UnguessableToken::deserialize(token.high, token.low)?;
                Some(token.token().to_string())
            }
            None => None,
        };
        if data.flush_period < TimeDelta::ZERO || data.flush_timeout < TimeDelta::ZERO {
            return None;
        }
        // Only set when positive, so that a config without a flush period or
        // timeout keeps the fields unset.
        let flush_period_ms = if data.flush_period > TimeDelta::ZERO {
            saturated_millis(data.flush_period)
        } else {
            0
        };
        let flush_timeout_ms = if data.flush_timeout > TimeDelta::ZERO {
            saturated_millis(data.flush_timeout)
        } else {
            0
        };
        Some(TraceConfig {
            data_sources,
            builtin_data_sources,
            buffers,
            incremental_state_config,
            duration_ms: data.duration_ms,
            flush_period_ms,
            flush_timeout_ms,
            write_into_file: data.write_into_file,
            trace_uuid_msb: trace_uuid.as_ref().map(|token| token.high),
            trace_uuid_lsb: trace_uuid.as_ref().map(|token| token.low),
            unique_session_name,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perfetto::DataSourceConfig;

    fn sample_config() -> TraceConfig {
        TraceConfig {
            data_sources: vec![DataSource {
                config: DataSourceConfig {
                    name: "track_event".to_owned(),
                    target_buffer: 1,
                    ..DataSourceConfig::default()
                },
                producer_name_filter: vec!["chrome".to_owned()],
            }],
            builtin_data_sources: BuiltinDataSource {
                disable_system_info: true,
                primary_trace_clock: 6,
                ..BuiltinDataSource::default()
            },
            buffers: vec![BufferConfig {
                size_kb: 4096,
                fill_policy: FillPolicy::RingBuffer,
            }],
            incremental_state_config: IncrementalStateConfig {
                clear_period_ms: 500,
            },
            duration_ms: 10_000,
            flush_period_ms: 2_000,
            flush_timeout_ms: 300,
            write_into_file: true,
            trace_uuid_msb: Some(1),
            trace_uuid_lsb: Some(2),
            unique_session_name: Some("0000000000000000000000000000002A".to_owned()),
        }
    }

    #[test]
    fn round_trip_keeps_fields() {
        let config = sample_config();
        assert_eq!(
            Some(config.clone()),
            TraceConfig::from_mojom(config.to_mojom())
        );
    }

    #[test]
    fn negative_flush_period_fails_the_read() {
        let mut data = sample_config().to_mojom();
        data.flush_period = TimeDelta::from_millis(-1);
        assert_eq!(None, TraceConfig::from_mojom(data));
    }

    #[test]
    fn zero_session_name_fails_the_read() {
        let mut data = sample_config().to_mojom();
        data.unique_session_name =
            Some(mojom_unguessable_token::UnguessableToken { high: 0, low: 0 });
        assert_eq!(None, TraceConfig::from_mojom(data));
    }

    #[test]
    fn unset_flush_periods_stay_zero() {
        let mut data = sample_config().to_mojom();
        data.flush_period = TimeDelta::ZERO;
        data.flush_timeout = TimeDelta::ZERO;
        let config = TraceConfig::from_mojom(data).expect("reads");
        assert_eq!(0, config.flush_period_ms);
        assert_eq!(0, config.flush_timeout_ms);
    }

    #[test]
    fn flush_period_saturates() {
        let mut data = sample_config().to_mojom();
        data.flush_period = TimeDelta::from_millis(i64::MAX / 2);
        let config = TraceConfig::from_mojom(data).expect("reads");
        assert_eq!(u32::MAX, config.flush_period_ms);
    }

    #[test]
    fn trace_uuid_needs_one_half() {
        let config = TraceConfig::default();
        assert_eq!(None, config.trace_uuid());
        let half = TraceConfig {
            trace_uuid_lsb: Some(5),
            ..TraceConfig::default()
        };
        assert_eq!(Some(Token { high: 0, low: 5 }), half.trace_uuid());
    }
}
