#[test]
fn menu_arrow_keys_stop_at_both_ends() {
    let next = |key, focused| super::next_menu_index(key, focused, 0, 4);
    assert_eq!(next("ArrowDown", Some(2)), Some(3));
    assert_eq!(next("ArrowDown", Some(3)), Some(3));
    assert_eq!(next("ArrowUp", Some(3)), Some(2));
    assert_eq!(next("ArrowUp", Some(0)), Some(0));
}

#[test]
fn menu_arrow_keys_continue_from_the_last_item_when_focus_is_elsewhere() {
    let next = |key, last_index| super::next_menu_index(key, None, last_index, 4);
    assert_eq!(next("ArrowDown", 1), Some(2));
    assert_eq!(next("ArrowUp", 2), Some(1));
    assert_eq!(next("ArrowDown", 5), Some(3));
}

#[test]
fn menu_leaves_tab_navigation_to_browser() {
    for focused in [Some(0), Some(1), Some(3), None] {
        assert_eq!(super::next_menu_index("Tab", focused, 3, 4), None);
    }
}

#[test]
fn menu_keys_do_nothing_without_items() {
    for key in ["ArrowDown", "ArrowUp", "Tab"] {
        assert_eq!(super::next_menu_index(key, None, 0, 0), None);
    }
}
