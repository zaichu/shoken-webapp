use rust_decimal::Decimal;
use std::collections::HashMap;

// ブラウザーの localeCompare による照合順序を利用する。
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(
    inline_js = "export function receiptLocaleCompare(a, b) { return a.localeCompare(b); }"
)]
extern "C" {
    #[wasm_bindgen::prelude::wasm_bindgen(js_name = receiptLocaleCompare)]
    fn locale_compare_js(a: &str, b: &str) -> i32;
}

fn locale_compare(a: &str, b: &str) -> std::cmp::Ordering {
    #[cfg(target_arch = "wasm32")]
    {
        locale_compare_js(a, b).cmp(&0)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        a.cmp(b)
    }
}

#[derive(Debug, PartialEq)]
pub struct GroupSummary {
    pub filter: String,
    pub values: Vec<Decimal>,
    pub rows: Vec<usize>,
}

pub fn group_and_summarize<T>(
    data: &[T],
    key: impl Fn(&T) -> String,
    fields: &[fn(&T) -> Decimal],
    descending: bool,
) -> Vec<GroupSummary> {
    let mut groups: HashMap<String, (Vec<Decimal>, Vec<usize>)> = HashMap::new();
    for (index, row) in data.iter().enumerate() {
        let entry = groups
            .entry(key(row))
            .or_insert_with(|| (vec![Decimal::ZERO; fields.len()], Vec::new()));
        for (sum, field) in entry.0.iter_mut().zip(fields) {
            *sum += field(row);
        }
        entry.1.push(index);
    }
    let mut groups: Vec<_> = groups
        .into_iter()
        .map(|(filter, (values, rows))| GroupSummary {
            filter,
            values,
            rows,
        })
        .collect();
    groups.sort_by(|a, b| {
        if descending {
            locale_compare(&b.filter, &a.filter)
        } else {
            locale_compare(&a.filter, &b.filter)
        }
    });
    groups
}

#[cfg(test)]
mod tests;
