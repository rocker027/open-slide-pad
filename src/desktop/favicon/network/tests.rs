use super::*;
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::mpsc,
    thread,
    time::Duration,
};

fn fetch(response: Vec<u8>) -> Option<Vec<u8>> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/favicon.ico", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    let _task = download(url, move |result| {
        let _ = tx.send(result);
    })
    .unwrap();
    let worker = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut bytes = [0; 4096];
        let n = stream.read(&mut bytes).unwrap();
        let request = String::from_utf8_lossy(&bytes[..n]).to_ascii_lowercase();
        assert!(request.starts_with("get /favicon.ico http/"));
        for header in ["cookie:", "authorization:", "referer:"] {
            assert!(!request.contains(header));
        }
        for chunk in response.chunks(8192) {
            if stream.write_all(chunk).is_err() {
                break;
            }
        }
        drop(stream);
        listener.set_nonblocking(true).unwrap();
        listener
    });
    let result = rx.recv_timeout(Duration::from_secs(10)).unwrap();
    let listener = worker.join().unwrap();
    assert!(listener.accept().is_err(), "unexpected follow-up request");
    result
}

#[test]
fn local_session_refuses_redirect_credentials_wrong_mime_and_size() {
    let mut ok =
        b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nConnection: close\r\n\r\n".to_vec();
    ok.extend(crate::desktop::favicon::OPENAI_ICON);
    assert_eq!(
        fetch(ok).as_deref(),
        Some(crate::desktop::favicon::OPENAI_ICON)
    );
    for header in [
        "302 Found\r\nLocation: /other",
        "401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"fixture\"",
        "407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"fixture\"",
        "200 OK\r\nContent-Type: text/html",
        "200 OK\r\nContent-Type: image/png\r\nContent-Length: 999999999",
    ] {
        let response = format!("HTTP/1.1 {header}\r\nConnection: close\r\n\r\nx");
        assert!(fetch(response.into_bytes()).is_none(), "{header}");
    }
}

#[test]
fn cancels_oversized_stream_before_the_sender_finishes() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/favicon.ico", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    let _task = download(url, move |data| {
        let _ = tx.send(data);
    })
    .unwrap();
    let (mut stream, _) = listener.accept().unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    stream
        .write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nTransfer-Encoding: chunked\r\n\r\n",
        )
        .unwrap();
    for _ in 0..=MAX_DOWNLOAD / 8192 {
        stream.write_all(b"2000\r\n").unwrap();
        stream.write_all(&[0; 8192]).unwrap();
        stream.write_all(b"\r\n").unwrap();
    }
    // 不送結尾，必須由客戶端先取消，不能依靠讀到 EOF 或 3 秒的連線逾時。
    assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), None);
    assert!(matches!(
        rx.recv_timeout(Duration::from_secs(1)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
}

#[test]
fn closing_last_tab_cancels_transfer_and_drops_late_result() {
    use crate::desktop::favicon::{Icons, OPENAI_ICON, image};
    let dir = tempfile::tempdir().unwrap();
    let site = "https://docs.example.org";
    let mut icons = Icons::new(dir.path(), &[]);
    let temp = sliderust::model::Settings::default().add(site).unwrap();
    icons.sync(&[], &temp.pads);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/favicon.ico", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    let task = download(url, move |data| {
        let _ = tx.send(data);
    });
    let (_stream, _) = listener.accept().unwrap();
    icons.active.insert(site.into(), task);
    icons.sync(&[], &[]);
    assert!(icons.active[site].is_none());
    assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), None);
    icons.sync(&temp.pads, &[]);
    icons.complete(site.into(), image::normalize(OPENAI_ICON));
    assert!(icons.active.is_empty() && icons.entries.is_empty() && !icons.path.exists());
}
