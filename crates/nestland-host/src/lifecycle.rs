#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    Code(i32),
    Signal(i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndReason {
    Stopped,
    StartTimedOut,
    HyprlandExited(Exit),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Starting,
    Running,
    Ended(EndReason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    FirstFrame,
    StartDeadlinePassed,
    StopRequested,
    HyprlandExited(Exit),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fact {
    Started,
    Ended(EndReason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LifecycleEvent {
    Running,
    Ended(EndReason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    TerminateProcesses,
    RemoveScratch,
    Announce(LifecycleEvent),
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Decision {
    pub facts: Vec<Fact>,
    pub requests: Vec<Request>,
}

fn end(reason: EndReason) -> Decision {
    Decision {
        facts: vec![Fact::Ended(reason)],
        requests: vec![
            Request::TerminateProcesses,
            Request::RemoveScratch,
            Request::Announce(LifecycleEvent::Ended(reason)),
        ],
    }
}

#[must_use]
pub fn decide(state: &State, input: &Input) -> Decision {
    match (state, input) {
        (State::Starting, Input::FirstFrame) => Decision {
            facts: vec![Fact::Started],
            requests: vec![Request::Announce(LifecycleEvent::Running)],
        },
        (State::Starting, Input::StartDeadlinePassed) => end(EndReason::StartTimedOut),
        (State::Starting | State::Running, Input::StopRequested) => end(EndReason::Stopped),
        (State::Starting | State::Running, Input::HyprlandExited(exit)) => end(EndReason::HyprlandExited(*exit)),
        (State::Running, Input::FirstFrame | Input::StartDeadlinePassed)
        | (
            State::Ended(_),
            Input::FirstFrame | Input::StartDeadlinePassed | Input::StopRequested | Input::HyprlandExited(_),
        ) => Decision::default(),
    }
}

#[must_use]
pub fn apply(state: State, input: &Input) -> (State, Vec<Request>) {
    let decision: Decision = decide(&state, input);
    let state: State = decision.facts.iter().fold(state, evolve);
    (state, decision.requests)
}

#[must_use]
pub fn evolve(state: State, fact: &Fact) -> State {
    match (state, fact) {
        (State::Ended(reason), Fact::Started | Fact::Ended(_)) => State::Ended(reason),
        (State::Starting | State::Running, Fact::Started) => State::Running,
        (State::Starting | State::Running, Fact::Ended(reason)) => State::Ended(*reason),
    }
}
