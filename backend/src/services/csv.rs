pub mod account_blocks;
pub mod pipeline;
pub mod stats;
pub mod util;

use crate::db::{self, Bind, Tx};
use crate::errors::ApiError;
use shared::csv_kind_stats::CsvKind;
use shared::value::UserId;

async fn record_import_success(
    tx: &mut Tx,
    user_id: UserId,
    kind: CsvKind,
) -> Result<(), ApiError> {
    db::query(
        "INSERT INTO csv_import_history (user_id, kind, last_imported_at)
         VALUES ($1, $2, statement_timestamp())
         ON CONFLICT (user_id, kind) DO UPDATE SET last_imported_at = EXCLUDED.last_imported_at",
        vec![Bind::from(user_id), Bind::from(kind.key())],
    )
    .execute(tx)
    .await?;
    Ok(())
}
