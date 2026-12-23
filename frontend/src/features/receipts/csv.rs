use crate::features::receipts::ReceiptsTab;
use crate::support::csv_flow::CsvChunking;

const CSV_CHUNKING: CsvChunking = CsvChunking {
    header_lines: 1,
    import_chunked: true,
    preview_chunked: true,
    header_marker: None,
};

/// backend の配当CSVは表題行つき形式に対応するため見出しを自動検出する。
/// 分割送信の前置行も同じ規則でファイルごとに求める
pub const fn chunking_for(tab: ReceiptsTab) -> CsvChunking {
    CsvChunking {
        header_marker: tab.csv_header_marker(),
        ..CSV_CHUNKING
    }
}
