//! The permissions Hwyl needs, and what macOS says about them.

use platform::permissions::Accessibility;

/// A permission Hyper and snapping can't work without.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    Accessibility,
    /// Not allowed for all apps. Perhaps for some: macOS doesn't say.
    AccessibilityForAll,
    InputMonitoring,
}

/// What macOS says about the permissions right now. Can't be copied, and Hyper
/// uses it up: a tap can't start or stay on one kept from before.
pub struct Reading(Vec<Permission>);

impl Reading {
    /// Which permissions Hwyl needs, in the order to ask for them.
    pub fn of(accessibility: Accessibility, input_monitoring: bool) -> Self {
        let accessibility = match accessibility {
            Accessibility::Off => Some(Permission::Accessibility),
            Accessibility::Partial => Some(Permission::AccessibilityForAll),
            Accessibility::AllApps => None,
        };
        let input_monitoring = (!input_monitoring).then_some(Permission::InputMonitoring);
        Self(accessibility.into_iter().chain(input_monitoring).collect())
    }

    pub fn missing(&self) -> &[Permission] {
        &self.0
    }

    #[cfg(test)]
    pub fn fake(missing: &[Permission]) -> Self {
        Self(missing.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_lists_accessibility_first_and_partial_apart() {
        use Permission::{AccessibilityForAll, InputMonitoring};
        let missing = |accessibility, input| Reading::of(accessibility, input).missing().to_vec();
        assert_eq!(missing(Accessibility::AllApps, true), []);
        assert_eq!(missing(Accessibility::AllApps, false), [InputMonitoring]);
        assert_eq!(
            missing(Accessibility::Off, true),
            [Permission::Accessibility]
        );
        assert_eq!(
            missing(Accessibility::Off, false),
            [Permission::Accessibility, InputMonitoring]
        );
        assert_eq!(missing(Accessibility::Partial, true), [AccessibilityForAll]);
        assert_eq!(
            missing(Accessibility::Partial, false),
            [AccessibilityForAll, InputMonitoring]
        );
    }
}
