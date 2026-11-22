pub(crate) fn query_tag(sql: &str) -> &'static str {
    match sql.split_whitespace().next() {
        Some("SELECT") => match sql.trim_start().strip_prefix("SELECT ") {
            Some(s) if s.starts_with("app_enter(") => "app_enter",
            Some(s) if s.starts_with("auth_upsert_user(") => "auth_upsert_user",
            Some(s) if s.starts_with("auth_rotate_session(") => "auth_rotate_session",
            Some(s) if s.starts_with("auth_lookup_user_id_by_session_with_idle_timeout(") => {
                "auth_lookup_user_id_by_session_with_idle_timeout"
            }
            Some(s) if s.starts_with("auth_lookup_user_id_by_session_v2(") => {
                "auth_lookup_user_id_by_session_v2"
            }
            Some(s) if s.starts_with("auth_delete_session_by_token(") => {
                "auth_delete_session_by_token"
            }
            Some(s) if s.starts_with("* FROM auth_session_user_by_token_with_idle_timeout(") => {
                "auth_session_user_by_token_with_idle_timeout"
            }
            Some(s) if s.starts_with("* FROM auth_session_user_by_token_v2(") => {
                "auth_session_user_by_token_v2"
            }
            _ => "SELECT",
        },
        Some("INSERT") => "INSERT",
        Some("UPDATE") => "UPDATE",
        Some("DELETE") => "DELETE",
        Some("WITH") => "WITH",
        Some("BEGIN") => "BEGIN",
        Some("COMMIT") => "COMMIT",
        Some("ROLLBACK") => "ROLLBACK",
        _ => "other",
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn db_rtt_query_tag_never_echoes_sql() {
        for (sql, expected) in [
            ("SELECT id FROM users WHERE id = $1", "SELECT"),
            ("SELECT app_enter($1)", "app_enter"),
            (
                "SELECT auth_upsert_user($1, $2, $3, $4)",
                "auth_upsert_user",
            ),
            (
                "SELECT auth_rotate_session($1, $2, $3)",
                "auth_rotate_session",
            ),
            (
                "SELECT auth_lookup_user_id_by_session_with_idle_timeout($1, $2)",
                "auth_lookup_user_id_by_session_with_idle_timeout",
            ),
            (
                "SELECT auth_lookup_user_id_by_session_v2($1)",
                "auth_lookup_user_id_by_session_v2",
            ),
            (
                "SELECT auth_delete_session_by_token($1)",
                "auth_delete_session_by_token",
            ),
            (
                "SELECT * FROM auth_session_user_by_token_with_idle_timeout($1, $2, $3)",
                "auth_session_user_by_token_with_idle_timeout",
            ),
            (
                "SELECT * FROM auth_session_user_by_token_v2($1)",
                "auth_session_user_by_token_v2",
            ),
            ("INSERT INTO users (id) VALUES ($1)", "INSERT"),
            ("UPDATE users SET email = $1", "UPDATE"),
            ("DELETE FROM sessions WHERE id = $1", "DELETE"),
            ("WITH x AS (SELECT 1) SELECT * FROM x", "WITH"),
        ] {
            assert_eq!(query_tag(sql), expected, "{sql}");
        }
        let tag = query_tag("SELECT 'private_sql_value' FROM users");
        assert_eq!(tag, "SELECT");
        assert!(!tag.contains("private_sql_value"));
        let tag = query_tag("select lower_case_statement");
        assert!(!tag.contains("lower_case_statement"));
    }
}
