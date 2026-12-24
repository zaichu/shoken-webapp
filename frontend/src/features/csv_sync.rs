mod delete;
mod guard;
mod import;
mod port;
#[cfg(test)]
mod tests;
mod view;

pub(crate) use import::with_csv_extension;
pub(crate) use view::CsvSyncBody;

use crate::csv_input;
use crate::features::asset_balance;
use crate::features::receipts::{self, ReceiptsTab};
use crate::support::csv_flow::CsvChunking;
use crate::ui::labels;
use leptos::prelude::*;

pub(crate) use shared::csv_kind_stats::CsvKind;

#[derive(Clone, Copy)]
struct CsvKindDef {
    request: &'static str,
    label: &'static str,
    marker: Option<&'static str>,
    required: &'static [&'static str],
    format: &'static str,
    preview_path: &'static str,
    import_path: &'static str,
    count_path: Option<&'static str>,
    chunking: CsvChunking,
    replace: bool,
    receipts_tab: Option<ReceiptsTab>,
}

const CSV_KIND_TABLE: [CsvKindDef; 5] = [
    CsvKindDef {
        request: "assetbalance",
        label: labels::CSV_KIND_STOCK_BALANCE,
        marker: Some(csv_input::COLUMN_SECURITY_CODE),
        required: &[
            csv_input::COLUMN_SECURITY_CODE,
            csv_input::COLUMN_SECURITY_NAME,
            csv_input::COLUMN_HOLDING_QUANTITY,
        ],
        format: labels::CSV_FORMAT_ASSET_BALANCE,
        preview_path: asset_balance::PREVIEW_PATH,
        import_path: asset_balance::IMPORT_PATH,
        count_path: Some(asset_balance::LIST_PATH),
        chunking: asset_balance::CSV_CHUNKING,
        replace: true,
        receipts_tab: None,
    },
    CsvKindDef {
        request: "fundbalance",
        label: labels::CSV_KIND_FUND_BALANCE,
        marker: Some(csv_input::COLUMN_FUND_KIND),
        required: &[
            csv_input::COLUMN_FUND_KIND,
            csv_input::COLUMN_FUND,
            csv_input::COLUMN_HOLDING_QUANTITY,
        ],
        format: labels::CSV_FORMAT_FUND_BALANCE,
        preview_path: asset_balance::FUND_PREVIEW_PATH,
        import_path: asset_balance::FUND_IMPORT_PATH,
        count_path: Some(asset_balance::FUND_LIST_PATH),
        chunking: asset_balance::FUND_CSV_CHUNKING,
        replace: true,
        receipts_tab: None,
    },
    CsvKindDef {
        request: "dividend",
        label: labels::DIVIDEND_AMOUNT,
        marker: Some(csv_input::COLUMN_PAYMENT_DATE),
        required: &[
            csv_input::COLUMN_PAYMENT_DATE,
            csv_input::COLUMN_ACCOUNT,
            csv_input::COLUMN_SECURITY,
        ],
        format: labels::CSV_FORMAT_DIVIDEND,
        preview_path: ReceiptsTab::Dividend.preview_path(),
        import_path: ReceiptsTab::Dividend.import_path(),
        count_path: None,
        chunking: receipts::chunking_for(ReceiptsTab::Dividend),
        replace: false,
        receipts_tab: Some(ReceiptsTab::Dividend),
    },
    CsvKindDef {
        request: "domesticstock",
        label: labels::CSV_KIND_STOCK_TRADE,
        marker: None,
        required: &[
            csv_input::COLUMN_TRADE_DATE,
            csv_input::COLUMN_SECURITY_CODE,
            csv_input::COLUMN_ACCOUNT,
        ],
        format: labels::CSV_FORMAT_DOMESTIC_STOCK,
        preview_path: ReceiptsTab::DomesticStock.preview_path(),
        import_path: ReceiptsTab::DomesticStock.import_path(),
        count_path: None,
        chunking: receipts::chunking_for(ReceiptsTab::DomesticStock),
        replace: false,
        receipts_tab: Some(ReceiptsTab::DomesticStock),
    },
    CsvKindDef {
        request: "mutualfund",
        label: labels::CSV_KIND_FUND_TRADE,
        marker: None,
        required: &[
            csv_input::COLUMN_TRADE_DATE,
            csv_input::COLUMN_FUND_NAME,
            csv_input::COLUMN_ACCOUNT,
        ],
        format: labels::CSV_FORMAT_MUTUAL_FUND,
        preview_path: ReceiptsTab::MutualFund.preview_path(),
        import_path: ReceiptsTab::MutualFund.import_path(),
        count_path: None,
        chunking: receipts::chunking_for(ReceiptsTab::MutualFund),
        replace: false,
        receipts_tab: Some(ReceiptsTab::MutualFund),
    },
];

const fn def(kind: CsvKind) -> CsvKindDef {
    CSV_KIND_TABLE[kind.index()]
}

pub(crate) trait CsvKindExt {
    fn request_value(self) -> &'static str;
    fn label(self) -> &'static str;
    fn receipts_tab(self) -> Option<ReceiptsTab>;
}

impl CsvKindExt for CsvKind {
    fn request_value(self) -> &'static str {
        def(self).request
    }

    fn label(self) -> &'static str {
        def(self).label
    }

    fn receipts_tab(self) -> Option<ReceiptsTab> {
        def(self).receipts_tab
    }
}

/// 拡張機能から受け取った CSV 本文(段階2の取り込みに渡す。画面には出さない)
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ReceivedCsv {
    pub(crate) kind: CsvKind,
    pub(crate) content: String,
    pub(crate) fetched_at: String,
}

/// 種類ごとの取得失敗
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FetchFailure {
    pub(crate) kind: CsvKind,
    pub(crate) reason: String,
    /// 失敗を区別するコード('file-access-disabled' など拡張機能の定義どおり)
    pub(crate) code: Option<String>,
}

/// 安全装置や確認で取り込まなかった理由。表示文言は labels の関数が引く
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SkipReason {
    /// 空または見出しだけでデータ行がない
    Empty,
    /// HTML を受け取った(エラーページ・ログイン画面など)
    Html,
    /// デコード失敗の置換文字を含む(文字化け)
    Mojibake,
    /// 見出し行または必須の列が見つからない
    Columns,
    /// 検証で有効な行が0件
    NoValidRows,
    /// 全件置換の対象で行エラーがある(そのまま置き換えると保存済み分が失われる)
    RowErrors,
    /// 件数激減の確認で取り込まない選択をした
    Declined,
    /// 保存済み件数を取れず激減の判定ができなかった
    CountUnknown,
}

impl SkipReason {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Empty => labels::CSV_SKIP_EMPTY,
            Self::Html => labels::CSV_SKIP_HTML,
            Self::Mojibake => labels::CSV_SKIP_MOJIBAKE,
            Self::Columns => labels::CSV_SKIP_COLUMNS,
            Self::NoValidRows => labels::CSV_SKIP_NO_VALID,
            Self::RowErrors => labels::CSV_SKIP_ROW_ERRORS,
            Self::Declined => labels::CSV_SKIP_DECLINED,
            Self::CountUnknown => labels::CSV_SKIP_COUNT_UNKNOWN,
        }
    }
}

/// 進行表示用の種類ごとの状態
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum KindStatus {
    Waiting,
    Fetching,
    Done {
        lines: usize,
    },
    Importing,
    Saving,
    /// 件数激減の確認を出して回答を待っている
    Confirming,
    Imported {
        result: crate::api::dto::CsvUploadResponse,
        fetched_at: String,
    },
    PartialFailure {
        errors: Vec<shared::csv_import::CsvRowError>,
        inserted: Option<usize>,
    },
    Skipped {
        reason: SkipReason,
    },
    Failed {
        reason: String,
    },
}

/// 件数激減の確認表示
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlungeConfirm {
    pub(crate) kind: CsvKind,
    /// 取り込もうとしている行数(検証を通った有効行)
    pub(crate) new_rows: usize,
    /// いま保存されている件数
    pub(crate) saved_rows: usize,
}

/// 取り込み段の画面状態
#[derive(Clone, Default)]
pub(crate) struct ImportProgress {
    /// 激減の確認待ち。回答で消える
    pub(crate) confirm: Option<PlungeConfirm>,
    /// 今回の実行で取り込めた種類。確認待ちで再開を分けても取りこぼさないよう溜める
    pub(crate) imported: Vec<CsvKind>,
}

/// 実行が終わったときに出す案内
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SyncNotice {
    /// 利用者が中止した。取得前の状態に戻してこの文言を出す
    Cancelled,
    /// どの拡張機能 ID にも接続できなかった(未導入・古い)
    Missing,
    /// {type:'error'} や通信切断の表示文言
    Error(String),
}

/// 進行・結果の画面状態。受け取った CSV 本文は表示に不要なので store が別に持つ
#[derive(Clone, Default)]
pub(crate) struct SyncState {
    pub(crate) running: bool,
    targets: Vec<CsvKind>,
    pub(crate) login_wait: bool,
    pub(crate) finished: bool,
    pub(crate) notice: Option<SyncNotice>,
    pub(crate) kinds: Vec<(CsvKind, KindStatus)>,
    pub(crate) failures: Vec<FetchFailure>,
    pub(crate) import: ImportProgress,
}

impl SyncState {
    fn initial() -> Self {
        Self {
            running: true,
            kinds: CsvKind::ALL
                .into_iter()
                .map(|kind| (kind, KindStatus::Waiting))
                .collect(),
            ..Self::default()
        }
    }

    fn set_kind(&mut self, kind: CsvKind, status: KindStatus) {
        // 実行前(未初期化)の状態へ来た応答は進行表示を持たないので無視する
        if let Some(slot) = self.kinds.get_mut(kind.index()) {
            *slot = (kind, status);
        }
    }

    /// ファイル取り込み開始時の準備。最新取得を一度も実行していないと
    /// kinds が空で set_kind が捨てられるため、必要なら Waiting で埋める。
    /// 実行中もここで立てて、別行の取り込みや最新取得の同時開始を抑える
    fn prepare_file_import(&mut self) {
        if self.kinds.is_empty() {
            self.kinds = CsvKind::ALL
                .into_iter()
                .map(|kind| (kind, KindStatus::Waiting))
                .collect();
        }
        self.running = true;
        self.finished = false;
        self.import.imported.clear();
        // 中止の案内は最新取得の開始でしか下りないため、行からの取り込みでも下ろす
        if self.notice == Some(SyncNotice::Cancelled) {
            self.notice = None;
        }
    }

    /// 「ファイルの URL へのアクセス」の案内を出すか
    pub(crate) fn needs_file_access_guide(&self) -> bool {
        self.failures
            .iter()
            .any(|failure| failure.code.as_deref() == Some("file-access-disabled"))
    }

    fn apply(&mut self, event: port::Event) {
        match event {
            port::Event::Progress {
                state,
                kind,
                reason,
            } => match state {
                port::ProgressState::LoginWait => self.login_wait = true,
                port::ProgressState::Fetching => {
                    self.login_wait = false;
                    if let Some(kind) = kind {
                        self.set_kind(kind, KindStatus::Fetching);
                    }
                }
                port::ProgressState::Completed => {
                    if let Some(kind) = kind {
                        self.set_kind(kind, KindStatus::Done { lines: 0 });
                    }
                }
                port::ProgressState::Failed => {
                    if let Some(kind) = kind {
                        self.set_kind(
                            kind,
                            KindStatus::Failed {
                                reason: reason.unwrap_or_default(),
                            },
                        );
                    }
                }
            },
            port::Event::Result { csvs, failures } => {
                self.finished = true;
                self.login_wait = false;
                // 取り込み・確認が残る間は実行中のままにして、連打で重複送信させない
                self.running = !csvs.is_empty();
                for csv in &csvs {
                    let lines =
                        crate::support::csv_flow::record_ranges(csv.content.as_bytes()).len();
                    self.set_kind(csv.kind, KindStatus::Done { lines });
                }
                for failure in &failures {
                    self.set_kind(
                        failure.kind,
                        KindStatus::Failed {
                            reason: failure.reason.clone(),
                        },
                    );
                }
                self.failures = failures;
            }
            port::Event::ErrorMessage(message) => {
                self.running = false;
                self.login_wait = false;
                self.notice = Some(SyncNotice::Error(message));
            }
            port::Event::Disconnected => {
                self.running = false;
                self.login_wait = false;
                self.notice = Some(SyncNotice::Error(labels::CSV_SYNC_DISCONNECTED.to_string()));
            }
            port::Event::Unavailable => {
                self.running = false;
                self.login_wait = false;
                self.notice = Some(SyncNotice::Missing);
            }
        }
    }
}

/// 「CSV 最新取得」の実行状態。App で context 提供し、ページをまたいで進行を見せる。
/// 受け取った CSV 本文は個人情報を含むためシグナルには保持せず、取り込みタスクと
/// 確認待ちの pending にだけ渡す(どちらも処理が終われば破棄される)
#[derive(Clone, Copy)]
pub(crate) struct CsvSyncStore {
    state: RwSignal<SyncState>,
    /// 実行中のポート接続。リセット・次の実行で切断するために保持する。
    /// JS オブジェクトを含み Send/Sync でないため LocalStorage のシグナルに置く
    active: RwSignal<Option<port::ActiveFetch>, LocalStorage>,
    /// 実行ごとの世代。リセット後に古い実行の応答が状態を書き換えないようにする
    epoch: RwSignal<u64>,
    /// 件数激減の確認待ち。回答で残りの取り込みを再開する
    pending: RwSignal<Option<import::PendingImport>, LocalStorage>,
    cancelled_imports: RwSignal<Vec<(u64, crate::session::Generation, CsvKind)>, LocalStorage>,
    /// 取り込み後の一覧再取得に使うページ状態とセッション世代
    pages: crate::app::PageStates,
    session: crate::session::SessionStore,
}

impl CsvSyncStore {
    pub(crate) fn new() -> Self {
        Self {
            state: RwSignal::new(SyncState::default()),
            active: RwSignal::new_local(None),
            epoch: RwSignal::new(0),
            pending: RwSignal::new_local(None),
            cancelled_imports: RwSignal::new_local(Vec::new()),
            pages: use_context::<crate::app::PageStates>().unwrap_or_default(),
            session: use_context::<crate::session::SessionStore>().unwrap_or_default(),
        }
    }

    pub(crate) fn running(&self) -> bool {
        self.state.with(|state| state.running)
    }

    pub(crate) fn importing(&self, kind: CsvKind) -> bool {
        self.state
            .with(|state| state.running && state.targets.contains(&kind))
            || self.awaiting_save(&[kind])
    }

    fn awaiting_save(&self, kinds: &[CsvKind]) -> bool {
        let generation = self.session.generation.get();
        self.cancelled_imports.with(|pending| {
            pending
                .iter()
                .any(|(_, session, kind)| *session == generation && kinds.contains(kind))
        })
    }

    pub(crate) fn pending_save_count(&self) -> usize {
        self.cancelled_imports.with(Vec::len)
    }

    pub(crate) fn import_blocked(&self, kinds: &[CsvKind]) -> bool {
        self.deleting(kinds) || self.awaiting_save(kinds)
    }

    pub(crate) fn file_import_blocked(&self, kind: CsvKind) -> bool {
        self.running() || self.import_blocked(&[kind])
    }

    pub(crate) fn csv_meta(&self, kind: CsvKind) -> crate::support::csv_flow::CsvTabState {
        if let Some(tab) = kind.receipts_tab() {
            return self.pages.receipts.with(|page| {
                page.as_ref()
                    .map_or_default(|(_, store)| store.csv_meta(tab))
            });
        }
        self.pages.asset_balance.with(|page| {
            page.as_ref().map_or_default(|(_, state)| match kind {
                CsvKind::AssetBalance => state.csv.csv_meta(),
                _ => state.csv.fund_csv_meta(),
            })
        })
    }

    pub(crate) fn deleting(&self, kinds: &[CsvKind]) -> bool {
        kinds.iter().any(|kind| self.csv_meta(*kind).deleting)
    }

    pub(crate) fn state(&self) -> SyncState {
        self.state.get()
    }

    /// ボタンの押下。拡張機能の取得中は前の取得を中止して新しく始める。
    /// 取り込み・確認待ちは残し、行の再取得で消さない
    pub(crate) fn start(&self) {
        self.start_kinds(&CsvKind::ALL);
    }

    /// 指定した1種類だけを取得する。行のメニューから呼ぶ
    pub(crate) fn start_kind(&self, kind: CsvKind) {
        self.start_kinds(&[kind]);
    }

    /// 行で選んだファイルをそのまま保存する。最新取得と同じ安全装置を通す
    pub(crate) fn import_file(&self, kind: CsvKind, file: web_sys::File) {
        if self.file_import_blocked(kind) {
            return;
        }
        self.epoch.update(|epoch| *epoch += 1);
        self.state.update(|state| {
            state.prepare_file_import();
            state.targets = vec![kind];
        });
        let epoch = self.epoch.get_untracked();
        let generation = self.session.generation.get_untracked();
        let store = *self;
        leptos::task::spawn_local(async move {
            import::import_single_file(store, epoch, generation, kind, file).await;
        });
    }

    fn start_kinds(&self, kinds: &[CsvKind]) {
        // 確認待ちの取り込みは残し、行の再取得で確認を消さない
        if self.pending.with_untracked(Option::is_some) || self.import_blocked(kinds) {
            return;
        }
        // 取り込み中の再取得は抑える。拡張機能の取得中だけ置き換える
        if self.running() && self.active.with_untracked(Option::is_none) {
            return;
        }
        self.stop_active();
        self.prepare_fetch(kinds);
        let epoch = self.epoch.get_untracked();
        let store = *self;
        match port::start(kinds, move |event| {
            if store.epoch.get_untracked() == epoch {
                store.apply(event);
            }
        }) {
            Some(active) => self.active.set(Some(active)),
            None => self.apply(port::Event::Unavailable),
        }
    }

    fn prepare_fetch(&self, kinds: &[CsvKind]) {
        self.epoch.update(|epoch| *epoch += 1);
        self.state.set(SyncState {
            targets: kinds.to_vec(),
            ..SyncState::initial()
        });
        self.pending.set(None);
    }

    /// 実行中の取得を取りやめる。接続を切って取得前に戻し、中止の案内を出す。
    /// 中止前に書き込みが終わっている場合があるため、完了時と同じく統計を取り直す。
    /// すでに保存された種類の一覧も取り直す(資産管理・取引明細が古いまま残らないように)
    pub(crate) fn cancel(&self) {
        if !self.running() {
            return;
        }
        let epoch = self.epoch.get_untracked();
        let generation = self.session.generation.get_untracked();
        let imported = self.state.with_untracked(|state| {
            for (kind, status) in &state.kinds {
                if matches!(status, KindStatus::Saving) {
                    self.cancelled_imports
                        .update(|pending| pending.push((epoch, generation, *kind)));
                }
            }
            state.import.imported.clone()
        });
        self.stop_active();
        self.epoch.update(|epoch| *epoch += 1);
        self.pending.set(None);
        self.state.set(SyncState {
            notice: Some(SyncNotice::Cancelled),
            finished: true,
            ..SyncState::default()
        });
        self.refresh_lists(&imported);
    }

    fn import_finished_after_cancel(
        &self,
        epoch: u64,
        generation: crate::session::Generation,
        kind: CsvKind,
    ) -> bool {
        let pending = self.cancelled_imports.try_update(|pending| {
            pending
                .iter()
                .position(|item| *item == (epoch, generation, kind))
                .map(|index| pending.remove(index))
                .is_some()
        });
        if pending != Some(true) || !self.session.is_current(generation) {
            return false;
        }
        self.refresh_lists(&[kind]);
        true
    }

    /// 実行をやめて初期状態に戻す(ログアウト時。表示中の結果も消す)
    pub(crate) fn reset(&self) {
        self.stop_active();
        self.cancelled_imports.update(Vec::clear);
        self.epoch.update(|epoch| *epoch += 1);
        self.state.set(SyncState::default());
        self.pending.set(None);
    }

    fn stop_active(&self) {
        if let Some(active) = self.active.try_update(Option::take).flatten() {
            active.disconnect();
        }
    }

    fn set_kind(&self, kind: CsvKind, status: KindStatus) {
        self.state.update(|state| state.set_kind(kind, status));
    }

    pub(crate) fn epoch(&self) -> u64 {
        self.epoch.get_untracked()
    }

    pub(crate) fn settle_imported_with_stats(&self, epoch: u64) {
        if self.epoch() != epoch || self.state.with_untracked(|state| state.running) {
            return;
        }
        self.state.update(|state| {
            for (_, status) in &mut state.kinds {
                match status {
                    KindStatus::Imported { .. } => *status = KindStatus::Waiting,
                    KindStatus::PartialFailure { inserted, .. } => *inserted = None,
                    _ => {}
                }
            }
        });
    }

    /// この実行とセッションがまだ有効か。リセット・次の実行・ユーザー切替のあとに
    /// 遅れて届いた旧タスクが状態を書き換えたり変更系リクエストを送らないようにする
    fn alive(&self, epoch: u64, generation: crate::session::Generation) -> bool {
        self.epoch.get_untracked() == epoch && self.session.is_current(generation)
    }

    /// 激減の確認待ちにして取り込みを止める。回答は answer_confirm で受ける。
    /// 実行世代が変わったあとに遅れて届いた確認は捨てる(前の実行の残り物を出さない)
    fn hold_confirm(&self, pending: import::PendingImport) {
        if !self.alive(pending.epoch, pending.generation) {
            return;
        }
        let kind = pending.csv.kind;
        let confirm = PlungeConfirm {
            kind,
            new_rows: pending.new_rows,
            saved_rows: pending.saved_rows,
        };
        self.pending.set(Some(pending));
        self.state.update(|state| {
            state.import.confirm = Some(confirm);
            state.set_kind(kind, KindStatus::Confirming);
        });
    }

    /// 激減の確認への回答。「はい」は件数判定を飛ばして同じ種類から、「いいえ」は
    /// その種類を取り込まず、どちらも残りの取り込みを続ける
    pub(crate) fn answer_confirm(&self, yes: bool) {
        if yes
            && self.pending.with_untracked(|pending| {
                pending
                    .as_ref()
                    .is_some_and(|item| self.deleting(&[item.csv.kind]))
            })
        {
            return;
        }
        let Some(pending) = self.pending.try_update(Option::take).flatten() else {
            return;
        };
        if !self.alive(pending.epoch, pending.generation) {
            return;
        }
        self.state.update(|state| state.import.confirm = None);
        let store = *self;
        let epoch = pending.epoch;
        let generation = pending.generation;
        if yes {
            let mut csvs = vec![pending.csv];
            csvs.extend(pending.rest);
            let confirmed = csvs[0].kind;
            leptos::task::spawn_local(async move {
                import::process(store, epoch, generation, csvs, Some(confirmed)).await;
            });
        } else {
            self.set_kind(
                pending.csv.kind,
                KindStatus::Skipped {
                    reason: SkipReason::Declined,
                },
            );
            leptos::task::spawn_local(async move {
                import::process(store, epoch, generation, pending.rest, None).await;
            });
        }
    }

    /// 全種類の処理が終わった。取り込めた種類の一覧を再取得し、実行中を解除する
    fn finish_import(&self) {
        let imported = self.state.with(|state| state.import.imported.clone());
        self.refresh_lists(&imported);
        self.state.update(|state| {
            state.running = false;
            // ファイル取り込みの完了でも統計を取り直す(最新取得は Result イベントで立つ)
            state.finished = true;
        });
    }

    /// 取り込めた種類の一覧を取り直す。ページ未訪問のスロットは未生成なので何もしない
    fn refresh_lists(&self, imported: &[CsvKind]) {
        for kind in imported {
            if let (Some(tab), Some((_, store))) = (
                import::receipts_tab_of(*kind),
                self.pages.receipts.get_untracked(),
            ) {
                store.reload(tab);
            }
        }
        if let Some((_, state)) = self.pages.asset_balance.get_untracked() {
            if imported.contains(&CsvKind::AssetBalance) {
                state.load_stocks(self.session);
            }
            if imported.contains(&CsvKind::FundBalance) {
                state.load_funds(self.session);
            }
        }
    }

    fn apply(&self, event: port::Event) {
        let finish = matches!(
            event,
            port::Event::Result { .. }
                | port::Event::ErrorMessage(_)
                | port::Event::Disconnected
                | port::Event::Unavailable
        );
        // CSV 本文は表示状態に載せず、取り込みタスクへそのまま渡す
        let result_csvs = match &event {
            port::Event::Result { csvs, .. } => Some(csvs.clone()),
            _ => None,
        };
        self.state.update(|state| state.apply(event));
        if finish {
            self.stop_active();
        }
        if let Some(csvs) = result_csvs.filter(|csvs| !csvs.is_empty()) {
            let epoch = self.epoch.get_untracked();
            let generation = self.session.generation.get_untracked();
            let store = *self;
            leptos::task::spawn_local(async move {
                import::process(store, epoch, generation, csvs, None).await;
            });
        }
    }
}

pub(crate) fn use_csv_sync() -> CsvSyncStore {
    expect_context::<CsvSyncStore>()
}
