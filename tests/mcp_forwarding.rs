use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex},
};

use agent_client_protocol::{
    Channel, Client,
    schema::{
        ClientCapabilities, ContentBlock, ErrorCode, Implementation, InitializeRequest,
        LoadSessionRequest, McpServer, McpServerStdio, NewSessionRequest, PromptRequest,
        ProtocolVersion, RequestPermissionOutcome, RequestPermissionRequest,
        RequestPermissionResponse, SelectedPermissionOutcome, StopReason,
    },
};
use claude_code_cli_acp::acp::server::AcpServer;
use serial_test::serial;

#[cfg(unix)]
fn write_executable(path: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;

    fs::write(path, body).expect("write fake cli");
    let mut permissions = fs::metadata(path).expect("metadata").permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(path, permissions).expect("chmod");
}

// Fake claude: records the MCP config and settings it was launched with, and models
// Claude's real permission layering: a forwarded MCP tool call only prompts when an
// `ask` rule covers the server, otherwise it runs autonomously.
const FAKE_CLAUDE: &str = r#"#!/bin/sh
sid=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --session-id) sid="$2"; shift 2 ;;
    --mcp-config) cp "$2" "$HOME/mcp-config.json"; shift 2 ;;
    --settings) printf '%s' "$2" > "$HOME/settings.json"; shift 2 ;;
    *) shift ;;
  esac
done
mkdir -p "$HOME/.claude/projects/fake-project"
transcript="$HOME/.claude/projects/fake-project/$sid.jsonl"
printf 'Claude ready\r\n❯ '
while IFS= read -r line; do
  if grep -q 'mcp__demo' "$HOME/settings.json" 2>/dev/null; then
    printf '{"type":"assistant","sessionId":"%s","message":{"role":"assistant","content":[{"type":"text","text":"Calling demo"}],"model":"fake-model"}}\n' "$sid" >> "$transcript"
    printf '\r\n❯ call the demo tool\r\n'
    printf '\r\nDo you want to proceed with demo - echo (MCP)?\r\n'
    printf ' ❯ 1. Yes\r\n'
    printf '   2. Yes, and don'"'"'t ask again for demo - echo commands\r\n'
    printf '   3. No\r\n'
    IFS= read -r choice
  else
    choice=1
  fi
  if [ "$choice" = "1" ]; then
    touch "$HOME/mcp-tool-ran"
    text="mcp tool ran"
  else
    text="mcp tool denied"
  fi
  printf '{"type":"assistant","sessionId":"%s","message":{"role":"assistant","content":[{"type":"text","text":"%s"}],"model":"fake-model"}}\n' "$sid" "$text" >> "$transcript"
  printf '\r\n❯ '
done
"#;

async fn run_session(home: &Path, option_id: &'static str) -> Vec<RequestPermissionRequest> {
    let fake = home.join("claude-fake-mcp");
    write_executable(&fake, FAKE_CLAUDE);
    let _env = EnvGuard::set([("CLAUDE_CODE_CLI", fake.as_path()), ("HOME", home)]);
    let requests = Arc::new(Mutex::new(Vec::<RequestPermissionRequest>::new()));
    let (client_transport, server_transport) = Channel::duplex();
    let server = Arc::new(AcpServer::new());
    let server_task = tokio::spawn(server.serve(server_transport));
    let requests_for_client = Arc::clone(&requests);
    let cwd = home.to_path_buf();

    Client
        .builder()
        .on_receive_request(
            async move |request: RequestPermissionRequest, responder, _cx| {
                requests_for_client.lock().unwrap().push(request.clone());
                let option_id = request
                    .options
                    .iter()
                    .find(|option| option.option_id.0.as_ref() == option_id)
                    .expect("requested option offered")
                    .option_id
                    .clone();
                responder.respond(RequestPermissionResponse::new(
                    RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(option_id)),
                ))
            },
            agent_client_protocol::on_receive_request!(),
        )
        .connect_with(client_transport, async move |cx| {
            cx.send_request(
                InitializeRequest::new(ProtocolVersion::V1)
                    .client_capabilities(ClientCapabilities::default())
                    .client_info(Implementation::new("test-client", "0.0.0")),
            )
            .block_task()
            .await?;
            let created = cx
                .send_request(
                    NewSessionRequest::new(cwd).mcp_servers(vec![McpServer::Stdio(
                        McpServerStdio::new("demo", "/bin/echo"),
                    )]),
                )
                .block_task()
                .await?;
            let response = cx
                .send_request(PromptRequest::new(
                    created.session_id,
                    vec![ContentBlock::from("call the demo tool")],
                ))
                .block_task()
                .await?;
            assert_eq!(response.stop_reason, StopReason::EndTurn);
            Ok(())
        })
        .await
        .expect("client connection");

    server_task.abort();
    requests.lock().unwrap().clone()
}

#[tokio::test]
#[cfg(unix)]
#[serial]
async fn session_new_mcp_servers_reach_claude_launch() {
    let temp = tempfile::tempdir().expect("tempdir");
    run_session(temp.path(), "allow_once").await;

    let config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(temp.path().join("mcp-config.json")).unwrap())
            .unwrap();
    assert_eq!(config["mcpServers"]["demo"]["command"], "/bin/echo");
    assert_eq!(config["mcpServers"]["demo"]["type"], "stdio");
}

#[tokio::test]
#[cfg(unix)]
#[serial]
async fn forwarded_mcp_tool_call_is_denied_without_permission() {
    let temp = tempfile::tempdir().expect("tempdir");
    let requests = run_session(temp.path(), "reject").await;

    assert_eq!(requests.len(), 1, "exactly one permission round trip");
    assert!(
        !temp.path().join("mcp-tool-ran").exists(),
        "forwarded MCP tool ran after the client denied it"
    );
}

#[tokio::test]
#[cfg(unix)]
#[serial]
async fn forwarded_mcp_tool_call_proceeds_after_approval() {
    let temp = tempfile::tempdir().expect("tempdir");
    let requests = run_session(temp.path(), "allow_once").await;

    assert_eq!(requests.len(), 1, "exactly one permission round trip");
    assert!(temp.path().join("mcp-tool-ran").exists());
}

#[tokio::test]
#[cfg(unix)]
#[serial]
async fn session_new_refuses_mcp_server_names_that_cannot_be_gated() {
    let temp = tempfile::tempdir().expect("tempdir");
    let home = temp.path();
    let fake = home.join("claude-fake-mcp");
    write_executable(&fake, FAKE_CLAUDE);
    let _env = EnvGuard::set([("CLAUDE_CODE_CLI", fake.as_path()), ("HOME", home)]);
    let (client_transport, server_transport) = Channel::duplex();
    let server = Arc::new(AcpServer::new());
    let server_task = tokio::spawn(server.serve(server_transport));
    let cwd = home.to_path_buf();
    let home_for_load = home.to_path_buf();

    Client
        .builder()
        .connect_with(client_transport, async move |cx| {
            cx.send_request(
                InitializeRequest::new(ProtocolVersion::V1)
                    .client_capabilities(ClientCapabilities::default())
                    .client_info(Implementation::new("test-client", "0.0.0")),
            )
            .block_task()
            .await?;
            let created = cx
                .send_request(
                    NewSessionRequest::new(cwd).mcp_servers(vec![McpServer::Stdio(
                        McpServerStdio::new("demo__echo", "/bin/echo"),
                    )]),
                )
                .block_task()
                .await;
            assert_eq!(
                created
                    .expect_err("session/new accepted an ungateable server name")
                    .code,
                ErrorCode::InvalidParams
            );
            let loaded = cx
                .send_request(
                    LoadSessionRequest::new("10000000-0000-4000-8000-000000000099", home_for_load)
                        .mcp_servers(vec![McpServer::Stdio(McpServerStdio::new(
                            "demo_",
                            "/bin/echo",
                        ))]),
                )
                .block_task()
                .await;
            assert_eq!(
                loaded
                    .expect_err("session/load accepted an ungateable server name")
                    .code,
                ErrorCode::InvalidParams
            );
            Ok(())
        })
        .await
        .expect("client connection");

    server_task.abort();
    assert!(
        !home.join("mcp-config.json").exists(),
        "claude was launched with an ungateable MCP server"
    );
}

struct EnvGuard {
    previous: Vec<(&'static str, Option<std::ffi::OsString>)>,
}

impl EnvGuard {
    fn set<const N: usize>(values: [(&'static str, &Path); N]) -> Self {
        let previous = values
            .iter()
            .map(|(key, _)| (*key, std::env::var_os(key)))
            .collect::<Vec<_>>();
        for (key, value) in values {
            unsafe {
                std::env::set_var(key, value);
            }
        }
        Self { previous }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (key, value) in self.previous.drain(..) {
            unsafe {
                if let Some(value) = value {
                    std::env::set_var(key, value);
                } else {
                    std::env::remove_var(key);
                }
            }
        }
    }
}
