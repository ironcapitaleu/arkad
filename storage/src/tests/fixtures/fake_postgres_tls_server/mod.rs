//! # Fake Postgres TLS Server
//!
//! Provides [`FakePostgresTlsServer`], a local Postgres server that accepts the TLS handshake of
//! one connection and refuses its login, for the TLS tests of the Postgres client.
//!
//! The certificate of the server names the host `127.0.0.1` and chains to [`TEST_ROOT_PEM`].
//! [`OTHER_ROOT_PEM`] is a root that signed no certificate of the server.
//!
//! The three certificates use P-256 keys and expire on 2126-11-17. To make new ones, create two
//! self-signed roots with `openssl req -x509 -days 36500 -addext "basicConstraints=critical,CA:TRUE"`,
//! then sign a server certificate with `subjectAltName=IP:127.0.0.1` and
//! `extendedKeyUsage=serverAuth` by `test_root.pem`. Store its key in PKCS#8 as `server_key.pem`.

use std::net::SocketAddr;
use std::sync::Arc;

use rustls::ServerConfig;
use rustls::crypto::aws_lc_rs;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

/// The root certificate that signed the certificate of the server.
pub const TEST_ROOT_PEM: &str = include_str!("test_root.pem");

/// A root certificate that signed no certificate of the server.
pub const OTHER_ROOT_PEM: &str = include_str!("other_root.pem");

/// The certificate of the server, for the host `127.0.0.1`.
const SERVER_PEM: &str = include_str!("server.pem");

/// The private key of [`SERVER_PEM`]. It protects nothing outside these tests.
const SERVER_KEY_PEM: &str = include_str!("server_key.pem");

/// The message of the login error that the server sends after the handshake.
pub const LOGIN_ERROR_MESSAGE: &str = "password authentication failed for user \"postgres\"";

/// A local Postgres server that accepts one connection.
///
/// It answers the request for TLS with `S`, runs the TLS handshake, reads the startup message,
/// and sends an error with the SQLSTATE `28P01` and [`LOGIN_ERROR_MESSAGE`]. A client that
/// trusts the certificate of the server gets that error. A client that does not trust it fails
/// in the handshake.
pub struct FakePostgresTlsServer {
    address: SocketAddr,
}

impl FakePostgresTlsServer {
    /// Starts the server on a free port of the loopback interface.
    ///
    /// # Panics
    ///
    /// Panics if the OS cannot bind a free port on the loopback interface.
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect(
            "Port 0 on the loopback interface lets the OS pick a free port, so binding always succeeds",
        );
        let address = listener
            .local_addr()
            .expect("Given a bound listener, its local address should always be known");
        tokio::spawn(serve_one_connection(listener, acceptor()));
        Self { address }
    }

    /// Returns the URL of the server with `sslmode=require`.
    #[must_use]
    pub fn url(&self) -> String {
        format!(
            "postgres://postgres:wrong-password@127.0.0.1:{}/postgres?sslmode=require",
            self.address.port()
        )
    }
}

/// Returns the acceptor of the TLS handshake, with the certificate and the key of the server.
fn acceptor() -> TlsAcceptor {
    let chain = vec![
        CertificateDer::from_pem_slice(SERVER_PEM.as_bytes())
            .expect("Given the fixture certificate in PEM format, the parse should always succeed"),
    ];
    let key = PrivateKeyDer::from_pem_slice(SERVER_KEY_PEM.as_bytes())
        .expect("Given the fixture key in PEM format, the parse should always succeed");
    let config = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .expect("Given the default provider of `aws-lc-rs`, it should always support the default TLS versions")
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .expect("Given the matching fixture certificate and key, the config should always build");
    TlsAcceptor::from(Arc::new(config))
}

/// Accepts one connection, runs the handshake, and refuses the login. A failed handshake ends
/// the connection.
async fn serve_one_connection(listener: TcpListener, acceptor: TlsAcceptor) {
    let Ok((mut stream, _)) = listener.accept().await else {
        return;
    };
    let mut ssl_request = [0_u8; 8];
    if stream.read_exact(&mut ssl_request).await.is_err() || stream.write_all(b"S").await.is_err() {
        return;
    }
    let Ok(mut stream) = acceptor.accept(stream).await else {
        return;
    };
    let mut startup_message = [0_u8; 1024];
    if stream.read(&mut startup_message).await.is_err() {
        return;
    }
    let _ = stream.write_all(&login_error()).await;
    let _ = stream.flush().await;
}

/// Returns an `ErrorResponse` message with the SQLSTATE `28P01` and [`LOGIN_ERROR_MESSAGE`].
fn login_error() -> Vec<u8> {
    let mut fields = Vec::new();
    for (code, value) in [
        (b'S', "FATAL"),
        (b'V', "FATAL"),
        (b'C', "28P01"),
        (b'M', LOGIN_ERROR_MESSAGE),
    ] {
        fields.push(code);
        fields.extend_from_slice(value.as_bytes());
        fields.push(0);
    }
    fields.push(0);
    let length = u32::try_from(fields.len() + 4)
        .expect("Given four short fields, the length of the message should always fit in a u32");
    let mut message = vec![b'E'];
    message.extend_from_slice(&length.to_be_bytes());
    message.extend_from_slice(&fields);
    message
}
