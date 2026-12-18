mod dispatcher;
mod failover;
mod net;
mod socks;

use dispatcher::{WeightedAddress, WeightedRoundRobinDispatcher as Routes};
use eyre::{Result, WrapErr};
use std::{sync::Arc, time::Duration};
use tokio::{
    net::TcpListener,
    sync::Semaphore,
    time::{sleep, timeout},
};

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--cards") {
        match net::ethernet() {
            Ok(cards) => {
                for c in cards {
                    println!("{}\t{}\t{}", c.id, c.up as u8, c.name);
                }
            }
            Err(_) => std::process::exit(1),
        }
        return;
    }
    std::thread::spawn(|| {
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        std::process::exit(0);
    });
    if let Err(error) = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
        .block_on(serve())
    {
        println!("ERROR {error:#}");
        std::process::exit(1);
    }
}

fn routes(links: &[WeightedAddress]) -> Result<Arc<Routes>> {
    let pool = if links.is_empty() {
        Routes::default()
    } else {
        Routes::new(links.to_vec())?
    };
    println!("READY {}", links.len());
    Ok(Arc::new(pool))
}

async fn serve() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let addr: std::net::SocketAddr = args.next().unwrap_or_default().parse()?;
    eyre::ensure!(
        addr.ip().is_loopback() && addr.port() != 0,
        "Adresse locale requise"
    );
    let specs: Vec<String> = args.collect();
    eyre::ensure!(!specs.is_empty(), "Sélectionnez une carte Ethernet");
    let listener = TcpListener::bind(addr)
        .await
        .wrap_err("Adresse ou port indisponible")?;
    let mut links = WeightedAddress::available(&specs)?;
    let mut pool = routes(&links)?;
    let permits = Arc::new(Semaphore::new(1000));
    let refresh = sleep(Duration::from_secs(5));
    tokio::pin!(refresh);
    loop {
        tokio::select! {
            _ = &mut refresh => {
                { let next = WeightedAddress::available(&specs).unwrap_or_default();
                    if links != next {
                        pool = routes(&next)?;
                        links = next;
                    }
                }
                refresh.as_mut().reset(tokio::time::Instant::now()+Duration::from_secs(5));
            }
            incoming = listener.accept() => {
                let (mut client,_) = incoming?;
                let Ok(permit) = permits.clone().try_acquire_owned() else {continue};
                let selected = pool.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    let upstream = {
                        let (r,w) = client.split();
                        let mut handshake = socks::SocksHandshake::new(r,w,selected.as_ref());
                        timeout(Duration::from_secs(25),handshake.handshake()).await
                    };
                    drop(selected);
                    if let Ok(Ok(mut remote)) = upstream {
                        let _ = tokio::io::copy_bidirectional_with_sizes(&mut client,&mut remote,65536,65536).await;
                    }
                });
            }
        }
    }
}
