use super::badge::AccountKind;
use super::labels;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChartColor {
    Stock,
    Fund,
    Account(AccountKind),
    Holding(usize),
    Rest,
    RestAlt,
}

impl ChartColor {
    pub(crate) fn product(label: &str) -> Self {
        match label {
            labels::DOMESTIC_STOCK => Self::Stock,
            labels::MUTUAL_FUND => Self::Fund,
            _ => Self::Rest,
        }
    }

    pub(crate) fn account(label: &str) -> Self {
        Self::Account(AccountKind::of(label))
    }

    pub(crate) const fn class(self) -> &'static str {
        match self {
            Self::Stock => "bg-chart-stock stroke-chart-stock",
            Self::Fund => "bg-chart-fund stroke-chart-fund",
            Self::Account(kind) => kind.mark_class(),
            Self::Holding(0) => "bg-chart-1 stroke-chart-1",
            Self::Holding(1) => "bg-chart-2 stroke-chart-2",
            Self::Holding(2) => "bg-chart-3 stroke-chart-3",
            Self::Holding(3) => "bg-chart-4 stroke-chart-4",
            Self::Holding(4) => "bg-chart-5 stroke-chart-5",
            Self::Holding(5) => "bg-chart-6 stroke-chart-6",
            Self::RestAlt => "bg-chart-rest stroke-chart-rest-alt",
            Self::Holding(_) | Self::Rest => "bg-chart-rest stroke-chart-rest",
        }
    }
}
