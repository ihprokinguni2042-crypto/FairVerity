#![doc = include_str!("../docs/server.md")]

use crate::{Event, Report};
use serde::{Deserialize, Serialize};
use std::{error::Error, fmt};

/// World-space bounds in `[x, y, z]` order.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArenaBounds {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl ArenaBounds {
    fn valid(self) -> bool {
        self.min
            .into_iter()
            .zip(self.max)
            .all(|(min, max)| min.is_finite() && max.is_finite() && min <= max)
    }

    fn contains(self, position: [f64; 3], tolerance: f64) -> bool {
        position
            .into_iter()
            .zip(self.min.into_iter().zip(self.max))
            .all(|(value, (min, max))| min - value <= tolerance && value - max <= tolerance)
    }
}

/// Limits for a single player validator. Omitted JSON fields use the defaults.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ValidatorConfig {
    pub max_speed: f64,
    pub position_tolerance: f64,
    pub min_sample_interval_ms: u64,
    pub max_sample_gap_ms: u64,
    pub confirmation_samples: u32,
    pub confirmation_window_ms: u64,
    pub movement_risk: f64,
    pub bounds_risk: f64,
    pub risk_half_life_ms: u64,
    pub review_threshold: f64,
    pub bounds: Option<ArenaBounds>,
}

impl Default for ValidatorConfig {
    fn default() -> Self {
        Self {
            max_speed: 8.0,
            position_tolerance: 0.15,
            min_sample_interval_ms: 30,
            max_sample_gap_ms: 2_000,
            confirmation_samples: 3,
            confirmation_window_ms: 1_200,
            movement_risk: 20.0,
            bounds_risk: 25.0,
            risk_half_life_ms: 15_000,
            review_threshold: 55.0,
            bounds: None,
        }
    }
}

impl ValidatorConfig {
    fn validate(self) -> Result<(), ConfigError> {
        if !self.max_speed.is_finite() || self.max_speed < 0.0 {
            return Err(ConfigError("max_speed must be finite and nonnegative"));
        }
        if !self.position_tolerance.is_finite() || self.position_tolerance < 0.0 {
            return Err(ConfigError(
                "position_tolerance must be finite and nonnegative",
            ));
        }
        if self.min_sample_interval_ms == 0 || self.max_sample_gap_ms < self.min_sample_interval_ms
        {
            return Err(ConfigError(
                "sample timing limits must be positive and ordered",
            ));
        }
        if !self
            .max_speed
            .mul_add(
                self.max_sample_gap_ms as f64 / 1_000.0,
                self.position_tolerance,
            )
            .is_finite()
        {
            return Err(ConfigError("movement distance limit must be finite"));
        }
        if self.confirmation_samples == 0
            || u64::from(self.confirmation_samples - 1)
                > self.confirmation_window_ms / self.min_sample_interval_ms
        {
            return Err(ConfigError(
                "confirmation window cannot fit the requested samples",
            ));
        }
        if !(0.0..=100.0).contains(&self.movement_risk)
            || !(0.0..=100.0).contains(&self.bounds_risk)
        {
            return Err(ConfigError("risk increments must be between 0 and 100"));
        }
        if self.risk_half_life_ms == 0 {
            return Err(ConfigError("risk_half_life_ms must be positive"));
        }
        if !self.review_threshold.is_finite()
            || self.review_threshold <= 0.0
            || self.review_threshold > 100.0
        {
            return Err(ConfigError("review_threshold must be in (0, 100]"));
        }
        if self.bounds.is_some_and(|bounds| !bounds.valid()) {
            return Err(ConfigError("arena bounds must be finite and ordered"));
        }
        Ok(())
    }
}

/// A rejected validator configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigError(&'static str);

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl Error for ConfigError {}

/// Movement state from the authoritative game server.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum MovementState {
    /// Normal movement within the configured speed and bounds.
    #[default]
    Mobile,
    /// The player is rooted, paused, or otherwise held at a fixed position.
    Immobilized,
    /// This observation is the destination of a trusted spawn or relocation.
    Relocated,
}

/// A rule that produced a confirmed signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Violation {
    SpeedLimitExceeded,
    ImmobileDisplacement,
    PositionOutOfBounds,
}

impl Violation {
    fn flag(self) -> &'static str {
        match self {
            Self::SpeedLimitExceeded => "speed_limit_exceeded",
            Self::ImmobileDisplacement => "immobile_displacement",
            Self::PositionOutOfBounds => "position_out_of_bounds",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ConfirmedSignal {
    pub violation: Violation,
    pub tick_ms: u64,
}

/// Counts for the lifetime of a validator, including unconfirmed anomalies.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Statistics {
    pub observations: u64,
    pub invalid_positions: u64,
    pub duplicate_ticks: u64,
    pub stale_ticks: u64,
    pub sample_gaps: u64,
    pub trusted_relocations: u64,
    pub movement_checks: u64,
    pub movement_anomalies: u64,
    pub confirmed_movement_signals: u64,
    pub bounds_checks: u64,
    pub bounds_anomalies: u64,
    pub confirmed_bounds_signals: u64,
}

/// An advisory snapshot of aggregate evidence for administrators.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct AdminReport {
    pub risk: f64,
    pub peak_risk: f64,
    pub review_recommended: bool,
    pub last_tick_ms: Option<u64>,
    pub last_confirmed_signal: Option<ConfirmedSignal>,
    pub movement_anomaly_rate: Option<f64>,
    pub bounds_anomaly_rate: Option<f64>,
    pub statistics: Statistics,
}

#[derive(Debug, Clone, Copy)]
struct Sample {
    tick_ms: u64,
    position: [f64; 3],
}

impl From<Event> for Sample {
    fn from(event: Event) -> Self {
        Self {
            tick_ms: event.tick_ms,
            position: [event.x, event.y, event.z],
        }
    }
}

#[derive(Debug, Default)]
struct Evidence {
    count: u32,
    first_tick_ms: u64,
    last_counted_tick_ms: Option<u64>,
}

impl Evidence {
    fn clear(&mut self) {
        self.count = 0;
    }

    fn record(&mut self, tick_ms: u64, config: ValidatorConfig) -> bool {
        if self
            .last_counted_tick_ms
            .is_some_and(|last| tick_ms - last < config.min_sample_interval_ms)
        {
            return false;
        }
        self.last_counted_tick_ms = Some(tick_ms);
        if self.count == 0 || tick_ms - self.first_tick_ms > config.confirmation_window_ms {
            self.first_tick_ms = tick_ms;
            self.count = 0;
        }
        self.count += 1;
        if self.count == config.confirmation_samples {
            self.clear();
            return true;
        }
        false
    }
}

/// One chronological player session with bounded memory and advisory risk.
#[derive(Debug, Default)]
pub struct Validator {
    config: ValidatorConfig,
    last_tick_ms: Option<u64>,
    movement_anchor: Option<Sample>,
    immobilized: bool,
    immobilized_origin: Option<[f64; 3]>,
    movement_evidence: Evidence,
    bounds_evidence: Evidence,
    statistics: Statistics,
    last_confirmed_signal: Option<ConfirmedSignal>,
    risk: f64,
    peak_risk: f64,
}

impl Validator {
    /// Create a validator with validated movement limits and scoring settings.
    pub fn new(config: ValidatorConfig) -> Result<Self, ConfigError> {
        config.validate()?;
        Ok(Self {
            config,
            ..Self::default()
        })
    }

    /// Observe a normal movement sample.
    pub fn observe(&mut self, event: Event) -> Report {
        self.observe_with_state(event, MovementState::Mobile)
    }

    /// Observe a sample with game state supplied by the host server.
    pub fn observe_with_state(&mut self, event: Event, state: MovementState) -> Report {
        let sample = Sample::from(event);
        self.statistics.observations = self.statistics.observations.saturating_add(1);
        if !sample.position.into_iter().all(f64::is_finite) {
            self.statistics.invalid_positions = self.statistics.invalid_positions.saturating_add(1);
            return self.report(vec!["invalid_position".into()]);
        }

        let mut flags = Vec::new();
        if let Some(last_tick) = self.last_tick_ms {
            if sample.tick_ms == last_tick {
                self.statistics.duplicate_ticks = self.statistics.duplicate_ticks.saturating_add(1);
                return self.report(vec!["duplicate_tick".into()]);
            }
            if sample.tick_ms < last_tick {
                self.statistics.stale_ticks = self.statistics.stale_ticks.saturating_add(1);
                return self.report(vec!["out_of_order_tick".into()]);
            }

            let elapsed = sample.tick_ms - last_tick;
            self.risk *= (-(elapsed as f64) / self.config.risk_half_life_ms as f64).exp2();
            if elapsed > self.config.max_sample_gap_ms {
                self.statistics.sample_gaps = self.statistics.sample_gaps.saturating_add(1);
                self.clear_motion();
                self.bounds_evidence.clear();
                flags.push("sample_gap".into());
            }
        }
        self.last_tick_ms = Some(sample.tick_ms);

        if let Some(bounds) = self.config.bounds {
            self.statistics.bounds_checks = self.statistics.bounds_checks.saturating_add(1);
            if !bounds.contains(sample.position, self.config.position_tolerance) {
                self.statistics.bounds_anomalies =
                    self.statistics.bounds_anomalies.saturating_add(1);
                self.movement_evidence.clear();
                if self.bounds_evidence.record(sample.tick_ms, self.config) {
                    self.statistics.confirmed_bounds_signals =
                        self.statistics.confirmed_bounds_signals.saturating_add(1);
                    self.confirm(Violation::PositionOutOfBounds, sample.tick_ms, &mut flags);
                }
                return self.report(flags);
            }
            self.bounds_evidence.clear();
        }

        let immobilized = state == MovementState::Immobilized;
        if immobilized != self.immobilized || state == MovementState::Relocated {
            self.immobilized = immobilized;
            self.clear_motion();
        }
        if state == MovementState::Relocated {
            self.statistics.trusted_relocations =
                self.statistics.trusted_relocations.saturating_add(1);
        }
        self.check_movement(sample, &mut flags);
        self.report(flags)
    }

    /// Return the latest risk and aggregate evidence for human review.
    pub fn admin_report(&self) -> AdminReport {
        let statistics = self.statistics;
        AdminReport {
            risk: self.risk,
            peak_risk: self.peak_risk,
            review_recommended: self.risk >= self.config.review_threshold,
            last_tick_ms: self.last_tick_ms,
            last_confirmed_signal: self.last_confirmed_signal,
            movement_anomaly_rate: anomaly_rate(
                statistics.movement_anomalies,
                statistics.movement_checks,
            ),
            bounds_anomaly_rate: anomaly_rate(
                statistics.bounds_anomalies,
                statistics.bounds_checks,
            ),
            statistics,
        }
    }

    fn clear_motion(&mut self) {
        self.movement_anchor = None;
        self.immobilized_origin = None;
        self.movement_evidence.clear();
    }

    fn check_movement(&mut self, sample: Sample, flags: &mut Vec<String>) {
        let Some(anchor) = self.movement_anchor else {
            self.movement_anchor = Some(sample);
            return;
        };
        let elapsed = sample.tick_ms - anchor.tick_ms;
        if elapsed > self.config.max_sample_gap_ms {
            self.clear_motion();
            self.movement_anchor = Some(sample);
            return;
        }
        if elapsed < self.config.min_sample_interval_ms {
            return;
        }
        self.movement_anchor = Some(sample);
        self.statistics.movement_checks = self.statistics.movement_checks.saturating_add(1);
        let (origin, limit, violation) = if self.immobilized {
            (
                *self.immobilized_origin.get_or_insert(anchor.position),
                self.config.position_tolerance,
                Violation::ImmobileDisplacement,
            )
        } else {
            (
                anchor.position,
                self.config
                    .max_speed
                    .mul_add(elapsed as f64 / 1_000.0, self.config.position_tolerance),
                Violation::SpeedLimitExceeded,
            )
        };

        if distance(origin, sample.position) <= limit {
            self.movement_evidence.clear();
            return;
        }
        self.statistics.movement_anomalies = self.statistics.movement_anomalies.saturating_add(1);
        if self.movement_evidence.record(sample.tick_ms, self.config) {
            self.statistics.confirmed_movement_signals =
                self.statistics.confirmed_movement_signals.saturating_add(1);
            self.confirm(violation, sample.tick_ms, flags);
        }
    }

    fn confirm(&mut self, violation: Violation, tick_ms: u64, flags: &mut Vec<String>) {
        let increment = match violation {
            Violation::SpeedLimitExceeded | Violation::ImmobileDisplacement => {
                self.config.movement_risk
            }
            Violation::PositionOutOfBounds => self.config.bounds_risk,
        };
        self.risk = (self.risk + increment).min(100.0);
        self.peak_risk = self.peak_risk.max(self.risk);
        self.last_confirmed_signal = Some(ConfirmedSignal { violation, tick_ms });
        flags.push(violation.flag().into());
    }

    fn report(&self, flags: Vec<String>) -> Report {
        Report {
            risk: self.risk,
            flags,
        }
    }
}

fn distance(first: [f64; 3], second: [f64; 3]) -> f64 {
    let [x, y, z] = std::array::from_fn(|axis| first[axis] - second[axis]);
    x.hypot(y).hypot(z)
}

fn anomaly_rate(anomalies: u64, checks: u64) -> Option<f64> {
    if checks == 0 {
        None
    } else {
        Some(anomalies as f64 / checks as f64)
    }
}
