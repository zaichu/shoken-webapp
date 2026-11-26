-- contract: content_hash の連結式は `|` 区切りのため、区切り文字を含む異なる明細が
-- 同じハッシュになり得る (#2290。例: 銘柄コード `1234|A`+銘柄名 `B` と `1234`+`A|B`)。
-- 新式 `md5((ARRAY[...])::text)` は配列文字列表現が可逆のため衝突しない。
-- 既存行は新式で再計算する (新テーブルなし)。`occurrence_index` は据え置く:
-- 冪等性は `batch_occurrence_index > existing_count` の件数比較で保たれるため、
-- 衝突でずれた旧 index が残っても再取込で増えない。
-- デプロイは migration→Worker の順のため、窓間で旧 Worker が書いた旧ハッシュ行は
-- 次回再取込で別物と見なされ得る (手動 CSV 取込の短時間窓のみ)。
SET LOCAL lock_timeout = '5s';

UPDATE public.dividends SET
    content_hash = md5((ARRAY[
        settlement_date::text, product, account, security_code, security_name,
        unit_price::text, shares::text, dividends_before_tax::text,
        taxes::text, net_amount_received::text
    ])::text);

UPDATE public.domestic_stocks SET
    content_hash = md5((ARRAY[
        trade_date::text, settlement_date::text, security_code, security_name, account,
        shares::text, asked_price::text, proceeds::text, purchase_price::text,
        realized_profit_and_loss::text, taxes::text,
        realized_profit_and_loss_after_tax::text
    ])::text);

UPDATE public.mutualfunds SET
    content_hash = md5((ARRAY[
        trade_date::text, settlement_date::text, fund_name, COALESCE(dividends, ''), account,
        shares::text, exchange_rate::text, cancellation_unit_price_yen::text,
        cancellation_amount_yen::text, average_acquisition_price_yen::text,
        realized_profit_and_loss::text, taxes::text,
        realized_profit_and_loss_after_tax::text
    ])::text);
