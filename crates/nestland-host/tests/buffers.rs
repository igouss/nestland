use nestland_host::buffers::{
    BufferId, Consumer, Current, Decision, Fact, Input, Ledger, Request, apply, decide, evolve,
};

const A: BufferId = BufferId(1);
const B: BufferId = BufferId(2);
const C: BufferId = BufferId(3);

fn after(inputs: &[Input]) -> Ledger {
    inputs.iter().fold(Ledger::default(), |ledger: Ledger, input: &Input| {
        apply(ledger, input).0
    })
}

fn requests(ledger: Ledger, input: Input) -> Vec<Request> {
    apply(ledger, &input).1
}

#[test]
fn an_empty_ledger_holds_nothing() {
    assert_eq!(Ledger::default().current(), None);
}

#[test]
fn the_first_commit_becomes_current_and_sampled() {
    assert_eq!(
        after(&[Input::Committed(A)]).current(),
        Some(Current {
            id: A,
            consumer: Consumer::Sampling
        })
    );
}

#[test]
fn a_commit_never_releases_a_buffer_the_consumer_still_samples() {
    assert_eq!(
        requests(after(&[Input::Committed(A)]), Input::Committed(B)),
        Vec::<Request>::new()
    );
}

#[test]
fn a_superseded_sampled_buffer_drains() {
    assert_eq!(
        after(&[Input::Committed(A), Input::Committed(B)])
            .draining()
            .collect::<Vec<BufferId>>(),
        vec![A]
    );
}

#[test]
fn releasing_a_draining_buffer_returns_it_to_the_client() {
    assert_eq!(
        requests(
            after(&[Input::Committed(A), Input::Committed(B)]),
            Input::ConsumerReleased(A)
        ),
        vec![Request::ReleaseToClient(A)]
    );
}

#[test]
fn a_returned_buffer_is_no_longer_draining() {
    assert_eq!(
        after(&[Input::Committed(A), Input::Committed(B), Input::ConsumerReleased(A)])
            .draining()
            .count(),
        0
    );
}

#[test]
fn releasing_the_current_buffer_keeps_it_from_the_client() {
    assert_eq!(
        requests(after(&[Input::Committed(A)]), Input::ConsumerReleased(A)),
        Vec::<Request>::new()
    );
}

#[test]
fn releasing_the_current_buffer_marks_the_consumer_done() {
    assert_eq!(
        after(&[Input::Committed(A), Input::ConsumerReleased(A)]).current(),
        Some(Current {
            id: A,
            consumer: Consumer::Done
        })
    );
}

#[test]
fn superseding_a_buffer_the_consumer_is_done_with_returns_it() {
    assert_eq!(
        requests(
            after(&[Input::Committed(A), Input::ConsumerReleased(A)]),
            Input::Committed(B)
        ),
        vec![Request::ReleaseToClient(A)]
    );
}

#[test]
fn recommitting_the_current_buffer_releases_nothing() {
    assert_eq!(
        requests(
            after(&[Input::Committed(A), Input::ConsumerReleased(A)]),
            Input::Committed(A)
        ),
        Vec::<Request>::new()
    );
}

#[test]
fn recommitting_the_current_buffer_hands_it_to_the_consumer_again() {
    assert_eq!(
        after(&[Input::Committed(A), Input::ConsumerReleased(A), Input::Committed(A)]).current(),
        Some(Current {
            id: A,
            consumer: Consumer::Sampling
        })
    );
}

#[test]
fn many_superseded_buffers_drain_together() {
    assert_eq!(
        after(&[Input::Committed(A), Input::Committed(B), Input::Committed(C)])
            .draining()
            .collect::<Vec<BufferId>>(),
        vec![A, B]
    );
}

#[test]
fn a_draining_buffer_committed_again_becomes_current() {
    assert_eq!(
        after(&[Input::Committed(A), Input::Committed(B), Input::Committed(A)])
            .draining()
            .collect::<Vec<BufferId>>(),
        vec![B]
    );
}

#[test]
fn releasing_an_unknown_buffer_does_nothing() {
    assert_eq!(
        decide(&after(&[Input::Committed(A)]), &Input::ConsumerReleased(C)),
        Decision::default()
    );
}

#[test]
fn releasing_twice_does_nothing_the_second_time() {
    assert_eq!(
        decide(
            &after(&[Input::Committed(A), Input::ConsumerReleased(A)]),
            &Input::ConsumerReleased(A)
        ),
        Decision::default()
    );
}

#[test]
fn destroying_the_current_buffer_forgets_it() {
    assert_eq!(after(&[Input::Committed(A), Input::Destroyed(A)]).current(), None);
}

#[test]
fn destroying_a_draining_buffer_forgets_it_without_a_release() {
    assert_eq!(
        decide(
            &after(&[Input::Committed(A), Input::Committed(B)]),
            &Input::Destroyed(A)
        ),
        Decision {
            facts: vec![Fact::Forgotten(A)],
            requests: Vec::new()
        }
    );
}

#[test]
fn destroying_an_unknown_buffer_does_nothing() {
    assert_eq!(decide(&Ledger::default(), &Input::Destroyed(A)), Decision::default());
}

#[test]
fn consumer_done_for_another_buffer_leaves_the_current_one_sampled() {
    assert_eq!(
        evolve(after(&[Input::Committed(A)]), &Fact::ConsumerDone(B)).current(),
        Some(Current {
            id: A,
            consumer: Consumer::Sampling
        })
    );
}

#[test]
fn forgetting_another_buffer_keeps_the_current_one() {
    assert_eq!(
        evolve(after(&[Input::Committed(A)]), &Fact::Forgotten(B)).current(),
        Some(Current {
            id: A,
            consumer: Consumer::Sampling
        })
    );
}
