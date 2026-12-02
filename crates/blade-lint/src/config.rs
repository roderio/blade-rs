use std::collections::HashMap;
use std::str::FromStr;

use crate::Severity;
use crate::rules::{RULES, RuleInfo};

/// What a project wants for one rule, as written in `blade.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Error,
    Warning,
    Off,
}

impl FromStr for Level {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "error" => Ok(Self::Error),
            "warning" => Ok(Self::Warning),
            "off" => Ok(Self::Off),
            _ => Err(format!(
                "invalid level `{s}`: expected \"error\", \"warning\" or \"off\""
            )),
        }
    }
}

/// Which rules run, and at what severity. The default runs every rule at its
/// default severity.
#[derive(Debug, Clone, Default)]
pub struct Config {
    levels: HashMap<&'static str, Level>,
}

impl Config {
    /// Sets the level of one rule. Fails if no rule has that id.
    pub fn set(&mut self, rule: &str, level: Level) -> Result<(), String> {
        let id = RULES
            .iter()
            .map(|r| r.info.id)
            .find(|id| *id == rule)
            .ok_or_else(|| format!("unknown lint rule `{rule}`"))?;
        self.levels.insert(id, level);
        Ok(())
    }

    /// The severity `rule` reports with, or `None` if it's turned off.
    pub(crate) fn severity(&self, rule: &RuleInfo) -> Option<Severity> {
        match self.levels.get(rule.id) {
            None => Some(rule.default),
            Some(Level::Error) => Some(Severity::Error),
            Some(Level::Warning) => Some(Severity::Warning),
            Some(Level::Off) => None,
        }
    }
}
