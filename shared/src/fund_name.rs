use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

// https://www.rakuten-sec.co.jp/web/info/info20250523-02.html
pub const PREVIOUS: &str = "楽天・高配当株式・米国ファンド(四半期決算型)";
pub const WITHOUT_NICKNAME: &str = "楽天・シュワブ・高配当株式・米国ファンド(四半期決算型)";
pub const CURRENT: &str = "楽天・シュワブ・高配当株式・米国ファンド(四半期決算型)(楽天・SCHD)";

pub const fn aliases() -> [&'static str; 3] {
    [PREVIOUS, WITHOUT_NICKNAME, CURRENT]
}

fn normalized(name: &str) -> String {
    name.nfkc()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase()
}

static KEYS: LazyLock<[String; 3]> = LazyLock::new(|| aliases().map(normalized));

pub fn confirmed(name: &str) -> Option<&'static str> {
    KEYS.contains(&normalized(name)).then_some(CURRENT)
}

pub fn current(name: &str) -> &str {
    confirmed(name).unwrap_or(name)
}

pub fn matches_alias(name: &str, query: &str) -> bool {
    confirmed(name).is_some() && {
        let token = normalized(query);
        KEYS.iter().any(|alias| alias.contains(&token))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_confirmed_names_are_replaced() {
        for name in aliases() {
            assert_eq!(current(name), CURRENT);
        }
        let csv_name = format!("{WITHOUT_NICKNAME}(楽天・SCHD)");
        assert_eq!(current(&csv_name), csv_name);
        assert_eq!(current(PREVIOUS), csv_name);
        let variant = csv_name.replace("(楽天・SCHD)", "　（楽天・Ｓｃｈｄ）");
        assert_eq!(current(&variant), CURRENT);
        for name in [
            "楽天・高配当株式・米国ＶＹＭファンド(四半期決算型)",
            "架空　投信Ａ",
            &format!("{CURRENT}別コース"),
        ] {
            assert_eq!(current(name), name);
        }
    }
}
