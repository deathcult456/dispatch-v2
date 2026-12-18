//! Connection establishment only. Never replay application data.
use crate::net::bind_socket;
use std::{
    future::Future,
    io,
    net::{IpAddr, SocketAddr},
    time::Duration,
};
use tokio::{net::TcpStream, time::sleep};

const HEAD_START: Duration = Duration::from_millis(300);

pub(crate) async fn race<T>(
    primary: impl Future<Output = io::Result<T>>,
    backup: impl Future<Output = io::Result<T>>,
    delay: Duration,
) -> io::Result<T> {
    tokio::pin!(primary, backup);
    tokio::select! {
        biased;
        result = &mut primary => return match result {
            Ok(stream) => Ok(stream),
            Err(_) => backup.await,
        },
        _ = sleep(delay) => {}
    }
    tokio::select! {
        biased;
        result = &mut primary => match result { Ok(stream) => Ok(stream), Err(_) => backup.await },
        result = &mut backup => match result { Ok(stream) => Ok(stream), Err(_) => primary.await },
    }
}

pub async fn connect(
    remote: SocketAddr,
    primary: IpAddr,
    spare: Option<IpAddr>,
) -> io::Result<TcpStream> {
    connect_with(remote, primary, spare, |_| Ok(())).await
}

pub async fn connect_with(
    remote: SocketAddr,
    primary: IpAddr,
    spare: Option<IpAddr>,
    prepare: impl Fn(&tokio::net::TcpSocket) -> io::Result<()> + Sync,
) -> io::Result<TcpStream> {
    let prepare = &prepare;
    let open = |ip| async move {
        let socket = bind_socket(ip)?;
        prepare(&socket)?;
        socket.connect(remote).await
    };
    let Some(other) = spare else {
        return open(primary).await;
    };
    race(open(primary), open(other), HEAD_START).await
}
