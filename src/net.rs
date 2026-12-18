use network_interface::Addr;
use std::net::IpAddr;
use tokio::net::TcpSocket;
pub fn bind_socket(addr: IpAddr) -> std::io::Result<TcpSocket> {
    let socket = match addr {
        IpAddr::V4(_) => TcpSocket::new_v4()?,
        IpAddr::V6(_) => TcpSocket::new_v6()?,
    };

    socket.bind((addr, 0).into())?;

    Ok(socket)
}

pub fn get_valid_addresses(addresses: &[Addr]) -> Vec<IpAddr> {
    addresses
        .iter()
        .map(|addr| addr.ip())
        .filter(|addr| !is_local_address(addr))
        .filter(|addr| bind_socket(*addr).is_ok())
        .collect()
}

fn is_local_address(addr: &IpAddr) -> bool {
    if addr.is_loopback() {
        return true;
    }

    match addr {
        IpAddr::V4(ip) => {
            if ip.is_link_local() {
                return true;
            }
        }
        IpAddr::V6(ip) => {
            // Check for link-local (fe80::/10)
            if ip.segments()[0] & 0xffc0 == 0xfe80 {
                return true;
            }
        }
    }

    false
}
pub struct Card {
    pub id: String,
    pub name: String,
    pub index: u32,
    pub up: bool,
}

pub fn ethernet() -> std::io::Result<Vec<Card>> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2};
    let mut table = std::ptr::null_mut();
    let mut cards = Vec::new();
    // Windows allocates NumEntries rows. Copy all selected fields before freeing.
    unsafe {
        let code = GetIfTable2(&mut table);
        if code != 0 {
            return Err(std::io::Error::from_raw_os_error(code as i32));
        }
        let rows =
            std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        for row in rows {
            // Ethernet, hardware, no filter interface or tunnel.
            if row.Type != 6
                || row.InterfaceAndOperStatusFlags._bitfield & 3 != 1
                || row.TunnelType != 0
            {
                continue;
            }
            let end = row
                .Alias
                .iter()
                .position(|&x| x == 0)
                .unwrap_or(row.Alias.len());
            let name = String::from_utf16_lossy(&row.Alias[..end]).replace(['\t', '\n', '\r'], " ");
            cards.push(Card {
                id: {
                    let g = row.InterfaceGuid;
                    format!(
                        "{:08x}{:04x}{:04x}{:016x}",
                        g.data1,
                        g.data2,
                        g.data3,
                        u64::from_be_bytes(g.data4)
                    )
                },
                name,
                index: row.InterfaceIndex,
                up: row.OperStatus == 1,
            });
        }
        FreeMibTable(table.cast());
    }
    use network_interface::NetworkInterfaceConfig;
    let present = network_interface::NetworkInterface::show().map_err(std::io::Error::other)?;
    cards.retain(|c| {
        present
            .iter()
            .any(|nic| nic.index == c.index && nic.name == c.name)
    });
    cards.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(cards)
}
