use std::collections::HashSet;
use std::future::Future;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use shared::value::RecordId;

use crate::api::dto::PaginatedSearchResponse;
use crate::api::{ApiClient, ApiError};

/// 一覧エンドポイントの取得上限。API の total が実データより大きい等の
/// 不整合でも必ず終了するためのページ数上限と、1 ページあたりの件数。
pub const LIST_PER_PAGE: usize = 1000;
pub const LIST_MAX_PAGES: usize = 100;

/// 検索対応の一覧 API を型で表す。
/// 一覧取得・ページ結合・切り詰め判定はすべて `fetch_all_pages` に集約する。
pub trait ListEndpoint {
    type Row: DeserializeOwned;
    type Summary: DeserializeOwned;

    const PATH: &'static str;
    const ID: fn(&Self::Row) -> &RecordId;
    const PER_PAGE: usize = LIST_PER_PAGE;
    const MAX_PAGES: usize = LIST_MAX_PAGES;
}

/// `fetch_all_pages` の返却。summary は先頭ページのものを採用する。
pub struct ListPage<T, S> {
    pub rows: Vec<T>,
    /// API の total。実際に取得できた行数(rows.len)とは一致しないことがある
    pub total: Option<usize>,
    pub inconsistent: bool,
    pub summary: Option<S>,
    pub truncated: bool,
}

/// 指定エンドポイントの一覧を全ページ取得する。
pub async fn fetch_all_pages<E: ListEndpoint>() -> Result<ListPage<E::Row, E::Summary>, ApiError> {
    self::fetch_all_pages_filtered::<E>(&[], E::MAX_PAGES, true).await
}

/// `extra` は毎ページに、全体集計の指定は必要な場合の先頭ページだけに付ける。
pub async fn fetch_all_pages_filtered<E: ListEndpoint>(
    extra: &[(&str, &str)],
    max_pages: usize,
    include_summary: bool,
) -> Result<ListPage<E::Row, E::Summary>, ApiError> {
    let extra: Vec<(String, String)> = extra
        .iter()
        .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
        .collect();
    let client = ApiClient::read_client();
    self::collect_consistent_pages(E::PER_PAGE, max_pages, E::ID, |page_no| {
        let client = client.clone();
        let extra = extra.clone();
        async move {
            let page = page_no.to_string();
            let per_page = E::PER_PAGE.to_string();
            let mut query = vec![("page", page.as_str()), ("per_page", per_page.as_str())];
            if include_summary && page_no == 1 {
                query.push(("include_summary", "true"));
            }
            for (key, value) in &extra {
                query.push((key.as_str(), value.as_str()));
            }
            client
                .get_json::<PaginatedSearchResponse<E::Row, E::Summary>>(E::PATH, &query)
                .await
        }
    })
    .await
}

/// limit/offset 形式の一覧 API の `{ data }` だけを取り出す。
pub async fn fetch_data_vec<T: DeserializeOwned>(
    path: &str,
    query: &[(&str, &str)],
) -> Result<Vec<T>, ApiError> {
    #[derive(Deserialize)]
    #[serde(bound = "T: Deserialize<'de>")]
    struct DataVec<T> {
        #[serde(default)]
        data: Vec<T>,
    }
    ApiClient::read_client()
        .get_json::<DataVec<T>>(path, query)
        .await
        .map(|response| response.data)
}

/// 返却件数がページいっぱいなら次があるとみなす。
pub const fn page_is_full(len: usize, page_size: usize) -> bool {
    len == page_size
}

/// 読み込み済み件数が総件数より少ないときだけ出す。
/// 絞り込み直後の読み込み中・失敗中は旧結果の件数で出さない
/// (押すと新条件の続きを旧一覧に混ぜるため)。
pub fn has_more_by_total(ready: bool, loaded: usize, total: Option<i64>) -> bool {
    ready
        && total.is_some_and(|total| {
            i128::try_from(loaded).is_ok_and(|loaded| loaded_count_is_below_total(loaded, total))
        })
}

pub(crate) fn loaded_count_is_below_total(loaded: i128, total: i64) -> bool {
    usize::try_from(loaded).map_or_else(
        |_| false,
        |loaded| i64::try_from(loaded).unwrap_or(i64::MAX) < total,
    )
}

pub(crate) async fn collect_consistent_pages<T, S, Fut>(
    per_page: usize,
    max_pages: usize,
    id: fn(&T) -> &RecordId,
    fetch_page: impl Fn(usize) -> Fut,
) -> Result<ListPage<T, S>, ApiError>
where
    Fut: Future<Output = Result<PaginatedSearchResponse<T, S>, ApiError>>,
{
    let mut retried = false;
    loop {
        let mut page = self::collect_list_pages(per_page, max_pages, &fetch_page).await?;
        let mut ids = HashSet::new();
        page.inconsistent |= page.rows.iter().any(|row| !ids.insert(id(row)));
        if !page.inconsistent {
            return Ok(page);
        }
        if retried {
            let mut seen = HashSet::new();
            page.rows.retain(|row| seen.insert(id(row).clone()));
            page.summary = None;
            return Ok(page);
        }
        retried = true;
    }
}

/// API は 1 ページあたり最大 `per_page` 件しか返さないため、
/// 返却件数が `per_page` 未満のページ(=末尾)まで逐次取得して 1 つの Vec に結合する。
pub(crate) async fn collect_list_pages<T, S, Fut>(
    per_page: usize,
    max_pages: usize,
    fetch_page: impl Fn(usize) -> Fut,
) -> Result<ListPage<T, S>, ApiError>
where
    Fut: Future<Output = Result<PaginatedSearchResponse<T, S>, ApiError>>,
{
    let mut rows = Vec::new();
    let mut total = None;
    let mut total_changed = false;
    let mut summary = None;
    let mut page_no = 1;
    loop {
        let page = fetch_page(page_no).await?;
        if page_no == 1 {
            summary = page.summary;
        }
        let last_len = page.data.len();
        rows.extend(page.data);
        let page_total =
            (page.total >= 0).then(|| usize::try_from(page.total).unwrap_or(usize::MAX));
        total_changed |= page_no > 1 && total != page_total;
        total = page_total.or(total);
        // `total` が取得済み件数以下なら、ちょうど `per_page` 件で終わる場合の
        // 空振りリクエストを省いて打ち切る。`total` が実データより大きい等の
        // API 不整合で終端に達しない場合に備え、`max_pages` を上限とする。
        let has_more = last_len >= per_page && total.is_none_or(|total| rows.len() < total);
        if !has_more || page_no >= max_pages {
            let truncated = page_no >= max_pages && has_more;
            return Ok(ListPage {
                total,
                inconsistent: total_changed
                    || (!truncated && total.is_some_and(|total| total != rows.len())),
                truncated,
                rows,
                summary,
            });
        }
        page_no += 1;
    }
}

#[cfg(test)]
pub(crate) mod tests;
