// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 18 supervisor tests: lifecycle state machine/property tests, restart
//! backoff/crash-loop cap, health, governors, and emergency stop ordering.
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::shadow_unrelated,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic supervisor lifecycle/backoff/emergency fixtures"
)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use net_supervisor::{
    BudgetGovernor, EmergencyStep, EmergencyStopHooks, GovernorVerdict, HealthAction, HealthConfig,
    HealthMonitor, HealthStatus, ResourceGovernor, ResourceSample, RestartDecision, RestartPolicy,
    RestartTracker, SupervisorError, WorkloadKind, WorkloadState, WorkloadStateMachine,
    WorkloadSupervisor, is_valid_transition,
};

#[test]
fn lifecycle_state_machine_transitions_and_property_test() {
    let mut machine = WorkloadStateMachine::new();
    assert_eq!(machine.state(), &WorkloadState::Stopped);
    assert!(machine.transition(WorkloadState::Ready).is_err());
    assert_eq!(machine.state(), &WorkloadState::Stopped);
    machine.transition(WorkloadState::Starting).unwrap();
    assert!(machine.transition(WorkloadState::Running).is_err());
    machine.transition(WorkloadState::Ready).unwrap();
    assert!(machine.reset().is_err());
    machine.transition(WorkloadState::Running).unwrap();
    machine
        .transition(WorkloadState::Draining {
            deadline_ms: 5_000,
            remaining_work: 12,
        })
        .unwrap();
    assert!(machine.transition(WorkloadState::Running).is_err());
    machine.transition(WorkloadState::Stopped).unwrap();
    assert_eq!(machine.state(), &WorkloadState::Stopped);

    let mut failed = WorkloadStateMachine::new();
    failed.transition(WorkloadState::Starting).unwrap();
    failed
        .transition(WorkloadState::Failed {
            cause: String::from("boom"),
        })
        .unwrap();
    assert!(failed.transition(WorkloadState::Running).is_err());
    assert!(failed.state().is_failed());
    failed.reset().unwrap();
    assert!(failed.state().is_stopped());
    failed.force_stop();
    assert!(failed.state().is_stopped());
    assert_eq!(WorkloadState::Stopped.name(), "stopped");
    assert_eq!(WorkloadState::Starting.name(), "starting");
    assert_eq!(WorkloadState::Ready.name(), "ready");
    assert_eq!(WorkloadState::Running.name(), "running");
    assert_eq!(
        WorkloadState::Draining {
            deadline_ms: 1,
            remaining_work: 2
        }
        .name(),
        "draining"
    );
    assert_eq!(
        WorkloadState::Failed {
            cause: String::new()
        }
        .name(),
        "failed"
    );

    // Property test: random transition attempts never enter invalid states.
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut machine = WorkloadStateMachine::new();
    for step in 0..2_000_u32 {
        state ^= state.wrapping_shl(13);
        state ^= state.wrapping_shr(7);
        state ^= state.wrapping_shl(17);
        let next = match state % 6 {
            0 => WorkloadState::Stopped,
            1 => WorkloadState::Starting,
            2 => WorkloadState::Ready,
            3 => WorkloadState::Running,
            4 => WorkloadState::Draining {
                deadline_ms: u64::from(step),
                remaining_work: state & 0xff,
            },
            _ => WorkloadState::Failed {
                cause: format!("failure-{step}"),
            },
        };
        let before = machine.state().clone();
        let allowed = is_valid_transition(&before, &next);
        let result = machine.transition(next.clone());
        if allowed {
            assert!(result.is_ok());
            assert_eq!(machine.state(), &next);
        } else {
            assert!(matches!(
                result,
                Err(SupervisorError::InvalidTransition { .. })
            ));
            assert_eq!(machine.state(), &before);
        }
    }
}

#[test]
fn restart_backoff_crash_loop_cap_window_and_stable_reset() {
    assert!(RestartPolicy::new(0, 100, 3, 1_000).is_err());
    assert!(RestartPolicy::new(100, 50, 3, 1_000).is_err());
    assert!(RestartPolicy::new(100, 100, 0, 1_000).is_err());
    assert!(RestartPolicy::new(100, 100, 1, 0).is_err());
    let policy = RestartPolicy::new(100, 1_000, 3, 10_000).unwrap();
    let mut tracker = RestartTracker::new(policy);
    assert_eq!(
        tracker.record_failure(0, String::from("crash-1")),
        RestartDecision::Restart {
            delay_ms: 100,
            attempt: 1,
            cause: String::from("crash-1"),
        }
    );
    assert_eq!(
        tracker.record_failure(10, String::from("crash-2")),
        RestartDecision::Restart {
            delay_ms: 200,
            attempt: 2,
            cause: String::from("crash-2"),
        }
    );
    assert_eq!(
        tracker.record_failure(20, String::from("crash-3")),
        RestartDecision::Restart {
            delay_ms: 400,
            attempt: 3,
            cause: String::from("crash-3"),
        }
    );
    assert_eq!(
        tracker.record_failure(30, String::from("crash-4")),
        RestartDecision::GiveUp {
            cause: String::from("crash-4"),
            failures: 4,
        }
    );
    assert!(tracker.is_capped());
    assert_eq!(tracker.total_restarts(), 3);
    assert_eq!(tracker.last_cause(), Some("crash-4"));
    assert_eq!(
        tracker.record_failure(40, String::from("crash-5")),
        RestartDecision::GiveUp {
            cause: String::from("crash-5"),
            failures: 4,
        }
    );
    assert_eq!(tracker.last_cause(), Some("crash-5"));
    tracker.record_stable();
    assert!(!tracker.is_capped());
    assert_eq!(
        tracker.record_failure(50, String::from("fresh")),
        RestartDecision::Restart {
            delay_ms: 100,
            attempt: 1,
            cause: String::from("fresh"),
        }
    );

    let cap_policy = RestartPolicy::new(250, 400, 5, 1_000).unwrap();
    let mut capped = RestartTracker::new(cap_policy);
    for attempt in 1..=5_u32 {
        match capped.record_failure(u64::from(attempt), format!("f{attempt}")) {
            RestartDecision::Restart {
                delay_ms,
                attempt: got,
                ..
            } => {
                assert_eq!(got, attempt);
                assert!(delay_ms <= 400);
            }
            RestartDecision::GiveUp { .. } => panic!("unexpected give up"),
            _ => panic!("unexpected decision"),
        }
    }
    let expected_delays = [250, 400, 400, 400, 400];
    let mut bounded = RestartTracker::new(RestartPolicy::new(250, 400, 5, 10_000).unwrap());
    for (index, expected) in expected_delays.iter().enumerate() {
        match bounded.record_failure(u64::try_from(index).unwrap(), format!("f{index}")) {
            RestartDecision::Restart { delay_ms, .. } => assert_eq!(delay_ms, *expected),
            RestartDecision::GiveUp { .. } => panic!("unexpected give up"),
            _ => panic!("unexpected decision"),
        }
    }

    let window_policy = RestartPolicy::new(100, 1_000, 2, 1_000).unwrap();
    let mut windowed = RestartTracker::new(window_policy);
    assert!(matches!(
        windowed.record_failure(0, String::from("a")),
        RestartDecision::Restart { attempt: 1, .. }
    ));
    assert!(matches!(
        windowed.record_failure(100, String::from("b")),
        RestartDecision::Restart { attempt: 2, .. }
    ));
    // Outside the crash window, old failures are pruned.
    assert!(matches!(
        windowed.record_failure(2_000, String::from("c")),
        RestartDecision::Restart { attempt: 1, .. }
    ));
}

#[test]
fn health_monitor_and_resource_governors() {
    let mut health = HealthMonitor::new(HealthConfig {
        failure_threshold: 3,
    });
    assert_eq!(health.record(HealthStatus::Healthy), HealthAction::Observe);
    assert_eq!(
        health.record(HealthStatus::Unhealthy(String::from("slow"))),
        HealthAction::Observe
    );
    assert_eq!(health.consecutive_failures(), 1);
    assert_eq!(
        health.record(HealthStatus::Unhealthy(String::from("stalled"))),
        HealthAction::Observe
    );
    assert_eq!(
        health.record(HealthStatus::Unhealthy(String::from("dead"))),
        HealthAction::RestartRequired(String::from("dead"))
    );
    assert_eq!(health.record(HealthStatus::Healthy), HealthAction::Observe);
    assert_eq!(health.consecutive_failures(), 0);

    let mut governor = BudgetGovernor::new(800, 1_000, 10_000).unwrap();
    assert_eq!(
        governor
            .check(
                "w",
                &ResourceSample {
                    cpu_permille: 100,
                    memory_bytes: 500,
                    fuel_used: 100,
                }
            )
            .unwrap(),
        GovernorVerdict::Allow
    );
    assert_eq!(
        governor
            .check(
                "w",
                &ResourceSample {
                    cpu_permille: 700,
                    memory_bytes: 500,
                    fuel_used: 100,
                }
            )
            .unwrap(),
        GovernorVerdict::Throttle
    );
    assert!(matches!(
        governor
            .check(
                "w",
                &ResourceSample {
                    cpu_permille: 801,
                    memory_bytes: 0,
                    fuel_used: 0,
                }
            )
            .unwrap(),
        GovernorVerdict::Terminate(_)
    ));
    assert!(matches!(
        governor
            .check(
                "w",
                &ResourceSample {
                    cpu_permille: 0,
                    memory_bytes: 1_001,
                    fuel_used: 0,
                }
            )
            .unwrap(),
        GovernorVerdict::Terminate(_)
    ));
    assert!(matches!(
        governor
            .check(
                "w",
                &ResourceSample {
                    cpu_permille: 0,
                    memory_bytes: 0,
                    fuel_used: 10_001,
                }
            )
            .unwrap(),
        GovernorVerdict::Terminate(_)
    ));
    assert!(BudgetGovernor::new(0, 1, 1).is_err());
    assert!(BudgetGovernor::new(1_001, 1, 1).is_err());
    assert!(BudgetGovernor::new(100, 0, 1).is_err());
    assert!(BudgetGovernor::new(100, 1, 0).is_err());
}

struct RecordingGovernor {
    samples: Vec<(String, ResourceSample)>,
    terminate: bool,
}

impl ResourceGovernor for RecordingGovernor {
    fn check(
        &mut self,
        workload_id: &str,
        sample: &ResourceSample,
    ) -> Result<GovernorVerdict, SupervisorError> {
        self.samples.push((String::from(workload_id), *sample));
        if self.terminate {
            Ok(GovernorVerdict::Terminate(String::from("mock limit")))
        } else {
            Ok(GovernorVerdict::Allow)
        }
    }
}

#[test]
fn supervisor_lifecycle_health_governor_and_emergency_stop_ordering() {
    let policy = RestartPolicy::new(100, 1_000, 3, 10_000).unwrap();
    let health = HealthConfig {
        failure_threshold: 2,
    };
    let mut supervisor = WorkloadSupervisor::new(
        policy,
        health,
        Box::new(RecordingGovernor {
            samples: Vec::new(),
            terminate: false,
        }),
    );
    assert_eq!(supervisor.restart_policy(), policy);
    assert!(
        supervisor
            .register_workload("", WorkloadKind::Transfer)
            .is_err()
    );
    supervisor
        .register_workload("transfer-1", WorkloadKind::Transfer)
        .unwrap();
    supervisor
        .register_workload("plugin-1", WorkloadKind::Plugin)
        .unwrap();
    assert!(matches!(
        supervisor.register_workload("transfer-1", WorkloadKind::Transfer),
        Err(SupervisorError::DuplicateWorkload(_))
    ));
    assert_eq!(
        supervisor.state("transfer-1"),
        Some(&WorkloadState::Stopped)
    );
    assert!(supervisor.mark_ready("transfer-1").is_err());
    supervisor.start("transfer-1").unwrap();
    supervisor.mark_ready("transfer-1").unwrap();
    supervisor.mark_running("transfer-1").unwrap();
    assert_eq!(
        supervisor.state("transfer-1"),
        Some(&WorkloadState::Running)
    );
    supervisor.begin_drain("transfer-1", 9_000, 42).unwrap();
    assert_eq!(
        supervisor.state("transfer-1"),
        Some(&WorkloadState::Draining {
            deadline_ms: 9_000,
            remaining_work: 42,
        })
    );
    supervisor.finish_drain("transfer-1").unwrap();
    assert_eq!(
        supervisor.state("transfer-1"),
        Some(&WorkloadState::Stopped)
    );

    supervisor.start("plugin-1").unwrap();
    supervisor.mark_ready("plugin-1").unwrap();
    supervisor.mark_running("plugin-1").unwrap();
    assert_eq!(
        supervisor.record_health("plugin-1", HealthStatus::Unhealthy(String::from("miss"))),
        Ok(HealthAction::Observe)
    );
    assert_eq!(
        supervisor.record_health("plugin-1", HealthStatus::Unhealthy(String::from("dead"))),
        Ok(HealthAction::RestartRequired(String::from("dead")))
    );
    assert!(matches!(
        supervisor.state("plugin-1"),
        Some(WorkloadState::Failed { cause }) if cause == "dead"
    ));
    // Fail from Failed is invalid; reset then fail cleanly.
    assert!(matches!(
        supervisor.fail("plugin-1", "restart-test", 1_000),
        Err(SupervisorError::InvalidTransition { .. })
    ));
    supervisor.reset("plugin-1").unwrap();
    supervisor.start("plugin-1").unwrap();
    let decision = supervisor.fail("plugin-1", "crash", 1_100).unwrap();
    assert!(matches!(decision, RestartDecision::Restart { .. }));
    supervisor.reset("plugin-1").unwrap();
    supervisor.record_stable("plugin-1").unwrap();
    assert_eq!(supervisor.workloads().len(), 2);
    assert!(supervisor.workloads().iter().any(|w| w.id == "plugin-1"));
    assert!(supervisor.start("missing").is_err());

    supervisor.start("plugin-1").unwrap();
    supervisor.mark_ready("plugin-1").unwrap();
    supervisor.mark_running("plugin-1").unwrap();
    let sample = ResourceSample {
        cpu_permille: 100,
        memory_bytes: 10,
        fuel_used: 5,
    };
    assert_eq!(
        supervisor.record_resources("plugin-1", sample, 2_000),
        Ok(GovernorVerdict::Allow)
    );
    assert!(matches!(
        supervisor.record_resources("missing", sample, 2_000),
        Err(SupervisorError::UnknownWorkload(_))
    ));

    // Emergency stop ordering and idempotency with a failing hook.
    let mut hooks = RecordingEmergencyHooks::new();
    let report = supervisor.emergency_stop(&mut hooks);
    assert!(report.executed);
    assert!(report.identity_preserved);
    assert!(report.ledger_preserved);
    assert_eq!(
        report.step_names(),
        vec![
            "abort_transfers",
            "teardown_tunnels",
            "unannounce",
            "restore_host_routing",
            "restore_resolver",
            "restore_firewall",
            "clear_transmit_queue",
        ]
    );
    assert_eq!(
        EmergencyStep::ordered()
            .iter()
            .map(|step| step.name())
            .collect::<Vec<_>>(),
        report.step_names()
    );
    assert_eq!(hooks.calls, report.step_names());
    assert!(report.steps.iter().any(|step| !step.ok));
    assert!(
        report
            .steps
            .iter()
            .any(|step| step.step == EmergencyStep::RestoreFirewall && !step.ok)
    );
    assert!(!report.all_ok());
    assert!(supervisor.is_emergency_stopped());
    for workload in supervisor.workloads() {
        assert_eq!(workload.state, WorkloadState::Stopped);
    }
    let call_count = hooks.calls.len();
    hooks.fail_firewall = false;
    let retry = supervisor.emergency_stop(&mut hooks);
    assert!(retry.executed);
    assert!(retry.all_ok());
    assert_eq!(hooks.calls.len(), call_count + 1);
    assert_eq!(hooks.calls.last(), Some(&"restore_firewall"));
    assert_eq!(retry.step_names(), report.step_names());
    assert!(retry.identity_preserved);
    assert!(retry.ledger_preserved);
    let completed_count = hooks.calls.len();
    let replay = supervisor.emergency_stop(&mut hooks);
    assert!(!replay.executed);
    assert_eq!(hooks.calls.len(), completed_count);
    assert_eq!(replay.step_names(), report.step_names());
    assert!(replay.identity_preserved);
    assert!(replay.ledger_preserved);
}

struct RecordingEmergencyHooks {
    calls: Vec<&'static str>,
    fail_firewall: bool,
}

impl RecordingEmergencyHooks {
    const fn new() -> Self {
        Self {
            calls: Vec::new(),
            fail_firewall: true,
        }
    }
}

impl EmergencyStopHooks for RecordingEmergencyHooks {
    fn abort_transfers(&mut self) -> Result<(), String> {
        self.calls.push("abort_transfers");
        Ok(())
    }

    fn teardown_tunnels(&mut self) -> Result<(), String> {
        self.calls.push("teardown_tunnels");
        Ok(())
    }

    fn unannounce(&mut self) -> Result<(), String> {
        self.calls.push("unannounce");
        Ok(())
    }

    fn restore_host_routing(&mut self) -> Result<(), String> {
        self.calls.push("restore_host_routing");
        Ok(())
    }

    fn restore_resolver(&mut self) -> Result<(), String> {
        self.calls.push("restore_resolver");
        Ok(())
    }

    fn restore_firewall(&mut self) -> Result<(), String> {
        self.calls.push("restore_firewall");
        if self.fail_firewall {
            Err(String::from("firewall restore failed"))
        } else {
            Ok(())
        }
    }

    fn clear_transmit_queue(&mut self) -> Result<(), String> {
        self.calls.push("clear_transmit_queue");
        Ok(())
    }
}
