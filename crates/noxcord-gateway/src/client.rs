use crate::error::GatewayError;
use crate::heartbeat::HeartbeatTracker;
use crate::zlib::ZlibStreamDecompressor;
use futures_util::{SinkExt, StreamExt};
use noxcord_model::{
    GatewayDispatchEvent, GatewayOpcode, GatewayPayload, GatewayStatus, HelloData, IdentifyData,
    IdentifyProperties, ResumeData, SecretToken,
};
use noxcord_storage::ProxyConfig;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, watch};
use tokio_socks::tcp::Socks5Stream;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use tracing::{debug, info, warn};
use url::Url;

type WsStream = WebSocketStream<MaybeTlsStream<TcpStream>>;

#[derive(Debug, Clone)]
pub struct GatewayConfig {
    pub gateway_url: String,
    pub proxy: ProxyConfig,
    pub intents: Option<u64>,
    pub initial_backoff: Duration,
    pub max_backoff: Duration,
}

impl Default for GatewayConfig {
    fn default() -> Self {
        Self {
            gateway_url: "wss://gateway.discord.gg/?v=10&encoding=json&compress=zlib-stream"
                .to_string(),
            proxy: ProxyConfig::default(),
            intents: None,
            initial_backoff: Duration::from_secs(1),
            max_backoff: Duration::from_secs(30),
        }
    }
}

#[derive(Debug, Clone)]
pub enum GatewayNotification {
    Status(GatewayStatus),
    Dispatch(GatewayDispatchEvent),
    FatalError(String),
}

#[derive(Debug, Default)]
struct SessionState {
    session_id: Option<String>,
    resume_gateway_url: Option<String>,
    last_seq: Option<u64>,
}

impl SessionState {
    fn clear(&mut self) {
        self.session_id = None;
        self.resume_gateway_url = None;
        self.last_seq = None;
    }

    fn can_resume(&self) -> bool {
        self.session_id.is_some() && self.last_seq.is_some()
    }
}

enum SessionOutcome {
    Reconnect { reset_session: bool },
    Shutdown,
    Fatal(String),
}

pub struct GatewayClient {
    token: SecretToken,
    config: GatewayConfig,
}

impl GatewayClient {
    pub fn new(token: SecretToken, config: GatewayConfig) -> Self {
        Self { token, config }
    }

    /// Runs the Gateway FSM loop until `shutdown_rx` becomes `true` or a fatal auth error occurs.
    pub async fn run(
        self,
        tx: mpsc::UnboundedSender<GatewayNotification>,
        mut shutdown_rx: watch::Receiver<bool>,
    ) {
        let mut session = SessionState::default();
        let mut backoff = self.config.initial_backoff;

        loop {
            if *shutdown_rx.borrow() {
                let _ = tx.send(GatewayNotification::Status(GatewayStatus::Disconnected));
                return;
            }

            let target_url = if session.can_resume() {
                let _ = tx.send(GatewayNotification::Status(GatewayStatus::Resuming));
                session
                    .resume_gateway_url
                    .clone()
                    .unwrap_or_else(|| self.config.gateway_url.clone())
            } else {
                let _ = tx.send(GatewayNotification::Status(GatewayStatus::Connecting));
                self.config.gateway_url.clone()
            };

            match self
                .run_single_session(&target_url, &mut session, &tx, &mut shutdown_rx)
                .await
            {
                Ok(SessionOutcome::Shutdown) => {
                    let _ = tx.send(GatewayNotification::Status(GatewayStatus::Disconnected));
                    return;
                }
                Ok(SessionOutcome::Fatal(reason)) => {
                    let _ = tx.send(GatewayNotification::Status(GatewayStatus::Disconnected));
                    let _ = tx.send(GatewayNotification::FatalError(reason));
                    return;
                }
                Ok(SessionOutcome::Reconnect { reset_session }) => {
                    if reset_session {
                        session.clear();
                    }
                    backoff = self.config.initial_backoff;
                }
                Err(GatewayError::AuthenticationFailed(code)) => {
                    let _ = tx.send(GatewayNotification::Status(GatewayStatus::Disconnected));
                    let _ = tx.send(GatewayNotification::FatalError(format!(
                        "Ошибка авторизации Gateway (код {code})"
                    )));
                    return;
                }
                Err(err) => {
                    warn!(error = %err, "gateway session ended with error, scheduling reconnect");
                }
            }

            let _ = tx.send(GatewayNotification::Status(GatewayStatus::Reconnecting));
            tokio::select! {
                _ = tokio::time::sleep(backoff) => {}
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        let _ = tx.send(GatewayNotification::Status(GatewayStatus::Disconnected));
                        return;
                    }
                }
            }
            backoff = (backoff * 2).min(self.config.max_backoff);
        }
    }

    async fn run_single_session(
        &self,
        url_str: &str,
        session: &mut SessionState,
        tx: &mpsc::UnboundedSender<GatewayNotification>,
        shutdown_rx: &mut watch::Receiver<bool>,
    ) -> Result<SessionOutcome, GatewayError> {
        let mut ws = connect_websocket(url_str, &self.config.proxy).await?;
        let _ = tx.send(GatewayNotification::Status(GatewayStatus::Handshaking));

        let mut decompressor = ZlibStreamDecompressor::new();

        // 1. Wait for HELLO (op 10)
        let hello_payload = read_gateway_payload(&mut ws, &mut decompressor)
            .await?
            .ok_or_else(|| GatewayError::Closed("closed before HELLO".to_string()))?;

        if hello_payload.op != GatewayOpcode::Hello {
            return Err(GatewayError::Closed(format!(
                "expected HELLO (op 10), got {:?}",
                hello_payload.op
            )));
        }

        let hello: HelloData = serde_json::from_value(
            hello_payload
                .d
                .ok_or_else(|| GatewayError::Closed("HELLO missing data".to_string()))?,
        )?;

        let mut hb = HeartbeatTracker::new(hello.heartbeat_interval);

        // 2. Send IDENTIFY or RESUME
        if let (Some(session_id), Some(seq)) = (&session.session_id, session.last_seq) {
            info!("sending Gateway RESUME");
            let resume = GatewayPayload {
                op: GatewayOpcode::Resume,
                d: Some(serde_json::to_value(ResumeData {
                    token: self.token.expose().to_string(),
                    session_id: session_id.clone(),
                    seq,
                })?),
                s: None,
                t: None,
            };
            send_payload(&mut ws, &resume).await?;
        } else {
            info!("sending Gateway IDENTIFY");
            let identify = GatewayPayload {
                op: GatewayOpcode::Identify,
                d: Some(serde_json::to_value(IdentifyData {
                    token: self.token.expose().to_string(),
                    properties: IdentifyProperties {
                        os: std::env::consts::OS.to_string(),
                        browser: "NoxCord".to_string(),
                        device: "NoxCord".to_string(),
                    },
                    intents: self.config.intents,
                    compress: Some(false),
                })?),
                s: None,
                t: None,
            };
            send_payload(&mut ws, &identify).await?;
        }

        let first_tick = tokio::time::Instant::now() + hb.initial_jitter();
        let mut hb_interval = tokio::time::interval_at(first_tick, hb.interval());

        // 3. Main event loop
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        let _ = ws.close(None).await;
                        return Ok(SessionOutcome::Shutdown);
                    }
                }
                _ = hb_interval.tick() => {
                    if !hb.can_send_next() {
                        warn!("missed heartbeat ACK (zombie connection), forcing reconnect");
                        let _ = ws.close(None).await;
                        return Ok(SessionOutcome::Reconnect { reset_session: false });
                    }
                    let ping = GatewayPayload {
                        op: GatewayOpcode::Heartbeat,
                        d: session.last_seq.map(serde_json::Value::from),
                        s: None,
                        t: None,
                    };
                    send_payload(&mut ws, &ping).await?;
                    hb.mark_sent();
                    debug!("sent Gateway heartbeat");
                }
                frame = ws.next() => {
                    let Some(frame) = frame else {
                        return Ok(SessionOutcome::Reconnect { reset_session: false });
                    };
                    let msg = frame?;
                    match msg {
                        WsMessage::Text(text) => {
                            let payload: GatewayPayload = serde_json::from_str(&text)?;
                            if let Some(outcome) = handle_payload(payload, session, &mut hb, &mut ws, tx).await? {
                                return Ok(outcome);
                            }
                        }
                        WsMessage::Binary(bin) => {
                            if let Some(bytes) = decompressor.push_chunk(&bin)? {
                                let payload: GatewayPayload = serde_json::from_slice(&bytes)?;
                                if let Some(outcome) = handle_payload(payload, session, &mut hb, &mut ws, tx).await? {
                                    return Ok(outcome);
                                }
                            }
                        }
                        WsMessage::Close(frame) => {
                            if let Some(cf) = frame {
                                let code: u16 = cf.code.into();
                                warn!(code, reason = %cf.reason, "gateway closed by server");
                                if is_fatal_close_code(code) {
                                    return Err(GatewayError::AuthenticationFailed(code));
                                }
                            }
                            return Ok(SessionOutcome::Reconnect { reset_session: false });
                        }
                        WsMessage::Ping(data) => {
                            ws.send(WsMessage::Pong(data)).await?;
                        }
                        WsMessage::Pong(_) | WsMessage::Frame(_) => {}
                    }
                }
            }
        }
    }
}

async fn handle_payload(
    payload: GatewayPayload,
    session: &mut SessionState,
    hb: &mut HeartbeatTracker,
    ws: &mut WsStream,
    tx: &mpsc::UnboundedSender<GatewayNotification>,
) -> Result<Option<SessionOutcome>, GatewayError> {
    if let Some(seq) = payload.s {
        session.last_seq = Some(seq);
    }

    match payload.op {
        GatewayOpcode::Dispatch => {
            if let (Some(event_name), Some(data)) = (payload.t, payload.d) {
                match GatewayDispatchEvent::parse(&event_name, data) {
                    Ok(event) => {
                        match &event {
                            GatewayDispatchEvent::Ready(ready) => {
                                session.session_id = Some(ready.session_id.clone());
                                if let Some(resume_url) = &ready.resume_gateway_url {
                                    session.resume_gateway_url = Some(ensure_gateway_query(resume_url));
                                }
                                let _ = tx.send(GatewayNotification::Status(GatewayStatus::Connected));
                            }
                            GatewayDispatchEvent::Resumed => {
                                let _ = tx.send(GatewayNotification::Status(GatewayStatus::Connected));
                            }
                            _ => {}
                        }
                        let _ = tx.send(GatewayNotification::Dispatch(event));
                    }
                    Err(err) => {
                        warn!(event = %event_name, error = %err, "failed to parse dispatch event");
                    }
                }
            }
        }
        GatewayOpcode::Heartbeat => {
            let reply = GatewayPayload {
                op: GatewayOpcode::Heartbeat,
                d: session.last_seq.map(serde_json::Value::from),
                s: None,
                t: None,
            };
            send_payload(ws, &reply).await?;
        }
        GatewayOpcode::HeartbeatAck => {
            hb.mark_ack();
            debug!("received Gateway heartbeat ACK");
        }
        GatewayOpcode::Reconnect => {
            info!("server requested Gateway RECONNECT");
            let _ = ws.close(None).await;
            return Ok(Some(SessionOutcome::Reconnect {
                reset_session: false,
            }));
        }
        GatewayOpcode::InvalidSession => {
            let resumable = payload
                .d
                .as_ref()
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            warn!(resumable, "received Gateway INVALID_SESSION");
            let _ = ws.close(None).await;
            return Ok(Some(SessionOutcome::Reconnect {
                reset_session: !resumable,
            }));
        }
        _ => {}
    }

    Ok(None)
}

fn ensure_gateway_query(base: &str) -> String {
    if base.contains('?') {
        base.to_string()
    } else {
        format!(
            "{}/?v=10&encoding=json&compress=zlib-stream",
            base.trim_end_matches('/')
        )
    }
}

fn is_fatal_close_code(code: u16) -> bool {
    matches!(code, 4004 | 4010 | 4011 | 4012 | 4013 | 4014)
}

async fn send_payload(ws: &mut WsStream, payload: &GatewayPayload) -> Result<(), GatewayError> {
    let text = serde_json::to_string(payload)?;
    ws.send(WsMessage::Text(text)).await?;
    Ok(())
}

async fn read_gateway_payload(
    ws: &mut WsStream,
    decompressor: &mut ZlibStreamDecompressor,
) -> Result<Option<GatewayPayload>, GatewayError> {
    while let Some(frame) = ws.next().await {
        match frame? {
            WsMessage::Text(text) => {
                return Ok(Some(serde_json::from_str(&text)?));
            }
            WsMessage::Binary(bin) => {
                if let Some(bytes) = decompressor.push_chunk(&bin)? {
                    return Ok(Some(serde_json::from_slice(&bytes)?));
                }
            }
            WsMessage::Close(_) => return Ok(None),
            WsMessage::Ping(p) => {
                ws.send(WsMessage::Pong(p)).await?;
            }
            WsMessage::Pong(_) | WsMessage::Frame(_) => {}
        }
    }
    Ok(None)
}

async fn connect_websocket(url_str: &str, proxy: &ProxyConfig) -> Result<WsStream, GatewayError> {
    let Some(proxy_url_str) = proxy.active_url() else {
        let (ws, _) = tokio_tungstenite::connect_async(url_str).await?;
        return Ok(ws);
    };

    let target_url = Url::parse(url_str)?;
    let target_host = target_url
        .host_str()
        .ok_or_else(|| GatewayError::Proxy("gateway URL missing host".to_string()))?
        .to_string();
    let target_port = target_url
        .port_or_known_default()
        .ok_or_else(|| GatewayError::Proxy("gateway URL missing port".to_string()))?;

    let proxy_url = Url::parse(proxy_url_str)?;
    let proxy_host = proxy_url
        .host_str()
        .ok_or_else(|| GatewayError::Proxy("proxy URL missing host".to_string()))?;
    let proxy_port = proxy_url
        .port_or_known_default()
        .ok_or_else(|| GatewayError::Proxy("proxy URL missing port".to_string()))?;

    let tcp: TcpStream = match proxy_url.scheme() {
        "socks5" | "socks5h" => {
            let proxy_addr = (proxy_host, proxy_port);
            let target_addr = (target_host.as_str(), target_port);
            let stream = if !proxy_url.username().is_empty() {
                Socks5Stream::connect_with_password(
                    proxy_addr,
                    target_addr,
                    proxy_url.username(),
                    proxy_url.password().unwrap_or(""),
                )
                .await
                .map_err(|e| GatewayError::Proxy(e.to_string()))?
            } else {
                Socks5Stream::connect(proxy_addr, target_addr)
                    .await
                    .map_err(|e| GatewayError::Proxy(e.to_string()))?
            };
            stream.into_inner()
        }
        "http" | "https" => {
            let mut stream = TcpStream::connect((proxy_host, proxy_port)).await?;
            let connect_req = format!(
                "CONNECT {target_host}:{target_port} HTTP/1.1\r\nHost: {target_host}:{target_port}\r\n\r\n"
            );
            stream.write_all(connect_req.as_bytes()).await?;

            let mut reader = BufReader::new(&mut stream);
            let mut status_line = String::new();
            reader.read_line(&mut status_line).await?;
            if !status_line.contains("200") {
                return Err(GatewayError::Proxy(format!(
                    "HTTP proxy CONNECT failed: {}",
                    status_line.trim()
                )));
            }
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).await?;
                if line == "\r\n" || line.is_empty() {
                    break;
                }
            }
            stream
        }
        scheme => {
            return Err(GatewayError::Proxy(format!(
                "unsupported proxy scheme: {scheme}"
            )));
        }
    };

    let (ws, _) = tokio_tungstenite::client_async_tls(url_str, tcp).await?;
    Ok(ws)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn gateway_handshake_dispatch_and_resume_flow() {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock gateway");
        let addr = listener.local_addr().expect("local addr");

        // Spawn mock Discord Gateway server handling 2 connections (Identify, then Resume)
        let server_task = tokio::spawn(async move {
            // Connection 1: Hello -> Identify -> READY -> MESSAGE_CREATE -> drop
            let (stream1, _) = listener.accept().await.expect("accept conn 1");
            let mut ws1 = tokio_tungstenite::accept_async(stream1)
                .await
                .expect("ws accept 1");

            let hello = serde_json::json!({
                "op": 10,
                "d": { "heartbeat_interval": 200 }
            });
            ws1.send(WsMessage::Text(hello.to_string()))
                .await
                .expect("send hello");

            // Expect IDENTIFY (op 2)
            let identify_msg = ws1.next().await.expect("identify").expect("ws frame");
            let identify: GatewayPayload =
                serde_json::from_str(identify_msg.to_text().expect("text")).expect("json");
            assert_eq!(identify.op, GatewayOpcode::Identify);

            // Send READY
            let ready = serde_json::json!({
                "op": 0,
                "s": 1,
                "t": "READY",
                "d": {
                    "v": 10,
                    "user": { "id": "10", "username": "nox" },
                    "session_id": "sess_123",
                    "resume_gateway_url": format!("ws://{addr}"),
                    "guilds": [],
                    "private_channels": []
                }
            });
            ws1.send(WsMessage::Text(ready.to_string()))
                .await
                .expect("send ready");

            // Send MESSAGE_CREATE
            let msg_create = serde_json::json!({
                "op": 0,
                "s": 2,
                "t": "MESSAGE_CREATE",
                "d": {
                    "id": "500",
                    "channel_id": "200",
                    "author": { "id": "10", "username": "nox" },
                    "content": "ping from mock gateway",
                    "timestamp": "2026-12-07T12:00:00Z"
                }
            });
            ws1.send(WsMessage::Text(msg_create.to_string()))
                .await
                .expect("send message");

            // Request RECONNECT (op 7)
            let reconnect = serde_json::json!({ "op": 7 });
            ws1.send(WsMessage::Text(reconnect.to_string()))
                .await
                .expect("send reconnect");
            let _ = ws1.close(None).await;

            // Connection 2: Hello -> Resume -> RESUMED
            let (stream2, _) = listener.accept().await.expect("accept conn 2");
            let mut ws2 = tokio_tungstenite::accept_async(stream2)
                .await
                .expect("ws accept 2");

            ws2.send(WsMessage::Text(hello.to_string()))
                .await
                .expect("send hello 2");

            let resume_msg = ws2.next().await.expect("resume").expect("ws frame");
            let resume: GatewayPayload =
                serde_json::from_str(resume_msg.to_text().expect("text")).expect("json");
            assert_eq!(resume.op, GatewayOpcode::Resume);
            let resume_data: ResumeData =
                serde_json::from_value(resume.d.expect("resume d")).expect("resume data");
            assert_eq!(resume_data.session_id, "sess_123");
            assert_eq!(resume_data.seq, 2);

            let resumed = serde_json::json!({
                "op": 0,
                "s": 3,
                "t": "RESUMED",
                "d": {}
            });
            ws2.send(WsMessage::Text(resumed.to_string()))
                .await
                .expect("send resumed");

            // Keep alive briefly until client shuts down
            let _ = ws2.next().await;
        });

        let (tx, mut rx) = mpsc::unbounded_channel();
        let (shutdown_tx, shutdown_rx) = watch::channel(false);

        let client = GatewayClient::new(
            SecretToken::new("mock_token"),
            GatewayConfig {
                gateway_url: format!("ws://{addr}"),
                initial_backoff: Duration::from_millis(20),
                max_backoff: Duration::from_millis(100),
                ..GatewayConfig::default()
            },
        );

        let client_task = tokio::spawn(client.run(tx, shutdown_rx));

        let mut saw_ready = false;
        let mut saw_message = false;
        let mut saw_resumed = false;

        let timeout = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(note) = rx.recv().await {
                if let GatewayNotification::Dispatch(evt) = note {
                    match evt {
                        GatewayDispatchEvent::Ready(_) => saw_ready = true,
                        GatewayDispatchEvent::MessageCreate(m) => {
                            assert_eq!(m.content, "ping from mock gateway");
                            saw_message = true;
                        }
                        GatewayDispatchEvent::Resumed => {
                            saw_resumed = true;
                            break;
                        }
                        _ => {}
                    }
                }
            }
        })
        .await;

        let _ = shutdown_tx.send(true);
        let _ = client_task.await;
        let _ = server_task.await;

        assert!(timeout.is_ok(), "timed out waiting for gateway flow");
        assert!(saw_ready);
        assert!(saw_message);
        assert!(saw_resumed);
    }
}
