pub mod weighted_rr;

use std::net::{IpAddr, SocketAddr};

use eyre::Result;

pub use weighted_rr::{WeightedAddress, WeightedRoundRobinDispatcher};

#[async_trait::async_trait]
pub trait Dispatch {
    fn alternate(&self, primary: IpAddr) -> Option<IpAddr>;
    async fn dispatch(&self, remote_address: &SocketAddr) -> Result<IpAddr>;
}

#[async_trait::async_trait]
impl<T: Dispatch + Sync> Dispatch for &T {
    fn alternate(&self, primary: IpAddr) -> Option<IpAddr> {
        (**self).alternate(primary)
    }
    async fn dispatch(&self, remote_address: &SocketAddr) -> Result<IpAddr> {
        (*self).dispatch(remote_address).await
    }
}

#[async_trait::async_trait]
impl<T: Dispatch + Send + Sync> Dispatch for std::sync::Arc<T> {
    fn alternate(&self, primary: IpAddr) -> Option<IpAddr> {
        (**self).alternate(primary)
    }
    async fn dispatch(&self, remote_address: &SocketAddr) -> Result<IpAddr> {
        (**self).dispatch(remote_address).await
    }
}
