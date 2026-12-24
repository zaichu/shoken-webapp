# DB バックアップ

毎日、GitHub Actions の artifact に暗号化したバックアップを **30日間** 保存する。復元には、戻したい日の artifact 1個と別途保管した age の秘密鍵を使う。

## 仕組み

- `.github/workflows/db-backup.yml` が毎日 JST 03:00 (UTC 18:00) と手動 (`workflow_dispatch`) で実行する
- `scripts/db-backup.sh` が次の2ファイルを作り、同じ artifact に入れる。どちらも標準出力をパイプで gzip に渡し、同じ age 公開鍵で暗号化する
  - `db-backup-<日時>.sql.gz.age` は `pg_dump --schema=public` の出力。定義・データ・所有者・権限と `_sqlx_migrations` を含む。Supabase の auth・storage・realtime・vault などの管理用スキーマは含めない
  - `db-backup-<日時>.roles.sql.gz.age` は `pg_dumpall --roles-only --no-role-passwords` の出力。クラスタのロール定義と所属を含み、パスワードとそのハッシュは含めない
- 平文の dump を artifact・ログ・キャッシュ・リポジトリに出さない。暗号化できなければ失敗する
- 公開鍵は `.github/backup-recipient.txt` (age の公開鍵 1 行)。秘密鍵はリポジトリにも CI にも置かない
- 公開鍵のファイルが無い・空・形式が違うときは、バックアップせずに失敗する
- 接続は `secrets.BACKUP_DATABASE_URL` を優先し、未登録なら `secrets.DATABASE_URL` を使う。値は backup ステップの `env: DB_ADMIN_URL` だけで渡す。接続情報が混ざり得るため、両コマンドのエラーは固定の文言に置き換える
- `pg_dump` と `pg_dumpall` は PostgreSQL 17 以上が必要 (Supabase が 17)。PGDG の apt で `postgresql-client-17` を入れる

## 秘密鍵の保管

- ユーザーが保管する。失くすと復元できない
- 秘密鍵をリポジトリ・CI・artifact に入れない

## 復元手順

1. GitHub Actions の **DB Backup** で、戻したい時点の成功した実行から `db-backup-<実行ID>` をダウンロードする。展開して、同じ日時の暗号化ファイル2個があることを確認する。元DBへの接続は不要。
2. 復元先に新規の PostgreSQL 17 クラスタと空の DB を用意する。ロールはクラスタ全体に反映されるため、既存サービスと共有しない。以下は初期管理ロールが `postgres` の環境で、復元先のスーパーユーザーとして実行する。マイグレーションは先に適用しない。
3. 展開したディレクトリで、`PREFIX` をファイル名の日時まで、`IDENTITY` を秘密鍵のパス、`DEST` を復元先への接続文字列に設定し、Bash で実行する。既存の `postgres` は作成・変更せず、ロールの所属と権限は復元する。

```bash
set -euo pipefail
: "${PREFIX:?}" "${IDENTITY:?}" "${DEST:?}"

psql -X -v ON_ERROR_STOP=1 "$DEST" \
  -c "CREATE EXTENSION citext WITH SCHEMA public" \
  -c "CREATE EXTENSION pg_trgm WITH SCHEMA public" \
  -c "CREATE EXTENSION pgcrypto WITH SCHEMA public"

age -d -i "$IDENTITY" "$PREFIX.roles.sql.gz.age" | gzip -dc \
  | grep -vE '^(CREATE ROLE postgres;|ALTER ROLE postgres )' \
  | psql -X -q -v ON_ERROR_STOP=1 "$DEST"

age -d -i "$IDENTITY" "$PREFIX.sql.gz.age" | gzip -dc \
  | sed '1,/^CREATE SCHEMA public;$/s/^CREATE SCHEMA public;$/CREATE SCHEMA IF NOT EXISTS public;/' \
  | psql -X -q -v ON_ERROR_STOP=1 "$DEST"
```

4. 復元先の `psql` で public の各テーブルの件数を確認する。アプリを接続する前に、必要なログインロールに新しいパスワードを設定する。例えば `app_worker` には対話式の `\password` を使う。

```sql
SELECT format('SELECT %L AS table_name, count(*) FROM public.%I', tablename, tablename)
FROM pg_tables WHERE schemaname = 'public' ORDER BY tablename
\gexec
\password app_worker
```

## Supabase 側の準備

- `pg_dump` に PostgreSQL 17 以上のクライアントを使う (PGDG の apt で `postgresql-client-17`)
- `BACKUP_DATABASE_URL` 未登録時は `DATABASE_URL` が backup に使われる。専用接続へ切り替える場合はユーザーが `BACKUP_DATABASE_URL` を GitHub secrets に登録する。接続先は同じ DB の Session pooler を使う

## 管理用接続への切り替え(ユーザーの作業)

アプリの Workers 接続 (`DATABASE_URL`) は変更しない。`BACKUP_DATABASE_URL` には `backup_operator` ロールでログインする接続文字列を登録する。`postgres` の接続文字列を登録すると、アプリと同じ強い資格情報を CI に保存することになり分離にならない。専用 secret が未登録なら既存 `DATABASE_URL` が使われる。

Supabase SQL Editor で DB owner として次を実行する。`backup_operator` のパスワードは SQL に書かず、Supabase Dashboard の Database Settings でこのログインロールに設定する。設定したパスワードの `backup_operator` 接続文字列を GitHub Actions の `BACKUP_DATABASE_URL` secret に登録する。pooler を使う場合もユーザー部分は `backup_operator` とする。ロールが既存なら作成文を飛ばし、属性と権限を確認する。

```sql
CREATE ROLE backup_operator LOGIN NOINHERIT NOSUPERUSER BYPASSRLS;
GRANT USAGE ON SCHEMA public TO backup_operator;
GRANT SELECT ON ALL TABLES IN SCHEMA public TO backup_operator;
GRANT SELECT ON ALL SEQUENCES IN SCHEMA public TO backup_operator;
ALTER DEFAULT PRIVILEGES FOR ROLE postgres IN SCHEMA public
  GRANT SELECT ON TABLES TO backup_operator;
ALTER DEFAULT PRIVILEGES FOR ROLE postgres IN SCHEMA public
  GRANT SELECT ON SEQUENCES TO backup_operator;
```

`backup_operator` は RLS と FORCE RLS を迂回して完全な dump を取るため `BYPASSRLS` を持つ一方、テーブル所有権や migration 権限は持たず、既存表・シーケンスへの SELECT だけを持つ。default privileges は各オブジェクトを作成するロールごとに必要である。マイグレーション接続が `MIGRATION_DATABASE_URL` の `migration_admin` なら、既存オブジェクトへの GRANT に加え、次を `migration_admin` として実行する。

```sql
ALTER DEFAULT PRIVILEGES FOR ROLE migration_admin IN SCHEMA public
  GRANT SELECT ON TABLES TO backup_operator;
ALTER DEFAULT PRIVILEGES FOR ROLE migration_admin IN SCHEMA public
  GRANT SELECT ON SEQUENCES TO backup_operator;
```

GitHub Actions は URL のログインロールで `pg_dumpall` と `pg_dump` を実行する。最初の手動実行で両方の書き出しが成功したことを確かめる。`BYPASSRLS` を持つ URL は Workers の Hyperdrive に設定しない。読み取り専用の `backup_operator` は復元には使わない。

## ローカルでの復元テスト

`backend/tests/db_backup.rs` は Docker の PostgreSQL 17 にダミーデータを入れ、専用ロールでバックアップを取る。元のコンテナを削除してから暗号化ファイル2個とテスト用の秘密鍵で別の空の DB に復元し、public の全テーブルの件数と `app_worker` の利用者トランザクションでの読み取りを確認する。ロールのパスワードと別スキーマのデータが復元されないこと、公開鍵が無い場合の失敗、移行ロールによるマイグレーションと FORCE RLS も確認する。

```bash
# Docker、psql 17、gzip、age、age-keygen を用意する
env RUSTC_WRAPPER=sccache cargo test -p backend --test db_backup -- --ignored
```
