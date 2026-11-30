use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BufferId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consumer {
    Sampling,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Current {
    pub id: BufferId,
    pub consumer: Consumer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Presentation {
    #[default]
    Idle,
    Deferred,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Ledger {
    current: Option<Current>,
    draining: BTreeSet<BufferId>,
    presentation: Presentation,
}

impl Ledger {
    #[must_use]
    pub fn current(&self) -> Option<Current> {
        self.current
    }

    pub fn draining(&self) -> impl Iterator<Item = BufferId> + '_ {
        self.draining.iter().copied()
    }

    #[must_use]
    pub fn presentation(&self) -> Presentation {
        self.presentation
    }

    fn drains_only(&self, id: BufferId) -> bool {
        self.draining.len() == 1 && self.draining.contains(&id)
    }

    fn holds(&self, id: BufferId) -> bool {
        self.current.is_some_and(|current: Current| current.id == id) || self.draining.contains(&id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Committed(BufferId),
    ConsumerReleased(BufferId),
    Destroyed(BufferId),
    Presented,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fact {
    BecameCurrent(BufferId),
    Superseded(BufferId),
    ConsumerDone(BufferId),
    ReturnedToClient(BufferId),
    Forgotten(BufferId),
    PresentationDeferred,
    DeferredPresentationAnswered,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    ReleaseToClient(BufferId),
    AnswerFrameCallbacks,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Decision {
    pub facts: Vec<Fact>,
    pub requests: Vec<Request>,
}

fn return_to_client(id: BufferId) -> Decision {
    Decision {
        facts: vec![Fact::ReturnedToClient(id)],
        requests: vec![Request::ReleaseToClient(id)],
    }
}

fn commit(ledger: &Ledger, id: BufferId) -> Decision {
    let mut decision: Decision = match ledger.current {
        Some(Current {
            id: previous,
            consumer: Consumer::Sampling,
        }) if previous != id => Decision {
            facts: vec![Fact::Superseded(previous)],
            requests: Vec::new(),
        },
        Some(Current {
            id: previous,
            consumer: Consumer::Done,
        }) if previous != id => return_to_client(previous),
        Some(_) | None => Decision::default(),
    };
    decision.facts.push(Fact::BecameCurrent(id));
    decision
}

fn answer_deferred_after(ledger: &Ledger, id: BufferId, mut decision: Decision) -> Decision {
    if ledger.presentation == Presentation::Deferred && ledger.drains_only(id) {
        decision.facts.push(Fact::DeferredPresentationAnswered);
        decision.requests.push(Request::AnswerFrameCallbacks);
    }
    decision
}

fn consumer_released(ledger: &Ledger, id: BufferId) -> Decision {
    match ledger.current {
        Some(Current {
            id: current,
            consumer: Consumer::Sampling,
        }) if current == id => Decision {
            facts: vec![Fact::ConsumerDone(id)],
            requests: Vec::new(),
        },
        Some(_) | None if ledger.draining.contains(&id) => answer_deferred_after(ledger, id, return_to_client(id)),
        Some(_) | None => Decision::default(),
    }
}

fn presented(ledger: &Ledger) -> Decision {
    if ledger.draining.is_empty() {
        Decision {
            facts: Vec::new(),
            requests: vec![Request::AnswerFrameCallbacks],
        }
    } else {
        Decision {
            facts: vec![Fact::PresentationDeferred],
            requests: Vec::new(),
        }
    }
}

#[must_use]
pub fn decide(ledger: &Ledger, input: &Input) -> Decision {
    match input {
        Input::Committed(id) => commit(ledger, *id),
        Input::ConsumerReleased(id) => consumer_released(ledger, *id),
        Input::Destroyed(id) if ledger.holds(*id) => answer_deferred_after(
            ledger,
            *id,
            Decision {
                facts: vec![Fact::Forgotten(*id)],
                requests: Vec::new(),
            },
        ),
        Input::Destroyed(_) => Decision::default(),
        Input::Presented => presented(ledger),
    }
}

fn forget(mut ledger: Ledger, id: BufferId) -> Ledger {
    ledger.current = ledger.current.filter(|current: &Current| current.id != id);
    ledger.draining.remove(&id);
    ledger
}

#[must_use]
pub fn evolve(ledger: Ledger, fact: &Fact) -> Ledger {
    match fact {
        Fact::BecameCurrent(id) => {
            let mut ledger: Ledger = forget(ledger, *id);
            ledger.current = Some(Current {
                id: *id,
                consumer: Consumer::Sampling,
            });
            ledger
        }
        Fact::Superseded(id) => {
            let mut ledger: Ledger = forget(ledger, *id);
            ledger.draining.insert(*id);
            ledger
        }
        Fact::ConsumerDone(id) => {
            let mut ledger: Ledger = ledger;
            ledger.current = ledger.current.map(|current: Current| {
                if current.id == *id {
                    Current {
                        id: *id,
                        consumer: Consumer::Done,
                    }
                } else {
                    current
                }
            });
            ledger
        }
        Fact::ReturnedToClient(id) | Fact::Forgotten(id) => forget(ledger, *id),
        Fact::PresentationDeferred => Ledger {
            presentation: Presentation::Deferred,
            ..ledger
        },
        Fact::DeferredPresentationAnswered => Ledger {
            presentation: Presentation::Idle,
            ..ledger
        },
    }
}

#[must_use]
pub fn apply(ledger: Ledger, input: &Input) -> (Ledger, Vec<Request>) {
    let decision: Decision = decide(&ledger, input);
    let ledger: Ledger = decision.facts.iter().fold(ledger, evolve);
    (ledger, decision.requests)
}
