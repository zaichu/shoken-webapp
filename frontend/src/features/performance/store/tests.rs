use super::*;

#[test]
fn failure_only_reaches_the_requesting_session() {
    let generation = Generation::default();
    let result = (generation, State::Failed(String::new()));
    assert!(matches!(
        current_state(Some(generation), Some(&result)),
        State::Failed(_)
    ));
    assert!(matches!(
        current_state(Some(generation.next()), Some(&result)),
        State::Loading
    ));
    assert!(matches!(current_state(None, Some(&result)), State::Loading));
}
