use nestland_host::buffers::{
    BufferId, Consumer, Current, Decision, Fact, Input, Ledger, Presentation, Request, apply, decide, evolve,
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

#[test]
fn presenting_with_nothing_draining_answers_frame_callbacks() {
    assert_eq!(
        requests(after(&[Input::Committed(A)]), Input::Presented),
        vec![Request::AnswerFrameCallbacks]
    );
}

#[test]
fn presenting_with_nothing_committed_answers_frame_callbacks() {
    assert_eq!(
        requests(Ledger::default(), Input::Presented),
        vec![Request::AnswerFrameCallbacks]
    );
}

#[test]
fn presenting_while_a_superseded_buffer_is_held_answers_nothing() {
    assert_eq!(
        requests(after(&[Input::Committed(A), Input::Committed(B)]), Input::Presented),
        Vec::<Request>::new()
    );
}

#[test]
fn presenting_while_a_superseded_buffer_is_held_defers_the_presentation() {
    assert_eq!(
        after(&[Input::Committed(A), Input::Committed(B), Input::Presented]).presentation(),
        Presentation::Deferred
    );
}

#[test]
fn releasing_the_last_draining_buffer_answers_a_deferred_presentation() {
    assert_eq!(
        requests(
            after(&[Input::Committed(A), Input::Committed(B), Input::Presented]),
            Input::ConsumerReleased(A)
        ),
        vec![Request::ReleaseToClient(A), Request::AnswerFrameCallbacks]
    );
}

#[test]
fn answering_a_deferred_presentation_makes_it_idle() {
    assert_eq!(
        after(&[
            Input::Committed(A),
            Input::Committed(B),
            Input::Presented,
            Input::ConsumerReleased(A)
        ])
        .presentation(),
        Presentation::Idle
    );
}

#[test]
fn releasing_one_of_many_draining_buffers_keeps_the_presentation_deferred() {
    assert_eq!(
        requests(
            after(&[
                Input::Committed(A),
                Input::Committed(B),
                Input::Committed(C),
                Input::Presented
            ]),
            Input::ConsumerReleased(A)
        ),
        vec![Request::ReleaseToClient(A)]
    );
}

#[test]
fn releasing_the_last_draining_buffer_without_a_presentation_answers_nothing_more() {
    assert_eq!(
        requests(
            after(&[Input::Committed(A), Input::Committed(B)]),
            Input::ConsumerReleased(A)
        ),
        vec![Request::ReleaseToClient(A)]
    );
}

#[test]
fn destroying_the_last_draining_buffer_answers_a_deferred_presentation() {
    assert_eq!(
        requests(
            after(&[Input::Committed(A), Input::Committed(B), Input::Presented]),
            Input::Destroyed(A)
        ),
        vec![Request::AnswerFrameCallbacks]
    );
}

#[test]
fn releasing_the_current_buffer_keeps_a_deferred_presentation() {
    assert_eq!(
        requests(
            after(&[Input::Committed(A), Input::Committed(B), Input::Presented]),
            Input::ConsumerReleased(B)
        ),
        Vec::<Request>::new()
    );
}

#[test]
fn recommitting_the_sampled_current_buffer_only_makes_it_current() {
    assert_eq!(
        decide(&after(&[Input::Committed(A)]), &Input::Committed(A)),
        Decision {
            facts: vec![Fact::BecameCurrent(A)],
            requests: Vec::new()
        }
    );
}

#[test]
fn a_presentation_answered_at_once_leaves_nothing_deferred() {
    assert_eq!(
        requests(
            after(&[
                Input::Committed(A),
                Input::Committed(B),
                Input::Presented,
                Input::ConsumerReleased(A),
                Input::Committed(C),
                Input::Presented,
                Input::Committed(A),
            ]),
            Input::ConsumerReleased(C)
        ),
        vec![Request::ReleaseToClient(C)]
    );
}

#[test]
fn a_presentation_with_nothing_draining_clears_an_earlier_deferral() {
    assert_eq!(
        after(&[
            Input::Committed(A),
            Input::Committed(B),
            Input::Presented,
            Input::Destroyed(A),
            Input::Committed(C),
            Input::ConsumerReleased(B),
            Input::Presented,
        ])
        .presentation(),
        Presentation::Idle
    );
}

#[test]
fn a_release_after_an_answered_presentation_answers_nothing() {
    assert_eq!(
        requests(
            after(&[
                Input::Committed(A),
                Input::Committed(B),
                Input::Presented,
                Input::ConsumerReleased(B),
                Input::Committed(A),
                Input::Presented,
                Input::Committed(C),
            ]),
            Input::ConsumerReleased(A)
        ),
        vec![Request::ReleaseToClient(A)]
    );
}

#[test]
fn a_commit_that_empties_the_draining_set_answers_a_deferred_presentation() {
    assert_eq!(
        requests(
            after(&[
                Input::Committed(A),
                Input::Committed(B),
                Input::Presented,
                Input::ConsumerReleased(B),
            ]),
            Input::Committed(A)
        ),
        vec![Request::ReleaseToClient(B), Request::AnswerFrameCallbacks]
    );
}
