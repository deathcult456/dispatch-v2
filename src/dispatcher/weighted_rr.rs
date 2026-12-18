use super::Dispatch;
use eyre::Result;
use network_interface::NetworkInterfaceConfig;
use std::{
    net::{IpAddr, SocketAddr},
    num::NonZeroUsize,
    sync::atomic::{AtomicUsize, Ordering},
};

#[derive(Clone, Debug, PartialEq)]
pub struct WeightedAddress(Vec<IpAddr>);
impl WeightedAddress {
    pub fn available(ids: &[String]) -> Result<Vec<Self>> {
        let interfaces = network_interface::NetworkInterface::show()?;
        let mut out = Vec::new();
        for card in crate::net::ethernet()? {
            if !card.up || !ids.contains(&card.id) {
                continue;
            }
            let Some(nic) = interfaces
                .iter()
                .find(|n| n.index == card.index && n.name == card.name)
            else {
                continue;
            };
            let ips = crate::net::get_valid_addresses(&nic.addr);
            let chosen: Vec<_> = [true, false]
                .into_iter()
                .filter_map(|v4| ips.iter().copied().find(|ip| ip.is_ipv4() == v4))
                .collect();
            if !chosen.is_empty() {
                out.push(Self(chosen));
            }
        }
        Ok(out)
    }
}
#[derive(Debug, Default)]
struct State {
    ranges: Vec<(usize, IpAddr)>,
    total: usize,
    ticket: AtomicUsize,
}

impl State {
    fn push(&mut self, ip: IpAddr, weight: NonZeroUsize) -> Result<()> {
        eyre::ensure!(
            !self.ranges.iter().any(|entry| entry.1 == ip),
            "Duplicate address {ip}"
        );
        self.total = self
            .total
            .checked_add(weight.get())
            .ok_or_else(|| eyre::eyre!("Weight sum overflow"))?;
        self.ranges.push((self.total, ip));
        Ok(())
    }

    fn next(&self) -> Result<IpAddr> {
        eyre::ensure!(self.total != 0, "No compatible local address");
        if self.ranges.len() == 1 {
            return Ok(self.ranges[0].1);
        }
        // A single atomic operation assigns a distinct slot to each connection.
        let slot = self.ticket.fetch_add(1, Ordering::Relaxed) % self.total;
        Ok(self.ranges[self.ranges.partition_point(|entry| entry.0 <= slot)].1)
    }
}

#[derive(Debug, Default)]
pub struct WeightedRoundRobinDispatcher {
    ipv4: State,
    ipv6: State,
}

impl WeightedRoundRobinDispatcher {
    pub fn new(addresses: Vec<WeightedAddress>) -> Result<Self> {
        let mut result = Self::default();
        for address in addresses {
            for ip in address.0 {
                let state = if ip.is_ipv4() {
                    &mut result.ipv4
                } else {
                    &mut result.ipv6
                };
                state.push(ip, NonZeroUsize::new(1).unwrap())?;
            }
        }
        eyre::ensure!(
            result.ipv4.total > 0 || result.ipv6.total > 0,
            "Empty interface list"
        );
        Ok(result)
    }
}

#[async_trait::async_trait]
impl Dispatch for WeightedRoundRobinDispatcher {
    fn alternate(&self, primary: IpAddr) -> Option<IpAddr> {
        let state = if primary.is_ipv4() {
            &self.ipv4
        } else {
            &self.ipv6
        };
        state.ranges.iter().map(|r| r.1).find(|ip| *ip != primary)
    }

    async fn dispatch(&self, remote: &SocketAddr) -> Result<IpAddr> {
        if remote.is_ipv4() {
            self.ipv4.next()
        } else {
            self.ipv6.next()
        }
    }
}
