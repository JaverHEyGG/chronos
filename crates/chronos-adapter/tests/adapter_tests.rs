use chronos_adapter::{AdapterServerContext, start_tcp_server};
use chronos_patch::{HookRegistry, PatchEngine};
use chronos_protocol::ServerMessage;
use chronos_storage::Storage;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::broadcast;

#[tokio::test]
async fn rejects_invalid_protocol_version() {
    let (live_tx, _) = broadcast::channel(32);
    let srv = start_tcp_server(
        "127.0.0.1:0",
        AdapterServerContext {
            storage: Storage::open_in_memory().unwrap(),
            patch_engine: PatchEngine::new(vec![]),
            hook_registry: HookRegistry::new(),
            live_tx,
        },
    )
    .await
    .unwrap();

    let stream = TcpStream::connect(srv.local_addr).await.unwrap();
    let (r, mut w) = stream.into_split();
    let mut reader = BufReader::new(r);

    let bad_hello = r#"{"type":"hello","protocol":99,"game":{"id":"x","name":"X","version":"1"},"adapter":{"name":"a","version":"1"}}"#;
    w.write_all(bad_hello.as_bytes()).await.unwrap();
    w.write_all(b"\n").await.unwrap();
    w.flush().await.unwrap();

    let mut line = String::new();
    reader.read_line(&mut line).await.unwrap();
    let msg: ServerMessage = serde_json::from_str(&line).unwrap();
    match msg {
        ServerMessage::Error { message } => assert!(message.contains("unsupported protocol")),
        other => panic!("expected Error, got {other:?}"),
    }
}
