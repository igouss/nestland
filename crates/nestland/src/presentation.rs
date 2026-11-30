#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen<Id> {
    Blank,
    Pending { next: Id, shown: Option<Id> },
    Shown { shown: Id },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input<Id> {
    Frame(Id),
    Painted(Id),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fact<Id> {
    Arrived(Id),
    Painted(Id),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request<Id> {
    Repaint,
    Present,
    ReleaseAfterGpu(Id),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision<Id> {
    pub facts: Vec<Fact<Id>>,
    pub requests: Vec<Request<Id>>,
}

fn release_after_gpu<Id: Copy + Eq>(previous: Option<Id>, painted: Id) -> Option<Request<Id>> {
    previous
        .filter(|previous: &Id| *previous != painted)
        .map(Request::ReleaseAfterGpu)
}

#[must_use]
pub fn decide<Id: Copy + Eq>(screen: &Screen<Id>, input: &Input<Id>) -> Decision<Id> {
    match (*screen, *input) {
        (Screen::Pending { next, shown }, Input::Frame(arrived)) => {
            let superseded: Option<Request<Id>> =
                (next != arrived && Some(next) != shown).then_some(Request::ReleaseAfterGpu(next));
            Decision {
                facts: vec![Fact::Arrived(arrived)],
                requests: superseded.into_iter().chain([Request::Repaint]).collect(),
            }
        }
        (Screen::Blank | Screen::Shown { .. }, Input::Frame(arrived)) => Decision {
            facts: vec![Fact::Arrived(arrived)],
            requests: vec![Request::Repaint],
        },
        (Screen::Pending { shown, .. }, Input::Painted(painted)) => Decision {
            facts: vec![Fact::Painted(painted)],
            requests: [Request::Present]
                .into_iter()
                .chain(release_after_gpu(shown, painted))
                .collect(),
        },
        (Screen::Blank | Screen::Shown { .. }, Input::Painted(_)) => Decision {
            facts: Vec::new(),
            requests: Vec::new(),
        },
    }
}

#[must_use]
pub fn evolve<Id: Copy + Eq>(screen: Screen<Id>, fact: &Fact<Id>) -> Screen<Id> {
    match (screen, *fact) {
        (Screen::Blank, Fact::Arrived(next)) => Screen::Pending { next, shown: None },
        (Screen::Pending { shown, .. }, Fact::Arrived(next)) => Screen::Pending { next, shown },
        (Screen::Shown { shown }, Fact::Arrived(next)) => Screen::Pending {
            next,
            shown: Some(shown),
        },
        (Screen::Pending { next, .. }, Fact::Painted(painted)) if next == painted => Screen::Shown { shown: painted },
        (Screen::Pending { next, .. }, Fact::Painted(painted)) => Screen::Pending {
            next,
            shown: Some(painted),
        },
        (Screen::Blank | Screen::Shown { .. }, Fact::Painted(painted)) => Screen::Shown { shown: painted },
    }
}

#[must_use]
pub fn apply<Id: Copy + Eq>(screen: Screen<Id>, input: &Input<Id>) -> (Screen<Id>, Vec<Request<Id>>) {
    let decision: Decision<Id> = decide(&screen, input);
    let screen: Screen<Id> = decision.facts.iter().fold(screen, evolve);
    (screen, decision.requests)
}

#[must_use]
pub fn to_paint<Id: Copy>(screen: &Screen<Id>) -> Option<Id> {
    match *screen {
        Screen::Blank => None,
        Screen::Pending { next, .. } => Some(next),
        Screen::Shown { shown } => Some(shown),
    }
}

#[must_use]
pub fn holds<Id: Copy + Eq>(screen: &Screen<Id>, id: Id) -> bool {
    match *screen {
        Screen::Blank => false,
        Screen::Pending { next, shown } => next == id || shown == Some(id),
        Screen::Shown { shown } => shown == id,
    }
}
