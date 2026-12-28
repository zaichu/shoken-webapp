// 撮影用の架空データ。実保有データ・本番の接続情報は使わない。
// 列の折り返し・桁のそろえ・スクロール時の挙動を確かめるため、
// 長い名前・2桁の月・複数口座・小数を含む行を 30 件以上用意する。
// 銘柄コードは 9900 番台の架空番号、金額は規則的な値にする。
//
// 保有口数・株数は同じ添字の行で揃える(資産管理・取引明細・ホームの数字が矛盾しない)。

const STOCK_NAMES = [
  '架空自動車',
  '架空エレクトロニクス',
  '架空精密機器',
  '架空食品工業',
  '架空化学工業',
  '架空鉄鋼',
  '架空銀行',
  '架空証券',
  '架空損害保険',
  '架空不動産',
  '架空建設工業',
  '架空海運',
  '架空航空',
  '架空鉄道',
  '架空電力',
  '架空通信網',
  '架空ソフトウェア',
  '架空半導体',
  '架空電機',
  '架空機械',
  '架空資源',
  '架空石油開発',
  '架空製薬',
  '架空卸売業',
  '架空小売業',
  '架空商業施設',
  '架空物流',
  '架空広告代理',
  '架空出版',
  '架空教育サービス',
  '架空情報サービス',
  '架空環境技術',
  '架空再生可能エネルギー',
  '架空バイオテクノロジー',
  '架空グローバル先端素材ソリューションホールディングス',
  '架空先端産業技術研究開発機構',
];

export const FUND_NAMES = [
  '架空・世界革新テクノロジー株式インデックスファンド＜購入・換金手数料なし＞',
  '架空インデックスファンドB号',
  '架空先進地域医療介護サービスファンド',
  '架空世界株インデックスファンド',
  '架空国内株式アクティブファンド',
  '架空高利回り短期債券ファンド',
  '架空株式市場インデックスファンド',
  '架空REITインデックスファンド',
  '架空インフラストラクチャファンド',
  '架空環境技術成長ファンド',
  '架空新興国株式ファンド',
  '架空グローバル株式アクティブファンド',
  '架空配当成長ファンド',
  '架空中小型株ファンド',
  '架空債券インデックスファンド',
  '架空年金これからファンド',
  '架空健康医療テーマファンド',
  '架空食品分野ファンド',
  '架空医療改革テーマファンド',
  '架空不動産的直接保有ファンド',
  '架空株式中長期成長ファンド',
  '架空グローバル債券ファンド',
  '架空宇宙開発テーマファンド',
  '架空DXテーマファンド',
  '架空自治体債ファンド',
  '架空先端サービス株ファンド',
  '架空成長株集中ファンド',
  '架空高配当株式ファンド',
  '架空エネルギートランジションファンド',
  '架空長期水池ファンド',
  '架空インデックスファンドA号',
  '架空グローバル先端素材ソリューションホールディングス関連ファンド',
  '架空環境技術・再生可能エネルギーセクターファンド',
  '架空先端産業技術研究開発機構テーマファンド',
  '架空人生設計・長期安全感・資産形成ファンド',
  '架空定期預金型ファンド',
];

const ACCOUNTS = [
  '特定',
  '一般',
  'NISA成長投資枠',
  'NISAつみたて投資枠',
  '旧NISA',
  '特定・一般',
];

const DIVIDEND_PRODUCTS = ['国内株式', '特別利益分配金', '中間分配金'];

function performanceHolding(account, shares, unitPrice, gain, priceAsOf = '2026-12-09', perUnits = 1) {
  const market = unitPrice === null ? null : (shares * unitPrice) / perUnits;
  return {
    account,
    shares,
    unit_price: unitPrice,
    market_value: market,
    purchase_amount: (market ?? 100000) - gain,
    price_as_of: unitPrice === null ? null : priceAsOf,
  };
}

// 売却済み・価格なし・同じ銘柄の複数口座・口座未確定の配当・桁の多い投信を混ぜる
export function securityPerformance(year) {
  const row = (account, fields) => ({
    kind: 'domestic_stock',
    account,
    net_dividends: 0,
    return_of_capital: 0,
    gross_sales: null,
    realized_pnl: 0,
    sale_taxes: 0,
    holdings: [],
    ...fields,
  });
  const stocks = STOCK_NAMES.map((security_name, index) => {
    const account = ACCOUNTS[index % 5];
    const realized = index === 1 ? -4000 : [5, 11, 14, 17].includes(index) ? 31000 : null;
    const net = index % 5 && (index <= 18 || index === 32) ? 500 * (index + 1) : 0;
    return row(account, {
      period: year === '2026' && (realized !== null || net) ? {
        realized_pnl_after_tax: realized, net_dividends: net, return_of_capital: 0,
      } : undefined,
      security_code: String(9901 + index),
      security_name,
      net_dividends: index % 5 === 0 ? 0 : 1000 * (index + 1),
      gross_sales: index % 3 === 0 ? null : 200000,
      realized_pnl: index % 3 === 0 ? 0 : 2000 * (index - 8),
      holdings: index % 7 === 5
        ? []
        : [performanceHolding(account, 100 * (index + 1), index === 3 ? null : 1000 + index * 12.5,
          3000 * (index - 8), index === 35 ? '2026-11-30' : undefined)],
    });
  });
  const first = { security_code: '9901', security_name: STOCK_NAMES[0] };
  const funds = FUND_NAMES.slice(0, 5).map((security_name, index) => row(ACCOUNTS[index % 4], {
    kind: 'mutual_fund',
    security_code: null,
    security_name,
    net_dividends: index === 1 ? 5000 : 0,
    return_of_capital: index === 1 ? 2000 : 0,
    holdings: [performanceHolding(ACCOUNTS[index % 4], 100000 * (index + 1), 18200 + index * 1200,
      4000 * (index - 2), '2026-12-08', 10000)],
  }));
  return {
    account_rows: [
      ...stocks,
      row('NISA成長投資枠', { ...first, holdings: [performanceHolding('NISA成長投資枠', 200, 1000, -48000)] }),
      row(null, {
        ...first, net_dividends: 2400,
        period: year === '2026' ? { realized_pnl_after_tax: null, net_dividends: 1500, return_of_capital: 0 } : undefined,
      }),
      ...funds,
      row('特定', {
        kind: 'mutual_fund',
        security_code: null,
        security_name: FUND_NAMES[5],
        net_dividends: 130000,
        gross_sales: 500000,
        realized_pnl: 200000,
        sale_taxes: 30000,
        holdings: [performanceHolding('特定', 1000000000, 12345, -60000, '2026-12-08', 10000)],
      }),
    ],
    available_years: [2026, 2025, 2024],
    selected_year_tax: year === '2026' ? { year: 2026, realized_pnl: 141512, dividends: 80000 } : undefined,
    current_year_taxable_realized_pnl: 141512,
    current_year_taxable_dividends: 80000,
    next_year_taxable_realized_pnl: 0,
    next_year_taxable_dividends: 0,
  };
}

// 小数点以下を持つ金額を作る。列の中の桁がそろうことを確かめるため
function decimal(base, step, digits = 2) {
  return Number((base + step).toFixed(digits));
}

function taxOf(amount) {
  return Number(Math.floor(amount * 0.20315).toFixed(2));
}

// 国内株式の税額は backend と同じ仕様(特定口座のプラスの損益だけ課税)にする。
// 口座と税額が食い違うと、絞り込み中の帯(画面側で日次に再計算)と行の数字が合わなくなる
function domesticTaxes(account, realizedProfitAndLoss) {
  if (!account.includes('特定') || !(realizedProfitAndLoss > 0)) {
    return 0;
  }
  return taxOf(realizedProfitAndLoss);
}

// 2桁の月(10・11・12)を含む日付を作る
function settlementDate(index, year = 2026) {
  const month = (index % 12) + 1;
  const day = ((index * 7) % 27) + 1;
  return `${year}-${String(month).padStart(2, '0')}-${String(day).padStart(2, '0')}`;
}

// 同一の添字の行が同じ保有数・同じ取得単価を持つようにする
function stockShares(index) {
  if (index >= 34) return 1200 + (index - 34) * 100;
  return 20 + index * 2;
}

function fundShares(index) {
  if (index >= 30) return 2000000 + (index - 30) * 100000;
  return 20000 + index * 2000;
}

export function assetBalances() {
  const rows = STOCK_NAMES.map((security_name, index) => {
    const shares = stockShares(index);
    const extremePrice = index === 35;
    const average_purchase_price = extremePrice ? 19706.78 : decimal(1500, index * 20);
    const current_price = extremePrice ? 19806.78 : index === 0 ? average_purchase_price - 100 : decimal(1550, index * 21);
    const daily_change = decimal(index % 3 === 0 ? -25 : 20, index * 0.35);
    return {
      id: `asset-balance-${index + 1}`,
      security_code: String(9901 + index),
      security_name,
      account: index % 7 === 3 ? null : ACCOUNTS[index % ACCOUNTS.length],
      shares,
      average_purchase_price,
      total_purchase_amount: Number((shares * average_purchase_price).toFixed(2)),
      current_price,
      daily_change,
      price_as_of: '2026-10-20',
      // 前日終値が無い行(上場直後など)の「—」表示を見る
      prev_close: index % 11 === 5 ? null : Number((current_price - daily_change).toFixed(2)),
      created_at: '2026-01-01T00:00:00Z',
      updated_at: '2026-01-01T00:00:00Z',
    };
  });
  // 集計は画面と同じ計算式で作る
  // (評価額=現在値×株数、前日比=前日比×株数、前日終値が無い行は前日比から除く)
  const priced = rows.filter((row) => row.prev_close !== null);
  const sum = (rows_, key) => Number(rows_.reduce((total, row) => total + row[key], 0).toFixed(2));
  const market = rows.reduce((total, row) => total + row.shares * row.current_price, 0);
  const daily = priced.reduce((total, row) => total + row.daily_change * row.shares, 0);
  return {
    rows,
    summary: {
      total_market_value: Number(market.toFixed(2)),
      total_purchase_amount: sum(rows, 'total_purchase_amount'),
      total_daily_change: Number(daily.toFixed(2)),
      priced_market_value: Number(market.toFixed(2)),
      priced_purchase_amount: sum(rows, 'total_purchase_amount'),
      has_missing_daily_change: rows.length !== priced.length,
    },
  };
}

export function fundBalances() {
  const rows = FUND_NAMES.map((fund_name, index) => {
    const shares = fundShares(index);
    const average_purchase_price = index === 0 ? 19706.78 : decimal(9000, index * 100);
    const base_price = index === 0 ? average_purchase_price - 500 : decimal(9500, index * 110);
    const market_value = Number(((shares * base_price) / 10000).toFixed(2));
    const total_purchase_amount = Number(((shares * average_purchase_price) / 10000).toFixed(2));
    const profit_loss = Number((market_value - total_purchase_amount).toFixed(2));
    return {
      id: `fund-balance-${index + 1}`,
      fund_name,
      account: ACCOUNTS[index % ACCOUNTS.length],
      dividends_course: index % 3 === 0 ? '受取型' : '再投資型',
      shares,
      average_purchase_price,
      total_purchase_amount,
      base_price,
      base_price_day_change: decimal(index % 4 === 0 ? -95 : 80, index * 1.25),
      base_price_month_change: decimal(index % 5 === 0 ? -260 : 210, index * 3.5),
      market_value,
      profit_loss,
      profit_loss_rate: Number(((profit_loss / total_purchase_amount) * 100).toFixed(2)),
      total_return: index % 6 === 0 ? null : Number((profit_loss * 1.2).toFixed(2)),
      price_as_of: '2026-10-20',
      price_source: index % 2 === 0 ? 'api' : 'csv',
      nav_is_latest: true,
      expected_nav_date: null,
      created_at: '2026-01-01T00:00:00Z',
      updated_at: '2026-01-01T00:00:00Z',
    };
  });
  // 前日比は「基準価額(前日比)×保有口数÷10000」の合計
  const daily_change = rows.reduce(
    (total, row) => total + (row.shares * row.base_price_day_change) / 10000,
    0,
  );
  const sum = (key) => Number(rows.reduce((total, row) => total + row[key], 0).toFixed(2));
  return {
    rows,
    summary: {
      total_market_value: sum('market_value'),
      total_purchase_amount: sum('total_purchase_amount'),
      total_daily_change: Number(daily_change.toFixed(2)),
      latest_nav_count: rows.length,
      pending_nav_count: 0,
      nav_status: {
        updated_at: '2026-10-20 18:05',
        // 対象+対象外=全件になるよう、取得数は api 由来のファンド数に合わせる
        fetched_count: rows.filter((row) => row.price_source === 'api').length,
        failed_count: 0,
        fund_count: rows.length,
        failure_reason: null,
      },
    },
  };
}

// 配当。ホームの累計グラフを比較しやすい月別分布にする
export function dividends(year = 2026) {
  const current = [0, 1800, 21500, 2600, 1400, 34200, 2300, 0, 17800, 2900, 1100, null];
  const previous = [0, 1500, 18200, 2100, 1200, 29800, 2000, 0, 15200, 2500, 900, 27600];
  const amounts = year === 2026 ? current : previous;
  const rows = amounts.flatMap((net_amount_received, monthIndex) => {
    if (net_amount_received === null || net_amount_received === 0) return [];
    const chunks = monthIndex === 2 || monthIndex === 5 || monthIndex === 8 || monthIndex === 11 ? 5 : 3;
    let allocatedNet = 0;
    return Array.from({ length: chunks }, (_, chunkIndex) => {
      const account = chunkIndex === 0 ? 'NISA成長投資枠' : '特定';
      const securityIndex = monthIndex === 10 && chunkIndex === chunks - 1
        ? 34
        : (monthIndex * chunks + chunkIndex) % STOCK_NAMES.length;
      const isLast = chunkIndex === chunks - 1;
      const net = isLast
        ? Number((net_amount_received - allocatedNet).toFixed(2))
        : Number((net_amount_received / chunks).toFixed(2));
      allocatedNet = Number((allocatedNet + net).toFixed(2));
      const gross = account === '特定' ? Number((net / (1 - 0.20315)).toFixed(2)) : net;
      const taxes = Number((gross - net).toFixed(2));
      return {
        id: `dividend-${year}-${monthIndex + 1}-${chunkIndex + 1}`,
        settlement_date: `${year}-${String(monthIndex + 1).padStart(2, '0')}-15`,
        product: DIVIDEND_PRODUCTS[monthIndex % DIVIDEND_PRODUCTS.length],
        account,
        security_code: String(9901 + securityIndex),
        security_name: STOCK_NAMES[securityIndex],
        unit_price: gross,
        shares: 1,
        dividends_before_tax: gross,
        taxes,
        net_amount_received: net,
        created_at: `${year}-01-01T00:00:00Z`,
        updated_at: `${year}-01-01T00:00:00Z`,
      };
    });
  });
  const sum = (key) => Number(rows.reduce((total, row) => total + row[key], 0).toFixed(2));
  // API と同じく新しい順で返す
  rows.sort((a, b) => b.settlement_date.localeCompare(a.settlement_date));
  return {
    rows,
    summary: {
      total_dividends_before_tax: sum('dividends_before_tax'),
      total_taxes: sum('taxes'),
      total_net_amount_received: sum('net_amount_received'),
    },
  };
}

export function domesticStockTransactions() {
  const rows = STOCK_NAMES.map((security_name, index) => {
    const shares = stockShares(index);
    const asked_price = index === 0 ? decimal(1400, 0) : decimal(1750, index * 19);
    const purchase_price = decimal(1500, index * 18);
    const proceeds = Number((shares * asked_price).toFixed(2));
    const realized_profit_and_loss = Number((proceeds - shares * purchase_price).toFixed(2));
    const account = ACCOUNTS[index % ACCOUNTS.length];
    const taxes = index === 0 ? -500 : domesticTaxes(account, realized_profit_and_loss);
    return {
      id: `domestic-stock-${index + 1}`,
      trade_date: settlementDate(index),
      settlement_date: settlementDate(index + 2),
      security_code: String(9901 + index),
      security_name,
      account,
      shares,
      asked_price,
      proceeds,
      purchase_price,
      realized_profit_and_loss,
      taxes,
      realized_profit_and_loss_after_tax: Number((realized_profit_and_loss - taxes).toFixed(2)),
      created_at: '2026-01-01T00:00:00Z',
      updated_at: '2026-01-01T00:00:00Z',
    };
  });
  const sum = (key) => Number(rows.reduce((total, row) => total + row[key], 0).toFixed(2));
  return {
    rows,
    summary: {
      total_realized_profit_and_loss: sum('realized_profit_and_loss'),
      total_taxes: sum('taxes'),
      total_realized_profit_and_loss_after_tax: sum('realized_profit_and_loss_after_tax'),
    },
  };
}

export function mutualFundTransactions() {
  const rows = FUND_NAMES.map((fund_name, index) => {
    const shares = fundShares(index);
    const cancellation_unit_price_yen = decimal(9500, index * 105);
    const cancellation_amount_yen = Number(((shares * cancellation_unit_price_yen) / 10000).toFixed(2));
    const average_acquisition_price_yen = decimal(9000, index * 95);
    const realized_profit_and_loss = Number(
      (cancellation_amount_yen - (shares * average_acquisition_price_yen) / 10000).toFixed(2),
    );
    const taxes = taxOf(realized_profit_and_loss);
    return {
      id: `mutual-fund-${index + 1}`,
      trade_date: settlementDate(index),
      settlement_date: settlementDate(index + 2),
      fund_name,
      dividends: index % 3 === 0 ? '受取型' : '再投資型',
      account: ACCOUNTS[index % ACCOUNTS.length],
      shares,
      exchange_rate: 1,
      cancellation_unit_price_yen,
      cancellation_amount_yen,
      average_acquisition_price_yen,
      realized_profit_and_loss,
      taxes,
      realized_profit_and_loss_after_tax: Number((realized_profit_and_loss - taxes).toFixed(2)),
      created_at: '2026-01-01T00:00:00Z',
      updated_at: '2026-01-01T00:00:00Z',
    };
  });
  const sum = (key) => Number(rows.reduce((total, row) => total + row[key], 0).toFixed(2));
  return {
    rows,
    summary: {
      total_realized_profit_and_loss: sum('realized_profit_and_loss'),
      total_taxes: sum('taxes'),
      total_realized_profit_and_loss_after_tax: sum('realized_profit_and_loss_after_tax'),
    },
  };
}

// 銘柄検索の結果。1件だけ返す。株価は資産管理と同じ行から取り、
// 未保有でも見出しに現在値と前日比が出ることを確かめられるようにする
export function stock(code) {
  const target = code ?? '9901';
  const row = assetBalances().rows.find((candidate) => candidate.security_code === target);
  const current_price = row ? row.current_price : 1980.5;
  const prev_close = row ? row.prev_close : 1950.0;
  const price_as_of = row ? row.price_as_of : '2026-10-20';
  return {
    code: target,
    name: STOCK_NAMES[0],
    date: '2026-10-20',
    market_category: 'プライム',
    industry_category_33: '情報・通信業',
    industry_category_17: '情報通信・サービスその他',
    size_category: 'TOPIX Large70',
    current_price,
    prev_close,
    price_as_of,
  };
}

// 保有銘柄の1株配当の見積もり
export function dividendEstimates() {
  return {
    items: STOCK_NAMES.map((_, index) => {
      const perShare = index === 34 ? 50 : index === 35 ? 40 : 0;
      return {
        security_code: String(9901 + index),
        dividend_per_share: perShare,
        status: perShare > 0 ? 'ok' : 'zero',
      };
    }),
  };
}

export const MOCK_USER = {
  id: '00000000-0000-0000-0000-000000000010',
  email: 'test@example.com',
  name: 'テストユーザー',
};
