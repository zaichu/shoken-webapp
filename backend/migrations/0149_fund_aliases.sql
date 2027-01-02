SET LOCAL lock_timeout = '5s';

CREATE TABLE public.fund_aliases (
    alias_key text PRIMARY KEY,
    current_name text NOT NULL,
    source_url text NOT NULL
);

COMMENT ON TABLE public.fund_aliases IS '投資信託の集計用の名称対応表(共有)';
COMMENT ON COLUMN public.fund_aliases.alias_key IS 'fund_name_normalize で正規化した別名';
COMMENT ON COLUMN public.fund_aliases.current_name IS '集計時に表示する現名称';
COMMENT ON COLUMN public.fund_aliases.source_url IS '同一ファンドと確認した公式のお知らせ';

ALTER TABLE public.fund_aliases ENABLE ROW LEVEL SECURITY;
CREATE POLICY app_worker_shared_read ON public.fund_aliases
    FOR SELECT TO app_worker, app_restricted USING (true);
GRANT SELECT ON public.fund_aliases TO app_worker, app_restricted;

INSERT INTO public.fund_aliases (alias_key, current_name, source_url)
SELECT public.fund_name_normalize(alias),
       '楽天・シュワブ・高配当株式・米国ファンド(四半期決算型)(楽天・SCHD)',
       'https://www.rakuten-sec.co.jp/web/info/info20250523-02.html'
FROM (VALUES
    ('楽天・高配当株式・米国ファンド(四半期決算型)'),
    ('楽天・シュワブ・高配当株式・米国ファンド(四半期決算型)'),
    ('楽天・シュワブ・高配当株式・米国ファンド(四半期決算型)(楽天・SCHD)')
) AS names(alias);
