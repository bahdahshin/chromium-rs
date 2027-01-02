// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/power/auto_screen_brightness/model_config.{h,cc}`.

/// Tolerance for comparing two `f64` settings.
const TOLERANCE: f64 = 1e-10;

/// `ModelConfig`: the settings of an auto screen brightness model.
#[derive(Clone, Debug)]
pub struct ModelConfig {
    pub auto_brightness_als_horizon_seconds: f64,
    pub enabled: bool,
    pub log_lux: Vec<f64>,
    pub brightness: Vec<f64>,
    pub metrics_key: String,
    pub model_als_horizon_seconds: f64,
}

impl Default for ModelConfig {
    fn default() -> Self {
        Self {
            auto_brightness_als_horizon_seconds: -1.0,
            enabled: false,
            log_lux: Vec::new(),
            brightness: Vec::new(),
            metrics_key: String::new(),
            model_als_horizon_seconds: -1.0,
        }
    }
}

impl PartialEq for ModelConfig {
    /// Doubles are equal when they differ by less than the tolerance. A NaN
    /// difference does not count as a difference, as in the C++ comparison.
    fn eq(&self, config: &Self) -> bool {
        if (self.auto_brightness_als_horizon_seconds - config.auto_brightness_als_horizon_seconds)
            .abs()
            >= TOLERANCE
        {
            return false;
        }
        if self.enabled != config.enabled {
            return false;
        }
        if self.log_lux.len() != config.log_lux.len() {
            return false;
        }
        if self
            .log_lux
            .iter()
            .zip(config.log_lux.iter())
            .any(|(a, b)| (a - b).abs() >= TOLERANCE)
        {
            return false;
        }
        if self.brightness.len() != config.brightness.len() {
            return false;
        }
        if self
            .brightness
            .iter()
            .zip(config.brightness.iter())
            .any(|(a, b)| (a - b).abs() >= TOLERANCE)
        {
            return false;
        }
        if self.metrics_key != config.metrics_key {
            return false;
        }
        if (self.model_als_horizon_seconds - config.model_als_horizon_seconds).abs() >= TOLERANCE {
            return false;
        }
        true
    }
}

/// `IsValidModelConfig`. A NaN value is not rejected by the comparisons, as in
/// the C++ code.
pub fn is_valid_model_config(model_config: &ModelConfig) -> bool {
    if model_config.auto_brightness_als_horizon_seconds <= 0.0 {
        return false;
    }
    if model_config.log_lux.len() != model_config.brightness.len()
        || model_config.brightness.len() < 2
    {
        return false;
    }
    if model_config.metrics_key.is_empty() {
        return false;
    }
    if model_config.model_als_horizon_seconds <= 0.0 {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid() -> ModelConfig {
        ModelConfig {
            auto_brightness_als_horizon_seconds: 2.0,
            enabled: true,
            log_lux: vec![1.0, 2.0],
            brightness: vec![10.0, 20.0],
            metrics_key: "key".to_owned(),
            model_als_horizon_seconds: 3.0,
        }
    }

    #[test]
    fn default_values() {
        let config = ModelConfig::default();
        assert_eq!(config.auto_brightness_als_horizon_seconds, -1.0);
        assert!(!config.enabled);
        assert!(config.log_lux.is_empty());
        assert!(config.metrics_key.is_empty());
        assert_eq!(config.model_als_horizon_seconds, -1.0);
        assert!(!is_valid_model_config(&config));
    }

    #[test]
    fn equality_uses_tolerance() {
        let a = valid();
        assert_eq!(a, a.clone());
        let mut b = valid();
        b.log_lux[0] += 1e-11;
        assert_eq!(a, b);
        b.log_lux[0] += 1e-3;
        assert_ne!(a, b);
        let mut c = valid();
        c.enabled = false;
        assert_ne!(a, c);
        let mut d = valid();
        d.brightness.push(30.0);
        assert_ne!(a, d);
        let mut e = valid();
        e.metrics_key = "other".to_owned();
        assert_ne!(a, e);
        let mut f = valid();
        f.model_als_horizon_seconds = 3.5;
        assert_ne!(a, f);
    }

    #[test]
    fn validity() {
        assert!(is_valid_model_config(&valid()));
        let mut config = valid();
        config.auto_brightness_als_horizon_seconds = 0.0;
        assert!(!is_valid_model_config(&config));
        let mut config = valid();
        config.brightness = vec![10.0];
        assert!(!is_valid_model_config(&config));
        let mut config = valid();
        config.log_lux = vec![1.0];
        config.brightness = vec![10.0];
        assert!(!is_valid_model_config(&config));
        let mut config = valid();
        config.metrics_key.clear();
        assert!(!is_valid_model_config(&config));
        let mut config = valid();
        config.model_als_horizon_seconds = -0.5;
        assert!(!is_valid_model_config(&config));
    }
}
