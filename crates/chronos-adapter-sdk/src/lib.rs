use std::io::{BufRead, BufReader, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use chronos_protocol::{
    AdapterInfo, ClientMessage, EventKind, GameInfo, HookSpec, PROTOCOL_VERSION, RecordingId,
    ServerMessage,
};
use serde_json::{Map, Value};
use thiserror::Error;

const DEFAULT_DECIDE_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Debug, Error)]
pub enum SdkError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("server error: {0}")]
    Server(String),
    #[error("unexpected server response")]
    UnexpectedResponse,
}

pub type Result<T> = std::result::Result<T, SdkError>;

pub struct HelloConfig {
    pub game: GameInfo,
    pub adapter: AdapterInfo,
    pub capabilities: Vec<String>,
    pub hooks: Vec<HookSpec>,
    pub seed: Option<u64>,
}

pub struct ChronosClient {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
    next_cid: u64,
    next_req: u64,
    pub session_id: String,
    pub recording_id: Option<RecordingId>,
}

impl ChronosClient {
    pub fn connect(addr: impl ToSocketAddrs, hello: HelloConfig) -> Result<Self> {
        let addr_list: Vec<_> = addr.to_socket_addrs()?.collect();
        let first = addr_list
            .first()
            .copied()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "empty address"))?;
        let stream = TcpStream::connect_timeout(&first, Duration::from_secs(2))?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(DEFAULT_DECIDE_TIMEOUT))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;

        let writer = stream.try_clone()?;
        let mut reader = BufReader::new(stream);

        let hello_msg = ClientMessage::Hello {
            protocol: PROTOCOL_VERSION,
            game: hello.game,
            adapter: hello.adapter,
            capabilities: hello.capabilities,
            hooks: hello.hooks,
            seed: hello.seed,
        };
        let mut line = serde_json::to_string(&hello_msg)?;
        line.push('\n');
        let mut w = writer.try_clone()?;
        w.write_all(line.as_bytes())?;
        w.flush()?;

        let mut resp_line = String::new();
        reader.read_line(&mut resp_line)?;
        if resp_line.is_empty() {
            return Err(SdkError::UnexpectedResponse);
        }
        let server_msg: ServerMessage = serde_json::from_str(&resp_line)?;
        match server_msg {
            ServerMessage::Welcome {
                session_id,
                recording_id,
            } => Ok(Self {
                reader,
                writer,
                next_cid: 1,
                next_req: 1,
                session_id,
                recording_id,
            }),
            ServerMessage::Error { message } => Err(SdkError::Server(message)),
            _ => Err(SdkError::UnexpectedResponse),
        }
    }

    pub fn event(
        &mut self,
        kind: EventKind,
        name: impl Into<String>,
        params: Map<String, Value>,
        result: Option<Value>,
        parent_cid: Option<u64>,
    ) -> Result<u64> {
        let cid = self.next_cid;
        self.next_cid += 1;
        let msg = ClientMessage::Event {
            cid,
            kind,
            name: name.into(),
            params,
            result,
            parent_cid,
        };
        self.send(&msg)?;
        Ok(cid)
    }

    pub fn snapshot(
        &mut self,
        after_cid: u64,
        label: impl Into<String>,
        state: Value,
    ) -> Result<()> {
        let msg = ClientMessage::Snapshot {
            after_cid,
            label: label.into(),
            state,
        };
        self.send(&msg)
    }

    pub fn decide(
        &mut self,
        hook: impl Into<String>,
        context: Map<String, Value>,
        default: Value,
    ) -> Value {
        let req_id = format!("req-{}", self.next_req);
        self.next_req += 1;
        let msg = ClientMessage::Decide {
            request_id: req_id.clone(),
            hook: hook.into(),
            context,
            default: default.clone(),
        };
        if self.send(&msg).is_err() {
            return default;
        }
        let mut resp_line = String::new();
        if self.reader.read_line(&mut resp_line).is_err() || resp_line.is_empty() {
            return default;
        }
        match serde_json::from_str::<ServerMessage>(&resp_line) {
            Ok(ServerMessage::Decision {
                request_id, value, ..
            }) if request_id == req_id => value,
            _ => default,
        }
    }

    pub fn close(mut self) -> Result<()> {
        self.send(&ClientMessage::Bye)
    }

    fn send(&mut self, msg: &ClientMessage) -> Result<()> {
        let mut line = serde_json::to_string(msg)?;
        line.push('\n');
        self.writer.write_all(line.as_bytes())?;
        self.writer.flush()?;
        Ok(())
    }
}
