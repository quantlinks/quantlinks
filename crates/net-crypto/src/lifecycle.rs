//! Suite lifecycle states, deprecation overlap windows, and status reporting.

use crate::error::Error;
use crate::suite::{Suite, SuiteId, SuitePolicy, SuiteRegistry};

/// Default overlap window in months during which a deprecated suite is still accepted.
pub const OVERLAP_WINDOW_MONTHS: u32 = 24;

/// Lifecycle state of a registered suite.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuiteState {
    /// Preferred for new sessions.
    Active,
    /// Still accepted during the overlap window, but not preferred.
    Deprecated,
    /// Emergency-disabled; rejected for all sessions.
    Disabled,
    /// Removed from the registry behaviour; rejected for all sessions.
    Removed,
}

/// Status snapshot for one suite, suitable for `netctl crypto status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuiteStatus {
    /// Suite identifier.
    id: SuiteId,
    /// Suite name.
    name: &'static str,
    /// Current lifecycle state.
    state: SuiteState,
    /// Whether the suite is accepted at the evaluation month.
    accepted: bool,
    /// Month at which deprecation began.
    deprecated_at_month: Option<u64>,
    /// Overlap window in months.
    overlap_months: u32,
}

impl SuiteStatus {
    /// Returns the suite identifier.
    #[must_use]
    pub const fn id(&self) -> SuiteId {
        self.id
    }

    /// Returns the suite name.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Returns the lifecycle state.
    #[must_use]
    pub const fn state(&self) -> SuiteState {
        self.state
    }

    /// Returns whether the suite is accepted for a session at the current time.
    #[must_use]
    pub const fn accepted(&self) -> bool {
        self.accepted
    }

    /// Returns the month at which the suite was deprecated, if any.
    #[must_use]
    pub const fn deprecated_at_month(&self) -> Option<u64> {
        self.deprecated_at_month
    }

    /// Returns the configured overlap window in months.
    #[must_use]
    pub const fn overlap_months(&self) -> u32 {
        self.overlap_months
    }
}

/// One registry entry with its lifecycle metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SuiteEntry {
    /// Suite definition.
    pub(crate) suite: Suite,
    /// Current lifecycle state.
    pub(crate) state: SuiteState,
    /// Month at which deprecation began.
    pub(crate) deprecated_at_month: Option<u64>,
    /// Overlap window in months.
    pub(crate) overlap_months: u32,
}

impl SuiteEntry {
    /// Creates an active entry for a suite.
    pub(crate) const fn active(suite: Suite) -> Self {
        Self {
            suite,
            state: SuiteState::Active,
            deprecated_at_month: None,
            overlap_months: OVERLAP_WINDOW_MONTHS,
        }
    }

    /// Returns whether the entry is accepted at `now_month`.
    pub(crate) fn accepted_at(&self, now_month: u64) -> bool {
        match self.state {
            SuiteState::Active => true,
            SuiteState::Deprecated => self.deprecated_at_month.is_none_or(|start| {
                let end = start.saturating_add(u64::from(self.overlap_months));
                now_month <= end
            }),
            SuiteState::Disabled | SuiteState::Removed => false,
        }
    }

    /// Builds a status snapshot.
    pub(crate) fn status(&self, now_month: u64) -> SuiteStatus {
        SuiteStatus {
            id: self.suite.id(),
            name: self.suite.name(),
            state: self.state,
            accepted: self.accepted_at(now_month),
            deprecated_at_month: self.deprecated_at_month,
            overlap_months: self.overlap_months,
        }
    }
}

impl SuiteRegistry {
    /// Returns the lifecycle status of every registered suite at `now_month`.
    #[must_use]
    pub fn status(&self, now_month: u64) -> Vec<SuiteStatus> {
        self.entries
            .iter()
            .map(|entry| entry.status(now_month))
            .collect()
    }

    /// Returns the lifecycle state of a suite.
    #[must_use]
    pub fn state(&self, id: SuiteId) -> Option<SuiteState> {
        self.entries
            .iter()
            .find(|entry| entry.suite.id() == id)
            .map(|entry| entry.state)
    }

    /// Marks a suite deprecated as of `start_month`, using the default overlap window.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnsupportedSuite`] if the suite is not registered, or
    /// [`Error::InvalidSuitePolicy`] if the suite is not active.
    pub fn deprecate(&mut self, id: SuiteId, start_month: u64) -> Result<(), Error> {
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| entry.suite.id() == id)
            .ok_or_else(|| Error::UnsupportedSuite(id.get()))?;
        if entry.state != SuiteState::Active {
            return Err(Error::InvalidSuitePolicy(
                "only active suites can be deprecated",
            ));
        }
        entry.state = SuiteState::Deprecated;
        entry.deprecated_at_month = Some(start_month);
        entry.overlap_months = OVERLAP_WINDOW_MONTHS;
        Ok(())
    }

    /// Sets a custom overlap window in months for a suite.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnsupportedSuite`] if the suite is not registered.
    pub fn set_overlap_window(&mut self, id: SuiteId, months: u32) -> Result<(), Error> {
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| entry.suite.id() == id)
            .ok_or_else(|| Error::UnsupportedSuite(id.get()))?;
        entry.overlap_months = months;
        Ok(())
    }

    /// Emergency-disables a suite so it is rejected for all sessions.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnsupportedSuite`] if the suite is not registered.
    pub fn disable(&mut self, id: SuiteId) -> Result<(), Error> {
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| entry.suite.id() == id)
            .ok_or_else(|| Error::UnsupportedSuite(id.get()))?;
        entry.state = SuiteState::Disabled;
        Ok(())
    }

    /// Marks a suite removed; it is rejected for all sessions.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnsupportedSuite`] if the suite is not registered.
    pub fn remove(&mut self, id: SuiteId) -> Result<(), Error> {
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| entry.suite.id() == id)
            .ok_or_else(|| Error::UnsupportedSuite(id.get()))?;
        entry.state = SuiteState::Removed;
        Ok(())
    }

    /// Re-activates a deprecated or disabled suite (for example after an emergency is cleared).
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnsupportedSuite`] if the suite is not registered, or
    /// [`Error::InvalidSuitePolicy`] if the suite was removed.
    pub fn activate(&mut self, id: SuiteId) -> Result<(), Error> {
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| entry.suite.id() == id)
            .ok_or_else(|| Error::UnsupportedSuite(id.get()))?;
        if entry.state == SuiteState::Removed {
            return Err(Error::InvalidSuitePolicy(
                "removed suites cannot be reactivated",
            ));
        }
        entry.state = SuiteState::Active;
        entry.deprecated_at_month = None;
        Ok(())
    }

    /// Selects the highest mutually supported suite allowed by `policy` at `now_month`.
    ///
    /// Active suites are preferred; deprecated suites are accepted only inside
    /// their overlap window; disabled and removed suites are rejected.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoCommonSuite`] if no offered suite is registered,
    /// allowed by policy, and accepted at `now_month`.
    pub fn select_at(
        &self,
        offered: &[SuiteId],
        policy: &SuitePolicy,
        now_month: u64,
    ) -> Result<&Suite, Error> {
        let selected = offered
            .iter()
            .copied()
            .filter(|id| policy.allows(*id))
            .filter_map(|id| {
                self.entries
                    .iter()
                    .find(|entry| entry.suite.id() == id && entry.accepted_at(now_month))
                    .map(|entry| &entry.suite)
            })
            .max_by_key(|suite| suite.id());
        selected.ok_or(Error::NoCommonSuite)
    }
}
