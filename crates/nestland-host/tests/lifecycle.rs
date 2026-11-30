use nestland_host::lifecycle::{
    Decision, EndReason, Exit, Fact, Input, LifecycleEvent, Request, State, apply, decide, evolve,
};

const EXIT: Exit = Exit::Signal(9);

fn ended(reason: EndReason) -> Decision {
    Decision {
        facts: vec![Fact::Ended(reason)],
        requests: vec![
            Request::TerminateProcesses,
            Request::RemoveScratch,
            Request::Announce(LifecycleEvent::Ended(reason)),
        ],
    }
}

#[test]
fn decide_starting_on_first_frame() {
    assert_eq!(
        decide(&State::Starting, &Input::FirstFrame),
        Decision {
            facts: vec![Fact::Started],
            requests: vec![Request::Announce(LifecycleEvent::Running)]
        }
    );
}

#[test]
fn decide_starting_on_start_deadline() {
    assert_eq!(
        decide(&State::Starting, &Input::StartDeadlinePassed),
        ended(EndReason::StartTimedOut)
    );
}

#[test]
fn decide_starting_on_stop() {
    assert_eq!(
        decide(&State::Starting, &Input::StopRequested),
        ended(EndReason::Stopped)
    );
}

#[test]
fn decide_starting_on_hyprland_exit() {
    assert_eq!(
        decide(&State::Starting, &Input::HyprlandExited(EXIT)),
        ended(EndReason::HyprlandExited(EXIT))
    );
}

#[test]
fn decide_running_on_first_frame() {
    assert_eq!(decide(&State::Running, &Input::FirstFrame), Decision::default());
}

#[test]
fn decide_running_on_start_deadline() {
    assert_eq!(
        decide(&State::Running, &Input::StartDeadlinePassed),
        Decision::default()
    );
}

#[test]
fn decide_running_on_stop() {
    assert_eq!(
        decide(&State::Running, &Input::StopRequested),
        ended(EndReason::Stopped)
    );
}

#[test]
fn decide_running_on_hyprland_exit() {
    assert_eq!(
        decide(&State::Running, &Input::HyprlandExited(EXIT)),
        ended(EndReason::HyprlandExited(EXIT))
    );
}

#[test]
fn decide_ended_on_first_frame() {
    assert_eq!(
        decide(&State::Ended(EndReason::Stopped), &Input::FirstFrame),
        Decision::default()
    );
}

#[test]
fn decide_ended_on_start_deadline() {
    assert_eq!(
        decide(&State::Ended(EndReason::Stopped), &Input::StartDeadlinePassed),
        Decision::default()
    );
}

#[test]
fn decide_ended_on_stop() {
    assert_eq!(
        decide(&State::Ended(EndReason::Stopped), &Input::StopRequested),
        Decision::default()
    );
}

#[test]
fn decide_ended_on_hyprland_exit() {
    assert_eq!(
        decide(&State::Ended(EndReason::Stopped), &Input::HyprlandExited(EXIT)),
        Decision::default()
    );
}

#[test]
fn evolve_starting_on_started() {
    assert_eq!(evolve(State::Starting, &Fact::Started), State::Running);
}

#[test]
fn evolve_starting_on_ended() {
    assert_eq!(
        evolve(State::Starting, &Fact::Ended(EndReason::StartTimedOut)),
        State::Ended(EndReason::StartTimedOut)
    );
}

#[test]
fn evolve_running_on_started() {
    assert_eq!(evolve(State::Running, &Fact::Started), State::Running);
}

#[test]
fn evolve_running_on_ended() {
    assert_eq!(
        evolve(State::Running, &Fact::Ended(EndReason::HyprlandExited(EXIT))),
        State::Ended(EndReason::HyprlandExited(EXIT))
    );
}

#[test]
fn evolve_ended_on_started() {
    assert_eq!(
        evolve(State::Ended(EndReason::Stopped), &Fact::Started),
        State::Ended(EndReason::Stopped)
    );
}

#[test]
fn evolve_ended_on_ended() {
    assert_eq!(
        evolve(State::Ended(EndReason::Stopped), &Fact::Ended(EndReason::StartTimedOut)),
        State::Ended(EndReason::Stopped)
    );
}

#[test]
fn apply_folds_the_decided_facts() {
    assert_eq!(
        apply(State::Starting, &Input::FirstFrame),
        (State::Running, vec![Request::Announce(LifecycleEvent::Running)])
    );
}

#[test]
fn apply_of_a_stop_ends_the_session() {
    assert_eq!(
        apply(State::Running, &Input::StopRequested).0,
        State::Ended(EndReason::Stopped)
    );
}
