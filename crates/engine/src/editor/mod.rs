//! Editor preferences follow Git resolution and preserve shell command semantics.
mod catalog;
#[cfg(not(target_os = "android"))]
mod launch;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(target_os = "android"))]
pub use launch::{Detected, Environment, Plan, detect, prepare};
#[cfg(not(target_os = "android"))]
pub mod terminal;
use anyhow::{Result, ensure};
pub use catalog::Known;
use serde::{Deserialize, Serialize};
#[cfg(not(target_os = "android"))]
use std::{ffi::OsStr, path::Path};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interface {
    Desktop,
    Terminal,
}
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Preference {
    #[default]
    Git,
    Known(Known),
    Command(Command),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command(String);
impl Command {
    pub fn parse(value: String) -> Result<Self> {
        ensure!(
            !value.trim().is_empty() && value.len() <= 4096 && !value.contains('\0'),
            i18n::tr!(ExternalEditorInvalid)
        );
        Ok(Self(value))
    }
    pub fn text(&self) -> &str {
        &self.0
    }
    #[cfg(not(target_os = "android"))]
    fn interface(&self) -> Interface {
        let Some(words) = shlex::split(&self.0) else {
            return Interface::Terminal;
        };
        if words
            .iter()
            .any(|word| matches!(word.as_str(), "-w" | "--wait"))
            || self
                .0
                .contains([';', '|', '&', '$', '`', '<', '>', '\n', '(', ')'])
        {
            return Interface::Terminal;
        }
        words
            .first()
            .and_then(|word| Path::new(word).file_name())
            .and_then(OsStr::to_str)
            .and_then(Known::executable)
            .map_or(Interface::Terminal, |known| known.spec().interface)
    }
}
impl Preference {
    pub fn value(&self) -> String {
        match self {
            Self::Git => "git".into(),
            Self::Known(known) => known.spec().token.into(),
            Self::Command(command) => command.0.clone(),
        }
    }
    pub fn label(&self) -> String {
        match self {
            Self::Git => i18n::tr!(ExternalEditorGit).into(),
            Self::Known(known) => known.spec().label.into(),
            Self::Command(command) => command.0.clone(),
        }
    }
}
impl TryFrom<String> for Preference {
    type Error = anyhow::Error;
    fn try_from(value: String) -> Result<Self> {
        if value == "git" {
            Ok(Self::Git)
        } else if let Some(known) = Known::named(&value) {
            Ok(Self::Known(known))
        } else {
            Ok(Self::Command(Command::parse(value)?))
        }
    }
}
impl From<Preference> for String {
    fn from(value: Preference) -> Self {
        value.value()
    }
}
