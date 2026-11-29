//! The stop of every VM at the application exit (EAC-FR-ABHG).

use std::sync::atomic::AtomicBool;

use super::super::stops::claim_exit_stop;

// EAC-FR-ABHG: the exit stop runs at most once per process. The first exit
// path claims it, and every later call does nothing.
#[test]
fn the_exit_stop_is_claimed_once() {
    let flag = AtomicBool::new(false);
    assert!(claim_exit_stop(&flag), "the first exit path stops the VMs");
    assert!(!claim_exit_stop(&flag), "the second exit path does nothing");
    assert!(!claim_exit_stop(&flag));
}
