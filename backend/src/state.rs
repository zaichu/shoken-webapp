use std::sync::Arc;

use crate::config::Config;
use crate::db::Db;
use crate::services::auth::GoogleOAuthClient;

/// Workers 側で `wrangler secret` / `.dev.vars` / `[vars]` から解決するシークレット情報
#[derive(Clone, Debug)]
pub struct Secrets {
    pub jquants_api_key: Option<String>,
    pub google_client_id: Option<String>,
    pub google_client_secret: Option<String>,
    pub frontend_url: String,
    pub gmail_user: Option<String>,
    pub gmail_app_password: Option<String>,
    #[cfg(target_arch = "wasm32")]
    pub discord_admin_webhook: Option<String>,
}

impl Secrets {
    /// Workers 側のシークレット解決。`wrangler secret` / `.dev.vars` の値は
    /// `env.secret()` で、[vars] の値は `env.var()` で取れる
    #[cfg(target_arch = "wasm32")]
    // Worker のバインディングはネイティブの変異テストでは利用できない。
    #[cfg_attr(test, mutants::skip)]
    pub fn from_worker_env(env: &worker::Env) -> Result<Self, String> {
        fn get(env: &worker::Env, name: &str) -> Option<String> {
            env.secret(name)
                .ok()
                .map(|v| v.to_string())
                .or_else(|| env.var(name).ok().map(|v| v.to_string()))
        }
        let required = |name: &str| {
            get(env, name).ok_or_else(|| {
                format!(
                    "{name} が設定されていません（wrangler secret / .dev.vars を確認してください）"
                )
            })
        };
        Ok(Self {
            jquants_api_key: get(env, "JQUANTS_API_KEY"),
            google_client_id: Some(required("GOOGLE_CLIENT_ID")?),
            google_client_secret: Some(required("GOOGLE_CLIENT_SECRET")?),
            frontend_url: get(env, "FRONTEND_URL")
                .unwrap_or_else(|| "http://localhost:8081".to_string()),
            gmail_user: get(env, "GMAIL_USER"),
            gmail_app_password: get(env, "GMAIL_APP_PASSWORD"),
            discord_admin_webhook: env
                .secret("DISCORD_ADMIN_WEBHOOK")
                .ok()
                .map(|v| v.to_string()),
        })
    }
}

#[derive(Clone)]
pub struct AppState {
    pub pool: Db,
    pub secrets: Arc<Secrets>,
    /// 起動時に解決した実行設定
    pub config: Arc<Config>,
    /// 起動時に構築した Google OAuth クライアント（認証情報が揃わない場合は None）
    pub google_oauth: Option<GoogleOAuthClient>,
    /// J-Quants クライアント（JQUANTS_API_KEY 未設定なら None）。
    /// 取得経路は Worker 実装のみ存在し、ホスト側では常に None 相当として扱う
    pub jquants_client: Option<crate::services::jquants::JQuantsClient>,
}
