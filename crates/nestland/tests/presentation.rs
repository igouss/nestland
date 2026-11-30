use nestland::presentation::{self, Decision, Fact, Input, Request, Screen};

const A: u8 = 1;
const B: u8 = 2;
const C: u8 = 3;

#[test]
fn a_first_frame_is_repainted() {
    assert_eq!(
        presentation::decide(&Screen::Blank, &Input::Frame(A)),
        Decision {
            facts: vec![Fact::Arrived(A)],
            requests: vec![Request::Repaint],
        }
    );
}

#[test]
fn a_frame_after_a_shown_one_is_repainted() {
    assert_eq!(
        presentation::decide(&Screen::Shown { shown: A }, &Input::Frame(B)),
        Decision {
            facts: vec![Fact::Arrived(B)],
            requests: vec![Request::Repaint],
        }
    );
}

#[test]
fn a_frame_replacing_an_unpainted_one_releases_it_after_the_gpu() {
    assert_eq!(
        presentation::decide(
            &Screen::Pending {
                next: B,
                shown: Some(A)
            },
            &Input::Frame(C)
        ),
        Decision {
            facts: vec![Fact::Arrived(C)],
            requests: vec![Request::ReleaseAfterGpu(B), Request::Repaint],
        }
    );
}

#[test]
fn the_same_buffer_committed_twice_is_not_released() {
    assert_eq!(
        presentation::decide(&Screen::Pending { next: A, shown: None }, &Input::Frame(A)),
        Decision {
            facts: vec![Fact::Arrived(A)],
            requests: vec![Request::Repaint],
        }
    );
}

#[test]
fn a_frame_replacing_a_pending_return_to_the_shown_buffer_releases_nothing() {
    assert_eq!(
        presentation::decide(
            &Screen::Pending {
                next: A,
                shown: Some(A)
            },
            &Input::Frame(B)
        ),
        Decision {
            facts: vec![Fact::Arrived(B)],
            requests: vec![Request::Repaint],
        }
    );
}

#[test]
fn painting_the_first_frame_presents_it() {
    assert_eq!(
        presentation::decide(&Screen::Pending { next: A, shown: None }, &Input::Painted(A)),
        Decision {
            facts: vec![Fact::Painted(A)],
            requests: vec![Request::Present],
        }
    );
}

#[test]
fn painting_a_new_frame_presents_it_and_releases_the_old_one_after_the_gpu() {
    assert_eq!(
        presentation::decide(
            &Screen::Pending {
                next: B,
                shown: Some(A)
            },
            &Input::Painted(B)
        ),
        Decision {
            facts: vec![Fact::Painted(B)],
            requests: vec![Request::Present, Request::ReleaseAfterGpu(A)],
        }
    );
}

#[test]
fn painting_the_buffer_already_shown_releases_nothing() {
    assert_eq!(
        presentation::decide(
            &Screen::Pending {
                next: A,
                shown: Some(A)
            },
            &Input::Painted(A)
        ),
        Decision {
            facts: vec![Fact::Painted(A)],
            requests: vec![Request::Present],
        }
    );
}

#[test]
fn a_paint_with_nothing_pending_does_nothing_on_a_blank_screen() {
    assert_eq!(
        presentation::decide(&Screen::Blank, &Input::Painted(A)),
        Decision {
            facts: Vec::new(),
            requests: Vec::new(),
        }
    );
}

#[test]
fn a_paint_with_nothing_pending_does_nothing_on_a_shown_screen() {
    assert_eq!(
        presentation::decide(&Screen::Shown { shown: A }, &Input::Painted(A)),
        Decision {
            facts: Vec::new(),
            requests: Vec::new(),
        }
    );
}

#[test]
fn an_arrival_on_a_blank_screen_is_pending_with_nothing_shown() {
    assert_eq!(
        presentation::evolve(Screen::Blank, &Fact::Arrived(A)),
        Screen::Pending { next: A, shown: None }
    );
}

#[test]
fn an_arrival_while_pending_keeps_what_is_shown() {
    assert_eq!(
        presentation::evolve(
            Screen::Pending {
                next: B,
                shown: Some(A)
            },
            &Fact::Arrived(C)
        ),
        Screen::Pending {
            next: C,
            shown: Some(A)
        }
    );
}

#[test]
fn an_arrival_on_a_shown_screen_remembers_what_is_shown() {
    assert_eq!(
        presentation::evolve(Screen::Shown { shown: A }, &Fact::Arrived(B)),
        Screen::Pending {
            next: B,
            shown: Some(A)
        }
    );
}

#[test]
fn painting_the_pending_buffer_shows_it() {
    assert_eq!(
        presentation::evolve(
            Screen::Pending {
                next: B,
                shown: Some(A)
            },
            &Fact::Painted(B)
        ),
        Screen::Shown { shown: B }
    );
}

#[test]
fn painting_an_older_buffer_keeps_the_newer_one_pending() {
    assert_eq!(
        presentation::evolve(
            Screen::Pending {
                next: C,
                shown: Some(A)
            },
            &Fact::Painted(B)
        ),
        Screen::Pending {
            next: C,
            shown: Some(B)
        }
    );
}

#[test]
fn a_paint_on_a_blank_screen_shows_it() {
    assert_eq!(
        presentation::evolve(Screen::Blank, &Fact::Painted(A)),
        Screen::Shown { shown: A }
    );
}

#[test]
fn a_paint_on_a_shown_screen_shows_the_painted_buffer() {
    assert_eq!(
        presentation::evolve(Screen::Shown { shown: A }, &Fact::Painted(B)),
        Screen::Shown { shown: B }
    );
}

#[test]
fn nothing_is_painted_on_a_blank_screen() {
    assert_eq!(presentation::to_paint::<u8>(&Screen::Blank), None);
}

#[test]
fn the_pending_buffer_is_painted() {
    assert_eq!(
        presentation::to_paint(&Screen::Pending {
            next: B,
            shown: Some(A)
        }),
        Some(B)
    );
}

#[test]
fn the_shown_buffer_is_painted_again() {
    assert_eq!(presentation::to_paint(&Screen::Shown { shown: A }), Some(A));
}

#[test]
fn a_blank_screen_holds_nothing() {
    assert!(!presentation::holds(&Screen::Blank, A));
}

#[test]
fn a_pending_screen_holds_the_next_buffer() {
    assert!(presentation::holds(
        &Screen::Pending {
            next: B,
            shown: Some(A)
        },
        B
    ));
}

#[test]
fn a_pending_screen_holds_the_shown_buffer() {
    assert!(presentation::holds(
        &Screen::Pending {
            next: B,
            shown: Some(A)
        },
        A
    ));
}

#[test]
fn a_pending_screen_holds_no_other_buffer() {
    assert!(!presentation::holds(
        &Screen::Pending {
            next: B,
            shown: Some(A)
        },
        C
    ));
}

#[test]
fn a_shown_screen_holds_its_buffer() {
    assert!(presentation::holds(&Screen::Shown { shown: A }, A));
}

#[test]
fn a_shown_screen_holds_no_other_buffer() {
    assert!(!presentation::holds(&Screen::Shown { shown: A }, B));
}

#[test]
fn apply_folds_the_facts_into_the_screen() {
    assert_eq!(
        presentation::apply(
            Screen::Pending {
                next: B,
                shown: Some(A)
            },
            &Input::Painted(B)
        ),
        (
            Screen::Shown { shown: B },
            vec![Request::Present, Request::ReleaseAfterGpu(A)]
        )
    );
}
