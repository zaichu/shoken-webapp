mod model;
#[cfg(test)]
pub(crate) use model::monthly_net_totals;
mod store;
mod view;

pub(crate) use store::HomeOverviewData;
#[cfg(test)]
pub(crate) use store::{Fetched, use_home_overview};
pub use view::HomePage;
