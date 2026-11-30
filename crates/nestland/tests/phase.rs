use nestland::phase::{self, Decision, EndReason, Fact, Input, Phase, Request};

fn exited() -> EndReason {
    EndReason::HyprlandExitedWithCode(1)
}

#[test]
fn starting_and_running_launch_the_initial_clients() {
    assert_eq!(
        phase::decide(&Phase::Starting, &Input::SessionRunning),
        Decision {
            facts: vec![Fact::Started],
            requests: vec![Request::LaunchInitialClients, Request::Repaint],
        }
    );
}

#[test]
fn running_again_changes_nothing() {
    assert_eq!(
        phase::decide(&Phase::Running, &Input::SessionRunning),
        Decision::default()
    );
}

#[test]
fn a_starting_session_that_ends_shows_why() {
    assert_eq!(
        phase::decide(&Phase::Starting, &Input::SessionEnded(exited())),
        Decision {
            facts: vec![Fact::Ended(exited())],
            requests: vec![Request::Repaint],
        }
    );
}

#[test]
fn a_running_session_that_ends_shows_why() {
    assert_eq!(
        phase::decide(&Phase::Running, &Input::SessionEnded(EndReason::Stopped)),
        Decision {
            facts: vec![Fact::Ended(EndReason::Stopped)],
            requests: vec![Request::Repaint],
        }
    );
}

#[test]
fn a_failed_start_ends_with_its_detail() {
    assert_eq!(
        phase::decide(&Phase::Starting, &Input::StartFailed("no gpu".into())),
        Decision {
            facts: vec![Fact::Ended(EndReason::StartFailed("no gpu".into()))],
            requests: vec![Request::Repaint],
        }
    );
}

#[test]
fn a_late_start_failure_while_running_is_ignored() {
    assert_eq!(
        phase::decide(&Phase::Running, &Input::StartFailed("late".into())),
        Decision::default()
    );
}

#[test]
fn closing_while_starting_stops_the_session_and_quits() {
    assert_eq!(
        phase::decide(&Phase::Starting, &Input::CloseRequested),
        Decision {
            facts: vec![Fact::Ended(EndReason::Closed)],
            requests: vec![Request::StopSession, Request::Quit],
        }
    );
}

#[test]
fn closing_while_running_stops_the_session_and_quits() {
    assert_eq!(
        phase::decide(&Phase::Running, &Input::CloseRequested),
        Decision {
            facts: vec![Fact::Ended(EndReason::Closed)],
            requests: vec![Request::StopSession, Request::Quit],
        }
    );
}

#[test]
fn closing_after_the_end_only_quits() {
    assert_eq!(
        phase::decide(&Phase::Ended(exited()), &Input::CloseRequested),
        Decision {
            facts: Vec::new(),
            requests: vec![Request::Quit],
        }
    );
}

#[test]
fn after_the_end_running_is_ignored() {
    assert_eq!(
        phase::decide(&Phase::Ended(exited()), &Input::SessionRunning),
        Decision::default()
    );
}

#[test]
fn after_the_end_a_second_end_is_ignored() {
    assert_eq!(
        phase::decide(&Phase::Ended(exited()), &Input::SessionEnded(EndReason::Stopped)),
        Decision::default()
    );
}

#[test]
fn after_the_end_a_start_failure_is_ignored() {
    assert_eq!(
        phase::decide(&Phase::Ended(exited()), &Input::StartFailed("x".into())),
        Decision::default()
    );
}

#[test]
fn started_moves_starting_to_running() {
    assert_eq!(phase::evolve(Phase::Starting, &Fact::Started), Phase::Running);
}

#[test]
fn started_keeps_running() {
    assert_eq!(phase::evolve(Phase::Running, &Fact::Started), Phase::Running);
}

#[test]
fn ended_moves_starting_to_ended() {
    assert_eq!(
        phase::evolve(Phase::Starting, &Fact::Ended(exited())),
        Phase::Ended(exited())
    );
}

#[test]
fn ended_moves_running_to_ended() {
    assert_eq!(
        phase::evolve(Phase::Running, &Fact::Ended(EndReason::Closed)),
        Phase::Ended(EndReason::Closed)
    );
}

#[test]
fn the_first_end_reason_stays() {
    assert_eq!(
        phase::evolve(Phase::Ended(exited()), &Fact::Ended(EndReason::Closed)),
        Phase::Ended(exited())
    );
}

#[test]
fn started_after_the_end_stays_ended() {
    assert_eq!(
        phase::evolve(Phase::Ended(exited()), &Fact::Started),
        Phase::Ended(exited())
    );
}

#[test]
fn apply_folds_the_facts_into_the_phase() {
    assert_eq!(
        phase::apply(Phase::Running, &Input::CloseRequested),
        (
            Phase::Ended(EndReason::Closed),
            vec![Request::StopSession, Request::Quit]
        )
    );
}
