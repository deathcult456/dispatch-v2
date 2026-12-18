use std::{
    fmt::Debug,
    net::{IpAddr, SocketAddr},
};

use eyre::Result;
use socksv5::SocksVersion;
use std::time::Duration;
use tokio::time::{timeout, Instant};
use tokio::{
    io::{AsyncRead, AsyncWrite, AsyncWriteExt},
    net::{lookup_host, TcpStream, ToSocketAddrs},
};

use crate::dispatcher::Dispatch;

async fn lookup<T>(host: T) -> Result<Vec<SocketAddr>>
where
    T: ToSocketAddrs + Debug,
{
    let addresses = timeout(Duration::from_secs(5), lookup_host(&host))
        .await?
        .map_err(|err| eyre::eyre!(err).wrap_err(eyre::eyre!("Résolution DNS impossible")))?
        .collect::<Vec<_>>();
    if addresses.is_empty() {
        return Err(eyre::eyre!("Résolution DNS impossible"));
    }
    Ok(addresses)
}

#[derive(Debug)]
pub struct SocksHandshake<R, W, D>
where
    R: AsyncRead + Unpin + Debug,
    W: AsyncWrite + Unpin + Debug,
    D: Dispatch + Debug + Sync,
{
    reader: R,
    writer: W,
    dispatcher: D,
}

impl<R, W, D> SocksHandshake<R, W, D>
where
    R: AsyncRead + Unpin + Debug,
    W: AsyncWrite + Unpin + Debug,
    D: Dispatch + Debug + Sync,
{
    pub fn new(reader: R, writer: W, dispatcher: D) -> SocksHandshake<R, W, D> {
        SocksHandshake {
            reader,
            writer,
            dispatcher,
        }
    }

    pub async fn handshake(&mut self) -> Result<TcpStream> {
        eyre::ensure!(
            matches!(
                socksv5::read_version(&mut self.reader).await?,
                SocksVersion::V5
            ),
            "SOCKS5 requis"
        );
        let hello = socksv5::v5::read_handshake_skip_version(&mut self.reader).await?;
        if !hello
            .methods
            .contains(&socksv5::v5::SocksV5AuthMethod::Noauth)
        {
            self.writer.write_all(&[5, 255]).await?;
            eyre::bail!("Méthode incompatible");
        }
        socksv5::v5::write_auth_method(&mut self.writer, socksv5::v5::SocksV5AuthMethod::Noauth)
            .await?;
        let host = self.handle_request_v5().await?;
        self.handle_connect_v5(host).await
    }
    async fn handle_request_v5(&mut self) -> Result<Vec<SocketAddr>> {
        let request = socksv5::v5::read_request(&mut self.reader).await?;

        match request.command {
            socksv5::v5::SocksV5Command::Connect => {
                let host = match request.host {
                    socksv5::v5::SocksV5Host::Ipv4(ip) => {
                        vec![SocketAddr::new(IpAddr::V4(ip.into()), request.port)]
                    }
                    socksv5::v5::SocksV5Host::Ipv6(ip) => {
                        vec![SocketAddr::new(IpAddr::V6(ip.into()), request.port)]
                    }
                    socksv5::v5::SocksV5Host::Domain(domain) => {
                        let domain = String::from_utf8(domain)?;
                        match lookup((domain.as_str(), request.port)).await {
                            Ok(addr) => addr,
                            Err(err) => {
                                socksv5::v5::write_request_status(
                                    &mut self.writer,
                                    socksv5::v5::SocksV5RequestStatus::HostUnreachable,
                                    socksv5::v5::SocksV5Host::Ipv4([0, 0, 0, 0]),
                                    0,
                                )
                                .await?;
                                return Err(err);
                            }
                        }
                    }
                };

                Ok(host)
            }
            cmd => {
                socksv5::v5::write_request_status(
                    &mut self.writer,
                    socksv5::v5::SocksV5RequestStatus::CommandNotSupported,
                    socksv5::v5::SocksV5Host::Ipv4([0, 0, 0, 0]),
                    0,
                )
                .await?;
                eyre::bail!("Commande non prise en charge : {:?}", cmd)
            }
        }
    }

    async fn connect_any(&mut self, addresses: Vec<SocketAddr>) -> std::io::Result<TcpStream> {
        use std::io::{Error, ErrorKind};
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut last = Error::from(ErrorKind::AddrNotAvailable);
        for address in addresses {
            let Ok(local) = self.dispatcher.dispatch(&address).await else {
                continue;
            };
            let alternate = self.dispatcher.alternate(local);
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(ErrorKind::TimedOut.into());
            }
            match timeout(
                remaining.min(Duration::from_secs(5)),
                crate::failover::connect(address, local, alternate),
            )
            .await
            {
                Ok(Ok(stream)) => return Ok(stream),
                Ok(Err(err)) => last = err,
                Err(_) => last = ErrorKind::TimedOut.into(),
            }
        }
        Err(last)
    }

    async fn handle_connect_v5(&mut self, addresses: Vec<SocketAddr>) -> Result<TcpStream> {
        let server_stream = self.connect_any(addresses).await;
        match server_stream {
            Ok(server_stream) => {
                let bound = server_stream.local_addr()?;
                let host = match bound.ip() {
                    IpAddr::V4(ip) => socksv5::v5::SocksV5Host::Ipv4(ip.octets()),
                    IpAddr::V6(ip) => socksv5::v5::SocksV5Host::Ipv6(ip.octets()),
                };
                socksv5::v5::write_request_status(
                    &mut self.writer,
                    socksv5::v5::SocksV5RequestStatus::Success,
                    host,
                    bound.port(),
                )
                .await?;
                Ok(server_stream)
            }
            Err(err) => {
                use socksv5::v5::SocksV5RequestStatus as Status;
                use std::io::ErrorKind;
                let status = match err.kind() {
                    ErrorKind::ConnectionRefused => Status::ConnectionRefused,
                    ErrorKind::TimedOut => Status::TtlExpired,
                    ErrorKind::NetworkUnreachable => Status::NetworkUnreachable,
                    ErrorKind::HostUnreachable | ErrorKind::AddrNotAvailable => {
                        Status::HostUnreachable
                    }
                    _ => Status::ServerFailure,
                };
                socksv5::v5::write_request_status(
                    &mut self.writer,
                    status,
                    socksv5::v5::SocksV5Host::Ipv4([0, 0, 0, 0]),
                    0,
                )
                .await?;
                Err(err.into())
            }
        }
    }
}
