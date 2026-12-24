use super::*;

#[test]
fn mismatch_only_invalidates_the_session_that_sent_the_request() {
    let _ = any_spawner::Executor::init_futures_executor();
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        super::SESSION.set(Some(session));
        session.set_user(Some(self::alice()));
        session.loaded.set(true);
        let generation = session.generation.get_untracked();
        super::on_user_mismatch("previous");
        assert_eq!(super::current_user_id().as_deref(), Some("a"));
        assert!(session.loaded.get_untracked());
        super::on_user_mismatch("a");
        assert!(!session.is_current(generation));
        assert!(!session.loaded.get_untracked());
        assert_eq!(super::current_user_id(), None);
        super::SESSION.set(None);
    });
}

#[test]
fn session_response_reads_admin_permission_with_safe_default() {
    let response: SessionResponse =
        serde_json::from_str(r#"{"id":"a","email":"a@example.com","is_admin":true}"#).unwrap();
    assert!(response.is_admin);
    assert_eq!(response.user.id, "a");
    for admin in ["", ",\"is_admin\":false"] {
        let json = format!("{{\"id\":\"a\",\"email\":\"a@example.com\"{admin}}}");
        assert!(
            !serde_json::from_str::<SessionResponse>(&json)
                .unwrap()
                .is_admin
        );
    }
}

#[test]
fn logout_and_identity_change_clear_admin_permission() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.set_user(Some(alice()));
        session.is_admin.set(true);
        session.mark_unauthenticated();
        assert!(!session.is_admin.get_untracked());
        session.set_user(Some(alice()));
        session.is_admin.set(true);
        let mut other = alice();
        other.id = "other".into();
        session.set_user(Some(other));
        assert!(!session.is_admin.get_untracked());
    });
}

// 本番では `Default` + `next()` でしか世代を作らない。任意値の生成はテスト専用
impl Generation {
    pub(crate) fn new(value: u64) -> Self {
        Self(value)
    }
}

#[test]
fn oauth_url_appends_authorize_path() {
    assert_eq!(
        oauth_authorize_url(),
        format!("{}/api/v1/oauth/google/authorize", ApiClient::base_url())
    );
}

#[test]
fn delete_account_retry_budget_is_three() {
    assert_eq!(DELETE_ACCOUNT_MAX_RETRIES, 3);
    assert_eq!(DELETE_ACCOUNT_RETRY_DELAY_MS, 1_000);
}

fn alice() -> SessionUser {
    SessionUser {
        id: "a".to_string(),
        email: "a@example.com".to_string(),
        name: None,
        picture_url: None,
    }
}

fn alice_response() -> SessionResponse {
    SessionResponse {
        user: alice(),
        is_admin: true,
    }
}

#[test]
fn session_check_server_error_preserves_login_state() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.set_user(Some(alice()));
        session.is_admin.set(true);
        for error in [ApiError::http(500), ApiError::http(503)] {
            session.apply_fetched(None, Some(error));
            assert_eq!(session.user.get_untracked(), Some(alice()));
            assert!(session.is_admin.get_untracked());
            assert!(session.connection_error.get_untracked().is_some());
        }
        session.apply_fetched(Some(alice_response()), None);
        assert_eq!(session.user.get_untracked(), Some(alice()));
        assert!(session.is_admin.get_untracked());
        assert!(session.connection_error.get_untracked().is_none());
        session.apply_fetched(None, None);
        assert!(session.user.get_untracked().is_none());
        assert!(!session.is_admin.get_untracked());
        assert!(session.connection_error.get_untracked().is_none());
    });
}

#[test]
fn session_check_non_server_error_clears_to_anonymous() {
    let owner = Owner::new();
    owner.with(|| {
        for error in [
            ApiError::http(401),
            ApiError::http(403),
            ApiError::Network,
            ApiError::Timeout,
        ] {
            let session = SessionStore::new();
            session.set_user(Some(alice()));
            session.is_admin.set(true);
            session.apply_fetched(None, Some(error));
            assert!(session.user.get_untracked().is_none());
            assert!(!session.is_admin.get_untracked());
            assert!(session.connection_error.get_untracked().is_none());
        }
    });
}

#[test]
fn identity_comparison() {
    assert!(SessionStore::same_identity(None, None));
    assert!(SessionStore::same_identity(Some(&alice()), Some(&alice())));
    assert!(!SessionStore::same_identity(None, Some(&alice())));
    assert!(!SessionStore::same_identity(Some(&alice()), None));
}

#[test]
fn logout_epoch_discards_result_started_before_logout() {
    let owner = leptos::prelude::Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        let epoch = session.logout_epoch.get_untracked();
        assert!(session.check_result_applies(epoch, false));
        assert!(!session.check_result_applies(epoch, true));
        session.mark_unauthenticated();
        assert!(!session.check_result_applies(epoch, false));
        assert!(session.check_result_applies(session.logout_epoch.get_untracked(), false));
    });
}

#[test]
fn generation_advances_on_identity_loss() {
    let owner = leptos::prelude::Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        assert_eq!(session.generation.get_untracked(), Generation::default());
        session.set_user(None);
        assert_eq!(session.generation.get_untracked(), Generation::default());
        session.set_user(Some(alice()));
        assert_eq!(session.generation.get_untracked(), Generation::default());
        session.set_user(Some(alice()));
        assert_eq!(session.generation.get_untracked(), Generation::default());
        session.set_user(None);
        assert_eq!(
            session.generation.get_untracked(),
            Generation::default().next()
        );
        // ログアウト時の世代進行で、再ログイン後の同一ユーザー応答と
        // ログアウト前の古い応答は区別できる
        session.set_user(Some(alice()));
        assert_eq!(
            session.generation.get_untracked(),
            Generation::default().next()
        );
        assert!(session.is_current(Generation::default().next()));
        assert!(!session.is_current(Generation::default()));
    });
}
