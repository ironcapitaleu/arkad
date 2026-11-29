//! # Fake GCS Server
//!
//! Provides [`FakeGcsServer`], a local HTTP server that answers each request with the next answer
//! of its list and records the request, for the tests of the GCS client.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};

use reqwest::Url;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// A local HTTP server that answers request `n` with answer `n`, then closes the connection.
///
/// The server answers one request per connection. After the last answer it accepts no more
/// connections, so a request too many fails as an unreachable server.
pub struct FakeGcsServer {
    address: SocketAddr,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
}

/// One request the server received: its head and its body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedRequest {
    head: String,
    /// The bytes of the body, as many as `Content-Length` names.
    pub body: Vec<u8>,
}

impl FakeGcsServer {
    /// Starts a server that sends the answers in order, one per connection.
    ///
    /// # Panics
    ///
    /// Panics if the OS cannot bind a free port on the loopback interface.
    pub async fn start(answers: Vec<Vec<u8>>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect(
            "Port 0 on the loopback interface lets the OS pick a free port, so binding always succeeds",
        );
        let address = listener
            .local_addr()
            .expect("A bound listener always has a local address");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&requests);
        tokio::spawn(async move {
            for answer in answers {
                let Ok((mut connection, _)) = listener.accept().await else {
                    return;
                };
                let request = read_request(&mut connection).await;
                recorded
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(request);
                let _ = connection.write_all(&answer).await;
                let _ = connection.shutdown().await;
            }
        });
        Self { address, requests }
    }

    /// Returns the base URL of the server, such as `http://127.0.0.1:4242/`.
    ///
    /// # Panics
    ///
    /// Panics if the local address forms no URL.
    #[must_use]
    pub fn url(&self) -> Url {
        Url::parse(&format!("http://{}/", self.address))
            .expect("Given a local socket address, the URL should always parse")
    }

    /// Returns the requests the server received, in order.
    #[must_use]
    pub fn requests(&self) -> Vec<RecordedRequest> {
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl RecordedRequest {
    /// Returns the first line of the request, such as `GET /o HTTP/1.1`.
    #[must_use]
    pub fn request_line(&self) -> &str {
        self.head.lines().next().unwrap_or_default()
    }

    /// Returns the value of the header with the lowercase name, or `None` if the request has no
    /// such header.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<String> {
        self.head.lines().skip(1).find_map(|line| {
            let (header, value) = line.split_once(':')?;
            header
                .eq_ignore_ascii_case(name)
                .then(|| value.trim().to_owned())
        })
    }
}

/// Returns an HTTP answer with the status and the body, and `Connection: close`.
#[must_use]
pub fn answer(status: u16, body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {status} Fake\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

/// Reads the head of a request, then as many body bytes as its `Content-Length` names.
async fn read_request(connection: &mut TcpStream) -> RecordedRequest {
    let mut bytes = Vec::new();
    let mut chunk = [0; 4096];
    let head_end = loop {
        if let Some(position) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            break position;
        }
        match connection.read(&mut chunk).await {
            Ok(0) | Err(_) => break bytes.len(),
            Ok(read) => bytes.extend_from_slice(&chunk[..read]),
        }
    };
    let head = String::from_utf8_lossy(&bytes[..head_end]).into_owned();
    let mut request = RecordedRequest {
        head,
        body: bytes.get(head_end + 4..).unwrap_or_default().to_vec(),
    };
    let length: usize = request
        .header("content-length")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    while request.body.len() < length {
        match connection.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(read) => request.body.extend_from_slice(&chunk[..read]),
        }
    }
    request
}
