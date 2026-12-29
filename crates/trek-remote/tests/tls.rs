//! TLS: a phone that pins the Mac's certificate fingerprint pairs over `wss://`; one pinned to
//! another certificate, or speaking plain `ws://`, gets nowhere.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::client::danger::{
    HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier,
};
use tokio_rustls::rustls::crypto::{
    CryptoProvider, verify_tls12_signature, verify_tls13_signature,
};
use tokio_rustls::rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use tokio_rustls::rustls::{ClientConfig, DigitallySignedStruct, SignatureScheme};
use tokio_tungstenite::tungstenite::Message;
use trek_remote::*;

#[derive(Debug, Default)]
struct NoopHost;

impl RemoteHost for NoopHost {
    async fn snapshot(&self) -> HostResult<Snapshot> {
        Ok(Snapshot::default())
    }
    async fn transcript(&self, _: &str) -> HostResult<Transcript> {
        Ok(Transcript::default())
    }
    async fn send(&self, _: SendRequest) -> HostResult<Option<Open>> {
        Ok(None)
    }
    async fn new_thread(&self, _: NewThreadRequest) -> HostResult<String> {
        Ok("t".into())
    }
    async fn answer(&self, _: AnswerRequest) -> HostResult<()> {
        Ok(())
    }
    async fn interrupt(&self, _: &str) -> HostResult<()> {
        Ok(())
    }
}

/// Accepts exactly the certificate whose SHA-256 is `fingerprint`, as the phone does.
#[derive(Debug)]
struct Pinned {
    fingerprint: String,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, tokio_rustls::rustls::Error> {
        if trek_remote::tls::fingerprint(cert) == self.fingerprint {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(tokio_rustls::rustls::Error::General(
                "certificate doesn't match the pinned fingerprint".into(),
            ))
        }
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, tokio_rustls::rustls::Error> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, tokio_rustls::rustls::Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

async fn start() -> (RemoteHandle, TlsIdentity) {
    let identity = TlsIdentity::generate("Test Mac").unwrap();
    let mut config = ServerConfig::new(HostInfo {
        id: "h".into(),
        name: "Test Mac".into(),
        version: "0".into(),
    });
    config.bind = "127.0.0.1:0".parse().unwrap();
    config.tls = Some(identity.clone());
    (
        RemoteServer::start(config, Arc::new(NoopHost))
            .await
            .unwrap(),
        identity,
    )
}

async fn connect_pinned(
    handle: &RemoteHandle,
    fingerprint: &str,
) -> Result<tokio_tungstenite::WebSocketStream<tokio_rustls::client::TlsStream<TcpStream>>, String>
{
    let provider = Arc::new(tokio_rustls::rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Pinned {
            fingerprint: fingerprint.into(),
            provider,
        }))
        .with_no_client_auth();
    let tcp = TcpStream::connect(handle.local_addr())
        .await
        .map_err(|e| e.to_string())?;
    let tls = TlsConnector::from(Arc::new(config))
        .connect(ServerName::try_from("trek.local").unwrap(), tcp)
        .await
        .map_err(|e| e.to_string())?;
    let (ws, _) = tokio_tungstenite::client_async("wss://trek.local/", tls)
        .await
        .map_err(|e| e.to_string())?;
    Ok(ws)
}

#[tokio::test]
async fn a_pinned_phone_pairs_over_tls() {
    let (handle, identity) = start().await;
    let offer = handle.pairing_offer();
    assert!(
        offer.url.contains(&format!("&fp={}", identity.fingerprint)),
        "{}",
        offer.url
    );
    assert_eq!(
        offer.fingerprint.as_deref(),
        Some(identity.short_fingerprint().as_str())
    );

    let mut ws = connect_pinned(&handle, &identity.fingerprint)
        .await
        .expect("pinned connection");
    let pair = json!({"type": "pair", "id": "1", "protocol": 1, "code": offer.code, "device_id": "d1", "device_name": "iPhone"});
    ws.send(Message::text(pair.to_string())).await.unwrap();
    let reply = tokio::time::timeout(Duration::from_secs(5), ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let reply: Value = serde_json::from_str(reply.to_text().unwrap()).unwrap();
    assert_eq!(reply["type"], "paired", "{reply}");
}

#[tokio::test]
async fn another_certificate_or_plain_websocket_is_refused() {
    let (handle, _) = start().await;
    let wrong = "0".repeat(64);
    assert!(
        connect_pinned(&handle, &wrong).await.is_err(),
        "a different certificate isn't the Mac"
    );
    // Plain ws:// to a TLS server: no WebSocket.
    let plain = tokio::time::timeout(
        Duration::from_secs(5),
        tokio_tungstenite::connect_async(format!("ws://{}", handle.local_addr())),
    )
    .await
    .unwrap();
    assert!(plain.is_err());
}

/// What a sign-in page came back with goes over the phone app's encrypted link alone, so only
/// that link is told it can.
#[tokio::test]
async fn signing_in_on_the_phone_is_announced_over_tls() {
    let identity = TlsIdentity::generate("Test Mac").unwrap();
    let mut config = ServerConfig::new(HostInfo {
        id: "h".into(),
        name: "Test Mac".into(),
        version: "0".into(),
    });
    config.bind = "127.0.0.1:0".parse().unwrap();
    config.tls = Some(identity.clone());
    config.features = feature::ALL.iter().map(|f| f.to_string()).collect();
    let handle = RemoteServer::start(config, Arc::new(NoopHost))
        .await
        .unwrap();
    let offer = handle.pairing_offer();
    let mut ws = connect_pinned(&handle, &identity.fingerprint)
        .await
        .unwrap();
    let pair = json!({"type": "pair", "id": "1", "protocol": 1, "code": offer.code, "device_id": "d1", "device_name": "iPhone"});
    ws.send(Message::text(pair.to_string())).await.unwrap();
    let mut said = async |ty: &str, next: Option<Value>| {
        if let Some(next) = next {
            ws.send(Message::text(next.to_string())).await.unwrap();
        }
        loop {
            let frame = tokio::time::timeout(Duration::from_secs(5), ws.next());
            let text = frame.await.unwrap().unwrap().unwrap().into_text().unwrap();
            let said: Value = serde_json::from_str(&text).unwrap();
            if said["type"] == ty {
                break said;
            }
        }
    };
    let paired = said("paired", None).await;
    let told = paired["features"].as_array().unwrap();
    assert!(told.contains(&json!(feature::PHONE_SIGN_IN)), "{told:?}");
    // It reaches the host, which here does none.
    let begin = json!({"type": "phone_sign_in", "id": "2", "step": "begin", "ask": {"action": "sign_in", "name": "linear"}});
    let refused = said("error", Some(begin)).await;
    assert_eq!(refused["message"], "This Mac can't sign in from a phone");
}

/// A phone that goes while it waits for a sign-in's page: the Mac hears that nobody waits.
#[tokio::test]
async fn a_phone_that_goes_stops_waiting_for_its_sign_in() {
    let identity = TlsIdentity::generate("Test Mac").unwrap();
    let mut config = ServerConfig::new(HostInfo {
        id: "h".into(),
        name: "Test Mac".into(),
        version: "0".into(),
    });
    config.bind = "127.0.0.1:0".parse().unwrap();
    config.tls = Some(identity.clone());
    config.features = feature::ALL.iter().map(|f| f.to_string()).collect();
    let (host, requests) = ChannelHost::new();
    let handle = RemoteServer::start(config, Arc::new(host)).await.unwrap();
    let offer = handle.pairing_offer();
    let mut ws = connect_pinned(&handle, &identity.fingerprint)
        .await
        .unwrap();
    for said in [
        json!({"type": "pair", "id": "1", "protocol": 1, "code": offer.code, "device_id": "d1", "device_name": "iPhone"}),
        json!({"type": "phone_sign_in", "id": "2", "step": "begin", "ask": {"action": "sign_in", "name": "linear"}}),
    ] {
        ws.send(Message::text(said.to_string())).await.unwrap();
        // Paired first: what follows is read once that's answered.
        let frame = tokio::time::timeout(Duration::from_millis(500), ws.next());
        let _ = frame.await;
    }
    // The snapshot it asks for first is refused: what's next waits for that.
    let mut reply = loop {
        let next = tokio::time::timeout(Duration::from_secs(5), requests.recv());
        if let HostRequest::PhoneSignIn { reply, .. } = next.await.unwrap().unwrap() {
            break reply;
        }
    };
    assert!(!reply.is_closed());
    drop(ws);
    (tokio::time::timeout(Duration::from_secs(5), reply.closed()).await)
        .expect("nobody waits for it");
}
