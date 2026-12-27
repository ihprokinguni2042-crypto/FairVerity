# Server movement validation

Create one `fairverity::server::Validator` per player session. Route samples through the game server and stamp each `Event` with a monotonic server time in milliseconds. The validator uses the same units for all three axes. Pass server-owned game state to `observe_with_state` when the player is immobilized or has been relocated by the game.

```rust
use fairverity::{
    Event,
    server::{ArenaBounds, MovementState, Validator, ValidatorConfig},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut validator = Validator::new(ValidatorConfig {
        max_speed: 12.0,
        bounds: Some(ArenaBounds {
            min: [-50.0, -50.0, 0.0],
            max: [50.0, 50.0, 12.0],
        }),
        ..ValidatorConfig::default()
    })?;

    let first = Event { tick_ms: 100, x: 0.0, y: 0.0, z: 1.0 };
    let step = Event { tick_ms: 200, x: 0.5, ..first };
    let spawn = Event { tick_ms: 300, x: 35.0, ..first };
    validator.observe(first);
    let report = validator.observe(step);
    assert!(report.flags.is_empty());
    validator.observe_with_state(spawn, MovementState::Relocated);
    println!("{}", serde_json::to_string_pretty(&validator.admin_report())?);
    Ok(())
}
```

`Validator::default()` is ready for regular `observe(event)` calls with the settings below. `ValidatorConfig` can be loaded with Serde. Omitted fields use defaults. `Validator::new(config)` validates values before accepting observations.

| Setting | Default | Meaning |
| --- | ---: | --- |
| `max_speed` | `8.0` | Allowed world units per second in mobile state |
| `position_tolerance` | `0.15` | Extra world units allowed in movement, immobilized position and arena checks |
| `min_sample_interval_ms` | `30` | Minimum time between comparable movement samples and evidence counted toward confirmation |
| `max_sample_gap_ms` | `2000` | Largest elapsed interval over which the validator compares positions |
| `confirmation_samples` | `3` | Number of consecutive anomalous checks needed to increase risk |
| `confirmation_window_ms` | `1200` | Maximum time from first counted anomaly to confirmation |
| `movement_risk` | `20.0` | Risk added for confirmed speed or immobilized movement |
| `bounds_risk` | `25.0` | Risk added for a confirmed arena violation |
| `risk_half_life_ms` | `15000` | Elapsed server time over which prior risk drops by half |
| `review_threshold` | `55.0` | Starting risk for a human review recommendation |
| `bounds` | `None` | Optional inclusive minimum and maximum `[x, y, z]` arena corners |

## Observations and reports

- `Mobile` measures straight-line displacement against elapsed time times the speed limit plus the position allowance. The first usable sample establishes a movement baseline at the start of play and after any long gap.
- `Immobilized` measures displacement from the first usable sample in that state. This captures gradual movement away from a rooted position.
- `Relocated` supplies a fresh movement baseline for a server-approved spawn or teleport. Arena bounds still apply, and accumulated risk continues to decay.
- A clean check clears its rule's pending evidence. A confirmation adds risk once for that group of anomalies. Risk is capped at 100.

`Report.flags` describes the current observation. Confirmed violations emit `speed_limit_exceeded`, `immobile_displacement` or `position_out_of_bounds`. Telemetry conditions emit `invalid_position`, `duplicate_tick`, `out_of_order_tick` or `sample_gap`. Invalid coordinates and replayed timestamps leave the existing position and risk intact. A sample with a long gap decays the risk, resets pending evidence and can still be checked against arena bounds.

`admin_report()` returns a Serde-serializable snapshot with current and peak risk, the latest finite chronological tick, the latest confirmed signal, and cumulative statistics. Anomaly rates are fractions of evaluated checks and serialize as `null` before the corresponding check has run. Raw anomaly counts include every anomalous check. `review_recommended` signals that current risk meets the threshold for human review.

## Dependencies and scope

The crate requires Rust 1.89 or later. The validator uses the Rust standard library, Serde and the crate-level `Event` and `Report` types. The sample uses `serde_json` for administrator output. State stays in memory with constant storage per validator. Snapshots contain aggregate counts and signal metadata. Risk advances with observation timestamps.

The movement model covers world-space displacement, arena bounds and high-level game states. The host server handles collision, paths, movement abilities, session storage and connections. Supply timing, movement limits and tolerance that reflect actual gameplay and use a new validator for a new session or clock origin.

## Verify

```sh
cargo test --locked --test server_validation
cargo test --locked --doc
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
```

The server tests use synthetic observations to cover movement, confirmation windows, risk decay and caps, bad telemetry, game-state transitions, arena bounds and configuration serialization.
