use super::*;
use crate::clock::{Clock, FakeClock};
use crate::ids::ScriptedIds;

fn question(text: &str) -> (Question, FakeClock) {
    let ids = ScriptedIds::default();
    let clock = FakeClock::default();
    let q = Question::ask(
        QuestionId::new(&ids),
        TaskId::new(&ids),
        StepId::new(&ids),
        text,
        clock.now(),
        None,
    );
    (q, clock)
}

/// REQ-APR-010: a question is sanitized and bounded; the answer is bounded, sanitized, non-empty, and one-shot.
#[test]
fn req_apr_010_question_and_answer() {
    let (mut q, clock) = question("Keep\u{200B} null?");
    assert_eq!(q.text, "Keep null?");
    assert_eq!(q.status, QuestionStatus::Pending);
    assert_eq!(
        q.answer("", Actor::Runtime, clock.now()),
        Err(QuestionError::AnswerEmpty)
    );
    let long = "a".repeat(LIM_D4_TEXT_CHARS + 1);
    assert_eq!(
        q.answer(&long, Actor::Runtime, clock.now()),
        Err(QuestionError::AnswerTooLong)
    );
    q.answer("Return 0\u{FEFF}.", Actor::Runtime, clock.now())
        .unwrap();
    assert_eq!(q.answer.as_deref(), Some("Return 0."));
    assert_eq!(q.status, QuestionStatus::Answered);
    assert_eq!(
        q.answer("again", Actor::Runtime, clock.now()),
        Err(QuestionError::NotPending)
    );
    let long_question = "q".repeat(LIM_D4_TEXT_CHARS + 50);
    let (q, _) = question(&long_question);
    assert_eq!(q.text.chars().count(), LIM_D4_TEXT_CHARS);
}

/// REQ-APR-006: a question expires like an approval, and only while pending.
#[test]
fn req_apr_006_question_expiry() {
    let (mut q, clock) = question("x?");
    assert!(!q.expire(clock.now()));
    q.expires_at = Some(clock.now().plus_millis(5).unwrap());
    clock.advance_millis(5);
    assert!(q.expire(clock.now()));
    assert_eq!(q.status, QuestionStatus::Expired);
    assert!(!q.expire(clock.now()));
    assert_eq!(
        q.answer("late", Actor::Runtime, clock.now()),
        Err(QuestionError::NotPending)
    );
    let json = serde_json::to_value(&q).unwrap();
    assert_eq!(json["status"], "expired");
    let back: Question = serde_json::from_value(json).unwrap();
    assert_eq!(back, q);
}

/// REQ-APR-010, REQ-PERS-003 (handoff 019a-3): a question that waits while its task is cancelled is
/// withdrawn, once, and only while pending; it is written `withdrawn` and read back so.
#[test]
fn req_apr_010_a_cancelled_task_withdraws_its_question() {
    let (mut q, clock) = question("x?");
    q.withdraw(clock.now()).unwrap();
    assert_eq!(q.status, QuestionStatus::Withdrawn);
    assert_eq!(q.withdraw(clock.now()), Err(QuestionError::NotPending));
    assert_eq!(
        q.answer("late", Actor::Runtime, clock.now()),
        Err(QuestionError::NotPending)
    );
    assert!(!q.expire(clock.now()));
    let json = serde_json::to_value(&q).unwrap();
    assert_eq!(json["status"], "withdrawn");
    let back: Question = serde_json::from_value(json).unwrap();
    assert_eq!(back, q);
    // An answered question is not withdrawn.
    let (mut answered, clock) = question("y?");
    answered.answer("ok", Actor::Runtime, clock.now()).unwrap();
    assert_eq!(
        answered.withdraw(clock.now()),
        Err(QuestionError::NotPending)
    );
}

/// REQ-APR-010, REQ-PERS-003 (handoff 019a-4, item 2): withdrawing a pending question sets its
/// status and its time (`answered_at`, which the record names "when answered, expired or
/// withdrawn"); a question that is not pending, whether answered, expired or withdrawn already, is
/// refused with `NotPending` and is not changed.
#[test]
fn req_apr_010_a_withdrawn_question_has_its_time_and_only_a_pending_one_is_withdrawn() {
    let (mut q, clock) = question("x?");
    assert_eq!(q.answered_at, None);
    clock.advance_millis(7);
    let now = clock.now();
    q.withdraw(now).unwrap();
    assert_eq!(q.status, QuestionStatus::Withdrawn);
    assert_eq!(q.answered_at, Some(now));
    // Withdrawn already: refused, and the time stays the first one.
    let later = now.plus_millis(5).unwrap();
    let before = q.clone();
    assert_eq!(q.withdraw(later), Err(QuestionError::NotPending));
    assert_eq!(q, before);
    // Answered.
    let (mut answered, clock) = question("y?");
    answered.answer("ok", Actor::Runtime, clock.now()).unwrap();
    let before = answered.clone();
    clock.advance_millis(5);
    assert_eq!(
        answered.withdraw(clock.now()),
        Err(QuestionError::NotPending)
    );
    assert_eq!(answered, before);
    // Expired.
    let (mut expired, clock) = question("z?");
    expired.expires_at = Some(clock.now().plus_millis(5).unwrap());
    clock.advance_millis(5);
    assert!(expired.expire(clock.now()));
    let before = expired.clone();
    clock.advance_millis(5);
    assert_eq!(
        expired.withdraw(clock.now()),
        Err(QuestionError::NotPending)
    );
    assert_eq!(expired, before);
}
