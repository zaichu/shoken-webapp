//! SQL クエリのバインド値。実行には `query_typed`/`execute_typed` を使い、各値の
//! Postgres 型を `declared_type()` で明示する（Hyperdrive では untyped prepare の
//! 分割往復が接続を壊すため）。native/wasm で同一の宣言を使う。

use crate::db::numeric::Numeric;
use bytes::BytesMut;
use postgres_types::{IsNull, ToSql, Type, to_sql_checked};
use rust_decimal::Decimal;
use std::error::Error;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// `$n` プレースホルダに渡す値。配列やドメイン newtype は `Custom` に包む
#[derive(Debug)]
pub enum Bind {
    Null,
    Bool(bool),
    Int(i64),
    Decimal(Decimal),
    Str(String),
    Bytes(Vec<u8>),
    Date(Date),
    Timestamp(OffsetDateTime),
    Uuid(Uuid),
    /// variant から宣言型を決められない値（配列・newtype 等）を `ty` 付きで包む
    Custom {
        ty: Type,
        value: Box<dyn ToSql + Sync + Send>,
    },
}

impl Bind {
    /// `Option` をそのまま束縛する。`None` は untyped NULL（列型で推論される）
    pub fn opt<T: Into<Self>>(value: Option<T>) -> Self {
        value.map_or(Self::Null, Into::into)
    }

    /// `ty` を明示して値を束縛する。`Vec<T>` の配列は専用 `From` impl 側で型を決める
    fn custom(ty: Type, value: impl ToSql + Sync + Send + 'static) -> Self {
        Self::Custom {
            ty,
            value: Box::new(value),
        }
    }

    /// `query_typed`/`execute_typed` が Parse メッセージでサーバーへ宣言する型。
    /// `Null` は UNKNOWN（oid 0）を送り、従来どおり文脈からの推論に任せる
    pub(crate) fn declared_type(&self) -> Type {
        match self {
            Self::Null => Type::UNKNOWN,
            Self::Bool(_) => Type::BOOL,
            Self::Int(_) => Type::INT8,
            Self::Decimal(_) => Type::NUMERIC,
            Self::Str(_) => Type::TEXT,
            Self::Bytes(_) => Type::BYTEA,
            Self::Date(_) => Type::DATE,
            Self::Timestamp(_) => Type::TIMESTAMPTZ,
            Self::Uuid(_) => Type::UUID,
            Self::Custom { ty, .. } => ty.clone(),
        }
    }
}

impl ToSql for Bind {
    fn to_sql(
        &self,
        ty: &Type,
        out: &mut BytesMut,
    ) -> Result<IsNull, Box<dyn Error + Sync + Send>> {
        match self {
            Self::Null => Ok(IsNull::Yes),
            Self::Bool(v) => ToSql::to_sql(v, ty, out),
            Self::Int(v) => ToSql::to_sql(v, ty, out),
            Self::Decimal(v) => ToSql::to_sql(&Numeric(*v), ty, out),
            Self::Str(v) => ToSql::to_sql(v, ty, out),
            Self::Bytes(v) => ToSql::to_sql(&v.as_slice(), ty, out),
            Self::Date(v) => ToSql::to_sql(v, ty, out),
            Self::Timestamp(v) => ToSql::to_sql(v, ty, out),
            Self::Uuid(v) => ToSql::to_sql(v, ty, out),
            Self::Custom { value, .. } => value.to_sql_checked(ty, out),
        }
    }

    fn accepts(ty: &Type) -> bool {
        // 実値は variant ごとに to_sql 内で検査するため、ここは受け付ける
        let _ = ty;
        true
    }

    to_sql_checked!();
}

macro_rules! from_int {
    ($($t:ty),*) => {$(
        impl From<$t> for Bind {
            fn from(v: $t) -> Self {
                Bind::Int(i64::from(v))
            }
        }
    )*};
}
from_int!(i32, i64);

impl From<bool> for Bind {
    fn from(v: bool) -> Self {
        Self::Bool(v)
    }
}

impl From<Decimal> for Bind {
    fn from(v: Decimal) -> Self {
        Self::Decimal(v)
    }
}

impl From<String> for Bind {
    fn from(v: String) -> Self {
        Self::Str(v)
    }
}

impl From<&str> for Bind {
    fn from(v: &str) -> Self {
        Self::Str(v.to_owned())
    }
}

impl From<Date> for Bind {
    fn from(v: Date) -> Self {
        Self::Date(v)
    }
}

impl From<OffsetDateTime> for Bind {
    fn from(v: OffsetDateTime) -> Self {
        Self::Timestamp(v)
    }
}

impl From<Uuid> for Bind {
    fn from(v: Uuid) -> Self {
        Self::Uuid(v)
    }
}

/// 配列は要素型に応じて宣言型が必要なため、使用する `Vec<T>` ごとに `From` を定義する。
/// 宣言型は各 INSERT の `unnest($n::<type>[])` キャストおよび比較対象の列型と一致させる。
impl From<Vec<shared::value::UserId>> for Bind {
    fn from(v: Vec<shared::value::UserId>) -> Self {
        Self::custom(Type::UUID_ARRAY, v)
    }
}

impl From<Vec<Date>> for Bind {
    fn from(v: Vec<Date>) -> Self {
        Self::custom(Type::DATE_ARRAY, v)
    }
}

impl From<Vec<Option<Date>>> for Bind {
    fn from(v: Vec<Option<Date>>) -> Self {
        Self::custom(Type::DATE_ARRAY, v)
    }
}

impl From<Vec<String>> for Bind {
    fn from(v: Vec<String>) -> Self {
        Self::custom(Type::TEXT_ARRAY, v)
    }
}

impl From<Vec<Option<String>>> for Bind {
    fn from(v: Vec<Option<String>>) -> Self {
        Self::custom(Type::TEXT_ARRAY, v)
    }
}

impl From<Vec<shared::value::SecurityCode>> for Bind {
    fn from(v: Vec<shared::value::SecurityCode>) -> Self {
        Self::custom(Type::VARCHAR_ARRAY, v)
    }
}

impl Bind {
    /// `Decimal` の配列バインド。`Decimal` は `ToSql` を持たない
    /// （backend は `Numeric` 経由で encode する）ため要素を `Numeric` に詰め替える
    pub fn decimal_vec(v: Vec<Decimal>) -> Self {
        Self::custom(
            Type::NUMERIC_ARRAY,
            v.into_iter().map(Numeric).collect::<Vec<Numeric>>(),
        )
    }

    /// `Option<Decimal>` の配列バインド。値なし要素は NULL として挿入する
    pub fn optional_decimal_vec(v: Vec<Option<Decimal>>) -> Self {
        Self::custom(
            Type::NUMERIC_ARRAY,
            v.into_iter()
                .map(|v| v.map(Numeric))
                .collect::<Vec<Option<Numeric>>>(),
        )
    }
}

impl<T: Into<Self>> From<Option<T>> for Bind {
    fn from(v: Option<T>) -> Self {
        Self::opt(v)
    }
}

// ---- shared の newtype/enum ----

impl From<shared::value::UserId> for Bind {
    fn from(v: shared::value::UserId) -> Self {
        Self::Uuid(v.get())
    }
}

impl From<shared::dividend_per_share::DividendCacheStatus> for Bind {
    fn from(v: shared::dividend_per_share::DividendCacheStatus) -> Self {
        Self::custom(Type::VARCHAR, v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::dividend_per_share::DividendCacheStatus;
    use shared::value::{SecurityCode, UserId};

    /// 宣言型の対応表。SQL 側の `unnest($n::<type>[])` キャストや列型と一致しないと
    /// encode/実行時に失敗するため、variant→Type の写像を固定する
    #[test]
    fn declared_type_maps_each_variant() {
        assert_eq!(Bind::Null.declared_type(), Type::UNKNOWN);
        assert_eq!(Bind::from(true).declared_type(), Type::BOOL);
        assert_eq!(Bind::from(1i64).declared_type(), Type::INT8);
        assert_eq!(Bind::from(Decimal::ONE).declared_type(), Type::NUMERIC);
        assert_eq!(Bind::from("x").declared_type(), Type::TEXT);
        assert_eq!(Bind::Bytes(vec![1]).declared_type(), Type::BYTEA);
        assert_eq!(
            Bind::from(
                Date::from_calendar_date(2025, time::Month::try_from(1).unwrap(), 1).unwrap()
            )
            .declared_type(),
            Type::DATE
        );
        assert_eq!(
            Bind::from(OffsetDateTime::now_utc()).declared_type(),
            Type::TIMESTAMPTZ
        );
        let timestamp = Bind::from(OffsetDateTime::from_unix_timestamp(1_705_281_825).unwrap());
        assert_eq!(timestamp.declared_type(), Type::TIMESTAMPTZ);
        let date = Bind::from(
            Date::from_calendar_date(2024, time::Month::try_from(1).unwrap(), 15).unwrap(),
        );
        assert_eq!(date.declared_type(), Type::DATE);
        assert_eq!(Bind::from(Uuid::nil()).declared_type(), Type::UUID);
    }

    #[test]
    fn accepts_database_types_before_variant_encoding() {
        assert!(<Bind as ToSql>::accepts(&Type::DATE));
        assert!(<Bind as ToSql>::accepts(&Type::TIMESTAMPTZ));
    }

    /// 配列・newtype の宣言型は unnest のキャスト先や列型に合わせる。
    /// `Option<T>` / `None` は UNKNOWN で推論に任せる
    #[test]
    fn declared_type_maps_custom_and_arrays() {
        let user_ids: Vec<UserId> = vec![UserId::from(Uuid::nil())];
        assert_eq!(Bind::from(user_ids).declared_type(), Type::UUID_ARRAY);
        assert_eq!(
            Bind::from(vec![Date::MAX]).declared_type(),
            Type::DATE_ARRAY
        );
        assert_eq!(
            Bind::from(vec!["a".to_string()]).declared_type(),
            Type::TEXT_ARRAY
        );
        assert_eq!(
            Bind::from(vec![Some("a".to_string()), None]).declared_type(),
            Type::TEXT_ARRAY
        );
        assert_eq!(
            Bind::from(vec![SecurityCode::from_raw("9931".into())]).declared_type(),
            Type::VARCHAR_ARRAY
        );
        assert_eq!(
            Bind::decimal_vec(vec![Decimal::ONE]).declared_type(),
            Type::NUMERIC_ARRAY
        );
        assert_eq!(
            Bind::from(DividendCacheStatus::Ok).declared_type(),
            Type::VARCHAR
        );
        assert_eq!(Bind::opt::<&str>(None).declared_type(), Type::UNKNOWN);
    }
}
