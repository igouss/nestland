#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EndReason {
    Closed,
    Stopped,
    StartTimedOut,
    HyprlandExitedWithCode(i32),
    HyprlandKilledBySignal(i32),
    StartFailed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Starting,
    Running,
    Ended(EndReason),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    SessionRunning,
    SessionEnded(EndReason),
    StartFailed(String),
    CloseRequested,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fact {
    Started,
    Ended(EndReason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    LaunchInitialClients,
    StopSession,
    Repaint,
    Quit,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Decision {
    pub facts: Vec<Fact>,
    pub requests: Vec<Request>,
}

#[must_use]
pub fn decide(phase: &Phase, input: &Input) -> Decision {
    match (phase, input) {
        (Phase::Starting, Input::SessionRunning) => Decision {
            facts: vec![Fact::Started],
            requests: vec![Request::LaunchInitialClients, Request::Repaint],
        },
        (Phase::Starting | Phase::Running, Input::SessionEnded(reason)) => Decision {
            facts: vec![Fact::Ended(reason.clone())],
            requests: vec![Request::Repaint],
        },
        (Phase::Starting, Input::StartFailed(detail)) => Decision {
            facts: vec![Fact::Ended(EndReason::StartFailed(detail.clone()))],
            requests: vec![Request::Repaint],
        },
        (Phase::Starting | Phase::Running, Input::CloseRequested) => Decision {
            facts: vec![Fact::Ended(EndReason::Closed)],
            requests: vec![Request::StopSession, Request::Quit],
        },
        (Phase::Ended(_), Input::CloseRequested) => Decision {
            facts: Vec::new(),
            requests: vec![Request::Quit],
        },
        (Phase::Running, Input::SessionRunning | Input::StartFailed(_))
        | (Phase::Ended(_), Input::SessionRunning | Input::SessionEnded(_) | Input::StartFailed(_)) => {
            Decision::default()
        }
    }
}

#[must_use]
pub fn evolve(phase: Phase, fact: &Fact) -> Phase {
    match (phase, fact) {
        (Phase::Ended(reason), Fact::Started | Fact::Ended(_)) => Phase::Ended(reason),
        (Phase::Starting | Phase::Running, Fact::Started) => Phase::Running,
        (Phase::Starting | Phase::Running, Fact::Ended(reason)) => Phase::Ended(reason.clone()),
    }
}

#[must_use]
pub fn apply(phase: Phase, input: &Input) -> (Phase, Vec<Request>) {
    let decision: Decision = decide(&phase, input);
    let phase: Phase = decision.facts.iter().fold(phase, evolve);
    (phase, decision.requests)
}
