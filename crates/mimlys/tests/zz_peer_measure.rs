//! Throwaway (handoff 018g-2, item 5): what tokio's `connect` and `peer_cred`, exactly as the
//! client and the daemon call them, answer once the peer has closed. Not part of the product.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::io::Read;
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::Duration;

fn say(e: &std::io::Error) -> String {
    format!("raw {:?} kind {:?}", e.raw_os_error(), e.kind())
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

fn read_word(stream: &mut UnixStream) -> String {
    stream.set_nonblocking(true).ok();
    let mut buf = [0u8; 8];
    match stream.read(&mut buf) {
        Ok(0) => "end of stream".into(),
        Ok(n) => format!("{n} bytes"),
        Err(e) => say(&e),
    }
}

/// The client's side: `order` forces what the server did before the client looks.
fn client_side(order: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s");
    let listener = UnixListener::bind(&path).unwrap();
    runtime().block_on(async {
        let stream = tokio::net::UnixStream::connect(&path).await;
        let stream = match stream {
            Ok(s) => s,
            Err(e) => return format!("connect: {}", say(&e)),
        };
        match order {
            "accepted, open" => {
                let kept = listener.accept().unwrap();
                let word = cred(&stream);
                drop(kept);
                return word;
            }
            "accepted, closed" => drop(listener.accept().unwrap()),
            "never accepted, listener closed" => drop(listener),
            "never accepted, listener open" => {}
            _ => unreachable!(),
        }
        let word = cred(&stream);
        let mut std = stream.into_std().unwrap();
        format!("{word}; then read: {}", read_word(&mut std))
    })
}

fn cred(stream: &tokio::net::UnixStream) -> String {
    match stream.peer_cred() {
        Ok(c) => format!("peer_cred ok (pid {:?})", c.pid().is_some()),
        Err(e) => format!("peer_cred: {}", say(&e)),
    }
}

/// `connect` after the server has accepted and closed cannot be ordered from outside; what it
/// answers in that case is seen in the race below.
fn daemon_side(order: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s");
    runtime().block_on(async {
        let listener = tokio::net::UnixListener::bind(&path).unwrap();
        let client = UnixStream::connect(&path).unwrap();
        let mut client = Some(client);
        if order == "client closed before accept" {
            client = None;
        }
        let accepted = tokio::time::timeout(Duration::from_secs(5), listener.accept()).await;
        let stream = match accepted {
            Ok(Ok((s, _))) => s,
            Ok(Err(e)) => return format!("accept: {}", say(&e)),
            Err(_) => return "accept: nothing came".into(),
        };
        if order == "client closed after accept" {
            client = None;
        }
        let word = cred(&stream);
        drop(client);
        word
    })
}

#[test]
fn measure_forced_orders() {
    for order in [
        "accepted, open",
        "accepted, closed",
        "never accepted, listener closed",
        "never accepted, listener open",
    ] {
        println!("MEASURE client reads, {order}: {}", client_side(order));
    }
    for order in ["client open", "client closed before accept", "client closed after accept"] {
        println!("MEASURE daemon reads, {order}: {}", daemon_side(order));
    }
}

/// The client's side as a race: a server that accepts and closes at once, many times.
#[test]
fn measure_race_client() {
    let rounds: usize = std::env::var("ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(2000);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s");
    let listener = UnixListener::bind(&path).unwrap();
    std::thread::spawn(move || {
        let mut n = 0u32;
        while let Ok((s, _)) = listener.accept() {
            n = n.wrapping_mul(1103515245).wrapping_add(12345);
            for i in 0..(n >> 16) % 20000 {
                std::hint::black_box(i);
            }
            drop(s);
        }
    });
    let mut tally: BTreeMap<String, usize> = BTreeMap::new();
    let rt = runtime();
    for _ in 0..rounds {
        let word = rt.block_on(async {
            match tokio::net::UnixStream::connect(&path).await {
                Err(e) => format!("connect: {}", say(&e)),
                Ok(s) => match s.peer_cred() {
                    Ok(_) => "peer_cred ok".to_owned(),
                    Err(e) => format!("peer_cred: {}", say(&e)),
                },
            }
        });
        *tally.entry(word).or_default() += 1;
    }
    println!("MEASURE race client, {rounds} rounds: {tally:?}");
}

/// The daemon's side as a race: clients that connect and close at once.
#[test]
fn measure_race_daemon() {
    let rounds: usize = std::env::var("ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(2000);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s");
    let rt = runtime();
    let tally = rt.block_on(async {
        let listener = tokio::net::UnixListener::bind(&path).unwrap();
        let at = path.clone();
        let clients = std::thread::spawn(move || {
            let mut made = 0;
            while made < rounds {
                match UnixStream::connect(&at) {
                    Ok(c) => {
                        made += 1;
                        drop(c);
                    }
                    Err(_) => std::thread::sleep(Duration::from_micros(100)),
                }
            }
        });
        let mut tally: BTreeMap<String, usize> = BTreeMap::new();
        for _ in 0..rounds {
            let word = match tokio::time::timeout(Duration::from_secs(5), listener.accept()).await {
                Ok(Ok((s, _))) => match s.peer_cred() {
                    Ok(_) => "peer_cred ok".to_owned(),
                    Err(e) => format!("peer_cred: {}", say(&e)),
                },
                Ok(Err(e)) => format!("accept: {}", say(&e)),
                Err(_) => break,
            };
            *tally.entry(word).or_default() += 1;
        }
        let _ = clients.join();
        tally
    });
    println!("MEASURE race daemon, {rounds} rounds: {tally:?}");
}
