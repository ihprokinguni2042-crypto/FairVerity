use fairverity::Event;
use fairverity::server::{ArenaBounds, MovementState, Validator, ValidatorConfig, Violation};

fn position(tick_ms: u64, x: f64, y: f64, z: f64) -> Event {
    Event { tick_ms, x, y, z }
}

fn event(tick_ms: u64, x: f64) -> Event {
    position(tick_ms, x, 0.0, 0.0)
}

#[test]
fn measures_three_dimensional_motion_at_a_variable_cadence() {
    let mut validator = Validator::default();

    for sample in [
        position(0, 0.0, 0.0, 0.0),
        position(20, 0.12, 0.04, 0.03),
        position(60, 0.40, 0.15, 0.05),
        position(150, 0.85, 0.34, 0.18),
    ] {
        let report = validator.observe(sample);
        assert_eq!(report.risk, 0.0);
        assert!(report.flags.is_empty());
    }

    let diagonal = validator.observe(position(250, 1.45, 0.94, 0.78));
    assert_eq!(diagonal.risk, 0.0);
    assert!(diagonal.flags.is_empty());

    let admin = validator.admin_report();
    assert_eq!(admin.last_tick_ms, Some(250));
    assert_eq!(admin.statistics.movement_checks, 3);
    assert_eq!(admin.statistics.movement_anomalies, 1);
    assert_eq!(admin.movement_anomaly_rate, Some(1.0 / 3.0));
    assert_eq!(admin.bounds_anomaly_rate, None);
    assert!(!admin.review_recommended);
}

#[test]
fn an_isolated_or_expired_anomaly_does_not_count_toward_confirmation() {
    let mut validator = Validator::new(ValidatorConfig {
        confirmation_window_ms: 200,
        ..ValidatorConfig::default()
    })
    .unwrap();

    for sample in [
        event(0, 0.0),
        event(100, 2.0),
        event(200, 2.0),
        event(300, 4.0),
        event(600, 7.0),
        event(700, 9.0),
    ] {
        let report = validator.observe(sample);
        assert_eq!(report.risk, 0.0);
        assert!(report.flags.is_empty());
    }

    let report = validator.observe(event(800, 11.0));
    assert_eq!(report.risk, 20.0);
    assert_eq!(report.flags, ["speed_limit_exceeded"]);

    let admin = validator.admin_report();
    assert_eq!(admin.statistics.movement_checks, 6);
    assert_eq!(admin.statistics.movement_anomalies, 5);
    assert_eq!(admin.statistics.confirmed_movement_signals, 1);
    assert_eq!(admin.movement_anomaly_rate, Some(5.0 / 6.0));
    let signal = admin.last_confirmed_signal.unwrap();
    assert_eq!(signal.tick_ms, 800);
    assert_eq!(signal.violation, Violation::SpeedLimitExceeded);
}

#[test]
fn scores_streaks_with_a_cap_and_decays_by_elapsed_server_time() {
    let mut validator = Validator::new(ValidatorConfig {
        confirmation_samples: 1,
        movement_risk: 75.0,
        risk_half_life_ms: 1_000,
        review_threshold: 70.0,
        ..ValidatorConfig::default()
    })
    .unwrap();

    validator.observe(event(0, 0.0));
    assert_eq!(validator.observe(event(100, 3.0)).risk, 75.0);
    assert!(validator.admin_report().review_recommended);
    assert_eq!(validator.observe(event(200, 6.0)).risk, 100.0);

    let recovered = validator.observe(event(1_200, 6.0));
    assert_eq!(recovered.risk, 50.0);
    assert!(recovered.flags.is_empty());
    assert!(!validator.admin_report().review_recommended);

    let after_gap = validator.observe(event(4_200, 100.0));
    assert_eq!(after_gap.risk, 6.25);
    assert_eq!(after_gap.flags, ["sample_gap"]);
    assert!(validator.observe(event(4_300, 100.1)).flags.is_empty());
    let admin = validator.admin_report();
    assert_eq!(admin.peak_risk, 100.0);
    assert_eq!(admin.statistics.sample_gaps, 1);
    assert_eq!(admin.statistics.movement_checks, 4);
    assert_eq!(admin.statistics.confirmed_movement_signals, 2);
}

#[test]
fn bad_telemetry_keeps_a_valid_motion_baseline() {
    let mut validator = Validator::default();
    validator.observe(event(100, 0.0));

    for (invalid_sample, flag) in [
        (event(u64::MAX, f64::NAN), "invalid_position"),
        (position(150, 0.0, f64::INFINITY, 0.0), "invalid_position"),
        (event(100, 1.0e100), "duplicate_tick"),
        (event(90, -1.0e100), "out_of_order_tick"),
    ] {
        let report = validator.observe(invalid_sample);
        assert_eq!(report.risk, 0.0);
        assert_eq!(report.flags, [flag]);
        assert_eq!(validator.admin_report().last_tick_ms, Some(100));
    }

    let good = validator.observe(event(200, 0.8));
    assert_eq!(good.risk, 0.0);
    assert!(good.flags.is_empty());
    let statistics = validator.admin_report().statistics;
    assert_eq!(statistics.observations, 6);
    assert_eq!(statistics.invalid_positions, 2);
    assert_eq!(statistics.duplicate_ticks, 1);
    assert_eq!(statistics.stale_ticks, 1);
    assert_eq!(statistics.movement_checks, 1);
    assert_eq!(statistics.movement_anomalies, 0);
}

#[test]
fn anchors_immobilized_players_and_allows_trusted_relocation() {
    let mut validator = Validator::default();
    validator.observe(event(0, 0.0));

    for sample in [
        event(100, 1.0),
        event(200, 1.1),
        event(300, 1.2),
        event(400, 1.3),
    ] {
        let report = validator.observe_with_state(sample, MovementState::Immobilized);
        assert_eq!(report.risk, 0.0);
        assert!(report.flags.is_empty());
    }

    let dislodged = validator.observe_with_state(event(500, 1.4), MovementState::Immobilized);
    assert_eq!(dislodged.risk, 20.0);
    assert_eq!(dislodged.flags, ["immobile_displacement"]);

    let relocated = validator.observe_with_state(event(600, 100.0), MovementState::Relocated);
    assert!(relocated.flags.is_empty());
    assert!(relocated.risk > 0.0);
    assert!(validator.observe(event(700, 100.5)).flags.is_empty());
    let admin = validator.admin_report();
    assert_eq!(admin.statistics.trusted_relocations, 1);
    assert_eq!(admin.statistics.movement_anomalies, 3);
    assert_eq!(
        admin.last_confirmed_signal.unwrap().violation,
        Violation::ImmobileDisplacement,
    );
}

#[test]
fn bounds_use_tolerance_and_require_independently_spaced_samples() {
    let mut validator = Validator::new(ValidatorConfig {
        bounds: Some(ArenaBounds {
            min: [-1.0; 3],
            max: [1.0; 3],
        }),
        ..ValidatorConfig::default()
    })
    .unwrap();

    for sample in [
        event(0, 1.1),
        event(1, 2.0),
        event(5, 2.0),
        event(10, 2.0),
        event(40, 2.0),
    ] {
        let report = validator.observe(sample);
        assert!(report.flags.is_empty());
        assert_eq!(report.risk, 0.0);
    }
    let outside = validator.observe(event(70, 2.0));
    assert_eq!(outside.risk, 25.0);
    assert_eq!(outside.flags, ["position_out_of_bounds"]);

    validator.observe_with_state(event(100, 0.0), MovementState::Relocated);
    validator.observe_with_state(event(130, 2.0), MovementState::Relocated);
    validator.observe(event(160, 0.0));
    let admin = validator.admin_report();
    assert_eq!(admin.statistics.trusted_relocations, 1);
    assert_eq!(admin.statistics.bounds_checks, 9);
    assert_eq!(admin.statistics.bounds_anomalies, 6);
    assert_eq!(admin.statistics.confirmed_bounds_signals, 1);
    assert_eq!(admin.statistics.movement_checks, 1);
    assert_eq!(admin.statistics.movement_anomalies, 0);
    assert_eq!(admin.bounds_anomaly_rate, Some(6.0 / 9.0));
    assert_eq!(
        admin.last_confirmed_signal.unwrap().violation,
        Violation::PositionOutOfBounds,
    );
}

#[test]
fn long_gap_restarts_pending_bounds_evidence() {
    let mut validator = Validator::new(ValidatorConfig {
        max_sample_gap_ms: 200,
        bounds: Some(ArenaBounds {
            min: [-1.0; 3],
            max: [1.0; 3],
        }),
        ..ValidatorConfig::default()
    })
    .unwrap();

    validator.observe(event(0, 0.0));
    validator.observe(event(100, 2.0));
    validator.observe(event(200, 2.0));

    let gap = validator.observe(event(600, 2.0));
    assert_eq!(gap.flags, ["sample_gap"]);
    assert_eq!(gap.risk, 0.0);
    assert_eq!(validator.observe(event(700, 2.0)).risk, 0.0);
    let confirmed = validator.observe(event(800, 2.0));
    assert_eq!(confirmed.flags, ["position_out_of_bounds"]);
    assert_eq!(confirmed.risk, 25.0);
    assert_eq!(validator.admin_report().statistics.bounds_anomalies, 5);
}

#[test]
fn extreme_finite_coordinates_and_ticks_still_return_finite_risk() {
    let mut validator = Validator::new(ValidatorConfig {
        confirmation_samples: 1,
        ..ValidatorConfig::default()
    })
    .unwrap();
    validator.observe(position(u64::MAX - 100, f64::MAX, 0.0, 0.0));
    let report = validator.observe(position(u64::MAX, -f64::MAX, 0.0, 0.0));
    assert_eq!(report.risk, 20.0);
    assert_eq!(report.flags, ["speed_limit_exceeded"]);
}

#[test]
fn configuration_rejects_invalid_values() {
    let defaults = ValidatorConfig::default();
    for config in [
        ValidatorConfig {
            max_speed: -1.0,
            ..defaults
        },
        ValidatorConfig {
            max_speed: f64::MAX,
            ..defaults
        },
        ValidatorConfig {
            position_tolerance: f64::INFINITY,
            ..defaults
        },
        ValidatorConfig {
            min_sample_interval_ms: 0,
            ..defaults
        },
        ValidatorConfig {
            max_sample_gap_ms: 1,
            ..defaults
        },
        ValidatorConfig {
            confirmation_samples: 0,
            ..defaults
        },
        ValidatorConfig {
            confirmation_window_ms: 1,
            ..defaults
        },
        ValidatorConfig {
            movement_risk: f64::NAN,
            ..defaults
        },
        ValidatorConfig {
            bounds_risk: 101.0,
            ..defaults
        },
        ValidatorConfig {
            risk_half_life_ms: 0,
            ..defaults
        },
        ValidatorConfig {
            review_threshold: 0.0,
            ..defaults
        },
        ValidatorConfig {
            bounds: Some(ArenaBounds {
                min: [10.0, 0.0, 0.0],
                max: [1.0, 100.0, 100.0],
            }),
            ..defaults
        },
    ] {
        assert!(Validator::new(config).is_err(), "{config:?}");
    }
}

#[test]
fn admin_report_and_partial_configuration_support_json() {
    let config = serde_json::from_str::<ValidatorConfig>(r#"{"max_speed":4.5}"#).unwrap();
    assert_eq!(config.max_speed, 4.5);
    assert_eq!(config.confirmation_samples, 3);
    assert!(serde_json::from_str::<ValidatorConfig>(r#"{"max_speeed":4.5}"#).is_err());

    let validator = Validator::new(config).unwrap();
    let report = serde_json::to_value(validator.admin_report()).unwrap();
    assert_eq!(report["risk"], 0.0);
    assert_eq!(report["statistics"]["observations"], 0);
    assert!(report["last_confirmed_signal"].is_null());
    assert!(report["last_tick_ms"].is_null());
    assert!(report["movement_anomaly_rate"].is_null());
    assert!(report["bounds_anomaly_rate"].is_null());
}
