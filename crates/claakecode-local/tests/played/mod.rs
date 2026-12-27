//! An engine played by the test.

use std::sync::{Arc, Mutex};

use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

pub type Seen = Arc<Mutex<Vec<(String, Value)>>>;

/// Answers each request with what `play` returns: a status and a body.
pub async fn play(play: impl Fn(&str, &Value) -> (u16, String) + Send + Sync + 'static) -> (String, Seen) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (seen, play) = (Seen::default(), Arc::new(play));
    let log = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let (log, play) = (log.clone(), play.clone());
            tokio::spawn(async move {
                let mut data = Vec::new();
                let (head, body) = loop {
                    let mut part = [0; 4096];
                    let read = socket.read(&mut part).await.unwrap_or(0);
                    if read == 0 {
                        return;
                    }
                    data.extend_from_slice(&part[..read]);
                    let text = String::from_utf8_lossy(&data).into_owned();
                    let Some((head, body)) = text.split_once("\r\n\r\n") else { continue };
                    let length = head
                        .lines()
                        .find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length:")?.trim().parse().ok())
                        .unwrap_or(0);
                    if body.len() >= length {
                        break (head.to_string(), body.to_string());
                    }
                };
                let route = head.split(' ').take(2).collect::<Vec<_>>().join(" ");
                let body = serde_json::from_str(&body).unwrap_or(Value::Null);
                let (status, answer) = play(&route, &body);
                log.lock().unwrap().push((route, body));
                let head = format!("HTTP/1.1 {status} -\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", answer.len());
                let _ = socket.write_all(format!("{head}{answer}").as_bytes()).await;
            });
        }
    });
    (address, seen)
}

pub fn routes(seen: &Seen) -> Vec<String> {
    seen.lock().unwrap().iter().map(|(route, _)| route.clone()).collect()
}
