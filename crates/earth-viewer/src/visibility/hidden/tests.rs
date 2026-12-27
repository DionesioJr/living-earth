use super::*;

const KEY: Key = (7, 1, 0);

fn question(number: u64, metres: f64) -> Question {
    Question {
        number,
        eye: DVec3::X * metres,
        margin_m: MARGIN_M,
    }
}

fn hidden_since(number: u64) -> Memory {
    let mut memory = Memory::default();
    let question = question(number, 0.0);
    memory.asked.insert(KEY, question);
    memory.learn(
        KEY,
        Answer {
            question,
            is_hidden: true,
        },
    );
    memory
}

#[test]
fn a_still_viewer_asks_again_only_after_some_frames() {
    let memory = hidden_since(1);
    assert!(!memory.needs_asking(KEY, question(2, 0.0)));
    assert!(memory.needs_asking(KEY, question(1 + ASKED_AGAIN_AFTER_FRAMES, 0.0)));
    assert!(memory.needs_asking(KEY, question(2, 0.6)));
    assert!(memory.needs_asking((7, 1, 1), question(2, 0.0)));
}

#[test]
fn an_old_or_distant_answer_never_hides() {
    let memory = hidden_since(1);
    assert!(memory.hides(KEY, question(2, 0.0)));
    assert!(!memory.hides(KEY, question(2, MARGIN_M + 0.1)));
    assert!(!memory.hides(KEY, question(2 + TRUSTED_FRAMES, 0.0)));
    assert!(!memory.hides((7, 1, 1), question(2, 0.0)));
}

#[test]
fn the_newest_answer_wins_even_when_it_arrives_first() {
    let mut memory = hidden_since(5);
    let seen = |number| Answer {
        question: question(number, 0.0),
        is_hidden: false,
    };
    memory.learn(KEY, seen(3));
    assert!(memory.hides(KEY, question(6, 0.0)));
    memory.learn(KEY, seen(6));
    assert!(!memory.hides(KEY, question(7, 0.0)));
}
