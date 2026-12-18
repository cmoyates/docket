//! Infrastructure smoke tests: prove the integration-test and proptest wiring
//! works end to end. Replace with real tests once the host has behaviour.

use proptest::prelude::*;

#[test]
fn banner_is_reachable_from_the_public_api() {
    assert!(docket_desktop_host::banner().starts_with("docket-desktop-host "));
}

proptest! {
    #[test]
    fn prop_banner_is_stable_across_calls(_seed in any::<u64>()) {
        prop_assert_eq!(docket_desktop_host::banner(), docket_desktop_host::banner());
    }
}
