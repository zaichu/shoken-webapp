use super::*;
use crate::urls;

#[test]
fn route_for_known_and_unknown_paths() {
    assert_eq!(route_for_path("/"), Route::Home);
    assert_eq!(route_for_path("/search"), Route::Search);
    assert_eq!(route_for_path("/receipts"), Route::Receipts);
    assert_eq!(route_for_path("/performance"), Route::Performance);
    assert_eq!(route_for_path("/assetbalance"), Route::AssetBalance);
    assert_eq!(route_for_path("/admin/logins"), Route::AdminLogins);
    assert_eq!(route_for_path("/login"), Route::Login);
    assert_eq!(route_for_path("/404"), Route::NotFound);
    assert_eq!(route_for_path("/unknown"), Route::NotFound);
    assert_eq!(route_for_path(""), Route::NotFound);
}

#[test]
fn route_for_designed_sub_paths() {
    assert_eq!(route_for_path("/csv"), Route::Csv);
    // 旧2ルートは統合ページと同じ画面を開く
    assert_eq!(route_for_path("/receipts/csv"), Route::Csv);
    assert_eq!(route_for_path("/assetbalance/csv"), Route::Csv);
    // 旧検索条件ページの URL は取引明細を開く
    assert_eq!(route_for_path("/receipts/conditions"), Route::Receipts);
    assert_eq!(
        route_for_path("/assetbalance/composition"),
        Route::AssetBalanceComposition
    );
    assert_eq!(
        route_for_path("/assetbalance/holdings/abc-123"),
        Route::AssetBalanceHolding
    );
    assert_eq!(route_for_path("/assetbalance/holdings/"), Route::NotFound);
    assert_eq!(
        route_for_path("/assetbalance/holdings/a/b"),
        Route::NotFound
    );
    assert_eq!(
        route_for_path("/receipts/conditions/extra"),
        Route::NotFound
    );
}

#[test]
fn old_delete_paths_open_csv_pages() {
    assert_eq!(route_for_path("/receipts/csv/delete"), Route::Csv);
    assert_eq!(route_for_path("/assetbalance/csv/delete"), Route::Csv);
}

#[test]
fn detail_wrappers_extract_single_segment_only() {
    assert_eq!(
        holding_id("/assetbalance/holdings/abc-123"),
        Some("abc-123")
    );
    assert_eq!(
        fund_holding_id("/assetbalance/funds/fund-1"),
        Some("fund-1")
    );
    assert_eq!(holding_id("/assetbalance/holdings/"), None);
    assert_eq!(holding_id("/assetbalance/holdings/a/b"), None);
    assert_eq!(fund_holding_id("/assetbalance/funds/"), None);
    assert_eq!(fund_holding_id("/assetbalance/funds/a/b"), None);
    assert_eq!(holding_id("/assetbalance/funds/abc"), None);
    assert_eq!(fund_holding_id("/assetbalance/holdings/abc"), None);
}

#[test]
fn fund_holding_link_resolves_to_fund_route() {
    assert_eq!(
        route_for_path(&urls::fund_holding_href("fund-1")),
        Route::AssetFundHolding
    );
}

#[test]
fn protected_path_covers_unknown_sub_paths() {
    // route 上は NotFound だが未ログインでは開かせない
    assert_eq!(
        route_for_path("/assetbalance/holdings/a/b"),
        Route::NotFound
    );
    assert!(protected_path("/assetbalance/holdings/a/b"));
    assert!(protected_path("/assetbalance/funds/"));
    assert!(protected_path("/receipts/conditions/extra"));
}

#[test]
fn designed_routes_have_titles() {
    for route in [
        Route::Csv,
        Route::AssetBalanceComposition,
        Route::AssetBalanceHolding,
    ] {
        assert_ne!(route.title(), "");
    }
}

#[test]
fn protected_path_covers_feature_sub_paths() {
    assert!(protected_path("/admin/logins"));
    assert!(protected_path("/receipts"));
    assert!(protected_path("/performance?tab=sale"));
    assert!(protected_path("/receipts?kind=stock"));
    assert!(protected_path("/receipts/csv"));
    assert!(protected_path("/csv"));
    assert!(protected_path("/csv?kind=fund"));
    assert!(protected_path("/assetbalance"));
    assert!(protected_path("/assetbalance/composition"));
    assert!(protected_path("/assetbalance/holdings/x"));
    assert!(protected_path("/assetbalance/csv"));
    assert!(!protected_path("/"));
    assert!(!protected_path("/search"));
    assert!(!protected_path("/search?code=9904"));
    assert!(!protected_path("/login"));
    assert!(!protected_path("/receipts-fake"));
}

#[test]
fn return_path_only_accepts_protected_same_origin_routes() {
    for path in ["/receipts?tab=domesticstock", "/settings#login-history"] {
        assert!(protected_path(path));
        assert_eq!(spa_path(path).as_deref(), Some(path));
    }
    for path in [
        "https://example.com/receipts",
        "//example.com/receipts",
        "/login",
    ] {
        assert!(spa_path(path).is_none() || !protected_path(path));
    }
}

#[test]
fn spa_path_only_accepts_root_relative() {
    assert_eq!(spa_path("/receipts").as_deref(), Some("/receipts"));
    assert_eq!(
        spa_path("/search?code=9904").as_deref(),
        Some("/search?code=9904")
    );
    assert_eq!(spa_path("https://example.com/"), None);
    assert_eq!(spa_path("//example.com/"), None);
    assert_eq!(spa_path("mailto:a@example.com"), None);
    assert_eq!(spa_path("#main-content"), None);
    assert_eq!(spa_path("receipts"), None);
    assert_eq!(spa_path(""), None);
}

#[test]
fn pathname_of_strips_query_and_hash() {
    assert_eq!(pathname_of("/receipts?tab=domesticstock"), "/receipts");
    assert_eq!(pathname_of("/search?code=9904#x"), "/search");
    assert_eq!(pathname_of("/assetbalance"), "/assetbalance");
    assert_eq!(pathname_of("/?code=9904#summary"), "/");
    assert_eq!(pathname_of("/login#session"), "/login");
    assert_eq!(pathname_of(""), "");
    assert_eq!(
        route_for_path(pathname_of("/search?code=9904")),
        Route::Search
    );
}

#[test]
fn strip_hash_keeps_query() {
    assert_eq!(strip_hash("/receipts#list"), "/receipts");
    assert_eq!(strip_hash("/search?code=9904#x"), "/search?code=9904");
    assert_eq!(strip_hash("/receipts"), "/receipts");
}

#[test]
fn same_route_path_ignores_fragment_but_keeps_query_changes() {
    assert!(same_route_path("/settings#account", "/settings#data"));
    assert!(same_route_path("/?tab=all#main-content", "/?tab=all"));
    assert!(!same_route_path("/?tab=all", "/?tab=funds"));
    assert!(!same_route_path("/settings", "/receipts"));
}

#[test]
fn hash_only_change_detects_fragment_changes_and_same_path_fragments() {
    assert!(hash_only_change("/", "/#main-content"));
    assert!(hash_only_change("/settings#account", "/settings#data"));
    assert!(!hash_only_change(
        "/settings?tab=all",
        "/settings?tab=funds"
    ));
    assert!(!hash_only_change("/settings", "/receipts#list"));
}

#[test]
fn bottom_nav_shows_on_logged_in_pages_only() {
    for route in [
        Route::Home,
        Route::Search,
        Route::Receipts,
        Route::Performance,
        Route::Csv,
        Route::AssetBalance,
        Route::AssetBalanceComposition,
        Route::AssetBalanceHolding,
        Route::AssetFundHolding,
        Route::Settings,
        Route::AdminLogins,
    ] {
        assert!(show_bottom_nav_for(route));
    }
    assert!(!show_bottom_nav_for(Route::Login));
    assert!(!show_bottom_nav_for(Route::NotFound));
}

#[test]
fn spa_href_parts_rejects_download_target_and_external() {
    // アプリ内遷移にするのは href がルート相対で download も target=_self 以外の target もないリンクだけ
    assert_eq!(
        spa_href_parts(Some("/receipts"), false, None).as_deref(),
        Some("/receipts")
    );
    assert_eq!(
        spa_href_parts(Some("/receipts"), false, Some("_self")).as_deref(),
        Some("/receipts")
    );
    assert_eq!(spa_href_parts(Some("/receipts"), true, None), None);
    assert_eq!(
        spa_href_parts(Some("/receipts"), false, Some("_blank")),
        None
    );
    assert_eq!(
        spa_href_parts(Some("https://example.com/"), false, None),
        None
    );
    assert_eq!(spa_href_parts(Some("#main-content"), false, None), None);
    assert_eq!(spa_href_parts(None, false, None), None);
}

#[test]
fn route_table_stays_consistent_with_protected_paths() {
    for (path, route) in ROUTE_TABLE {
        assert_eq!(route_for_path(path), *route, "{path}");
        assert_eq!(protected_path(path), route.requires_auth(), "{path}");
    }
}

#[test]
fn requires_login_matches_effect_and_view_guard() {
    assert!(requires_login("/receipts", false));
    assert!(requires_login("/assetbalance/holdings/a/b", false));
    assert!(requires_login("/receipts?tab=domesticstock", false));
    assert!(!requires_login("/receipts", true));
    assert!(!requires_login("/search", false));
    assert!(!requires_login("/search?code=9904", false));
    assert!(!requires_login("/login", false));
    assert!(!requires_login("/404", false));
    assert!(!requires_login("/unknown", false));
}
