use super::*;

#[test]
fn nav_items_cover_main_pages_with_labels() {
    assert!(NAV_ITEMS.iter().all(|(_, label)| !label.is_empty()));
}

#[test]
fn nav_items_link_to_main_pages() {
    let hrefs: Vec<&str> = NAV_ITEMS.iter().map(|(to, _)| *to).collect();
    assert_eq!(
        hrefs,
        [
            "/",
            "/assetbalance",
            "/receipts",
            "/performance",
            "/search",
            "/csv"
        ]
    );
}

#[test]
fn nav_icons_cover_all_items() {
    let icons: Vec<&str> = NAV_ITEMS.iter().map(|(to, _)| nav_icon_inner(to)).collect();
    for icon in &icons {
        assert_ne!(*icon, "");
        assert_eq!(icons.iter().filter(|other| *other == icon).count(), 1);
    }
}

#[test]
fn nav_active_matches_root_only_exactly() {
    assert!(is_nav_active("/", "/"));
    assert!(!is_nav_active("/assetbalance", "/"));
}

#[test]
fn nav_active_covers_sub_paths() {
    assert!(is_nav_active("/assetbalance", "/assetbalance"));
    assert!(is_nav_active("/assetbalance/composition", "/assetbalance"));
    assert!(is_nav_active("/receipts?kind=stock", "/receipts"));
    assert!(is_nav_active("/search", "/search"));
    assert!(!is_nav_active("/receipts", "/assetbalance"));
    assert!(!is_nav_active("/receipts-other?tab=dividend", "/receipts"));
    assert!(!is_nav_active("/search?next=/receipts", "/receipts"));
}

#[test]
fn csv_routes_only_select_csv() {
    for url in [
        "/csv?kind=fund",
        "/receipts/csv",
        "/assetbalance/csv",
        "/receipts/csv/delete",
        "/assetbalance/csv/delete",
    ] {
        for &(to, _) in NAV_ITEMS {
            assert_eq!(is_nav_active(url, to), to == "/csv", "{url} -> {to}");
        }
    }
}

#[test]
fn initials_prefers_first_and_last_name_part() {
    use crate::ui::avatar;
    assert_eq!(avatar::avatar_initials(Some("Taro Yamada"), None), "TY");
    assert_eq!(avatar::avatar_initials(Some("zaichu"), None), "ZA");
    assert_eq!(
        avatar::avatar_initials(None, Some("user@example.com")),
        "US"
    );
    assert_eq!(avatar::avatar_initials(None, None), "U");
}
