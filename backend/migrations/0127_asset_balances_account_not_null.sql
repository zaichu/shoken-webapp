-- asset_balances.account の NULL を禁止する(#2126-11)。本番の asset_balances_account_null が 0 であることを確かめた後に当てる。
-- 取り込みは口座区切り・見出しから必ず口座を付けるため、新規行は全て NOT NULL になる。
-- VALIDATE 済みの CHECK があるため SET NOT NULL は表の走査をしない。
SET LOCAL lock_timeout = '5s';

ALTER TABLE public.asset_balances
    ADD CONSTRAINT asset_balances_account_check CHECK (account IS NOT NULL) NOT VALID;

ALTER TABLE public.asset_balances
    VALIDATE CONSTRAINT asset_balances_account_check;

ALTER TABLE public.asset_balances
    ALTER COLUMN account SET NOT NULL;
