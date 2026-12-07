//! The Android shell has no native clipboard provider.
use super::{Payload, Target};
use anyhow::Result;

#[derive(Default)]
pub(crate) struct Writer {}
impl Writer {
    pub fn submit(&mut self, payload: Payload) -> Result<()> {
        let Payload { target, text } = payload;
        drop(text);
        anyhow::bail!("{}: {}", target.label(), i18n::tr!(SystemActionUnavailable))
    }

    pub fn poll(&mut self) -> Option<(Target, Result<(), String>)> {
        None
    }

    pub fn shutdown(&mut self) {}
}
