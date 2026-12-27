//! Apply a review policy to advisory validator output.

use crate::Report;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use thiserror::Error;

const MAX_FLAGS: usize = 32;

/// An inclusive risk threshold and flags that independently trigger review.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RuleConfig {
    pub review_at: f64,
    pub priority_flags: Vec<String>,
}

impl Default for RuleConfig {
    fn default() -> Self {
        Self {
            review_at: 55.0,
            priority_flags: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum ReviewReason {
    RiskThreshold,
    PriorityFlag { flag: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RuleError {
    #[error("review_at must be in (0, 100]")]
    Threshold,
    #[error("risk must be in [0, 100]")]
    Risk,
    #[error("flags must be unique lowercase identifiers, at most 32 per list")]
    Flags,
}

/// A validated policy. A positive decision means an operator should review the report.
#[derive(Debug, Default, Clone)]
pub struct ReviewRules(RuleConfig);

impl ReviewRules {
    pub fn new(config: RuleConfig) -> Result<Self, RuleError> {
        if !(config.review_at > 0.0 && config.review_at <= 100.0) {
            return Err(RuleError::Threshold);
        }
        validate_flags(&config.priority_flags)?;
        Ok(Self(config))
    }

    pub fn evaluate(&self, report: &Report) -> Result<Option<ReviewReason>, RuleError> {
        validate_report(report)?;
        if let Some(flag) = self
            .0
            .priority_flags
            .iter()
            .find(|flag| report.flags.contains(flag))
        {
            return Ok(Some(ReviewReason::PriorityFlag { flag: flag.clone() }));
        }
        Ok((report.risk >= self.0.review_at).then_some(ReviewReason::RiskThreshold))
    }
}

pub(crate) fn validate_report(report: &Report) -> Result<(), RuleError> {
    if !(0.0..=100.0).contains(&report.risk) {
        return Err(RuleError::Risk);
    }
    validate_flags(&report.flags)
}

fn validate_flags(flags: &[String]) -> Result<(), RuleError> {
    if flags.len() > MAX_FLAGS {
        return Err(RuleError::Flags);
    }
    let mut seen = HashSet::with_capacity(flags.len());
    for flag in flags {
        let valid = (1..=64).contains(&flag.len())
            && flag.as_bytes()[0].is_ascii_lowercase()
            && flag
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
        if !valid || !seen.insert(flag) {
            return Err(RuleError::Flags);
        }
    }
    Ok(())
}
