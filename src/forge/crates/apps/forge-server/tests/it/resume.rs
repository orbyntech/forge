//! Acceptance: killing the control plane mid-job and restarting it resumes
//! the job from the last completed step.

use std::process::{Child, Command, Stdio};
use std::time::Duration;

use serde_json::{Value, json};

use crate::common::{ADMIN_EMAIL, Client, PASSWORD};

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

struct Instance {
    config: std::path::PathBuf,
}

impl Instance {
    fn new(dir: &std::path::Path) -> (Self, String) {
        let api = free_port();
        let agent = free_port();
        let data = dir.join("data").display().to_string().replace('\\', "/");
        let toml = format!(
            "data_dir = '{data}'\napi_listen = '127.0.0.1:{api}'\nagent_listen = '127.0.0.1:{agent}'\n\
             public_url = 'http://127.0.0.1:{api}'\ncookie_secure = false\n\n[jobs]\nlease_secs = 3\nconcurrency = 2\npoll_ms = 100\n"
        );
        let config = dir.join("forge.toml");
        std::fs::write(&config, toml).unwrap();

        (Self { config }, format!("http://127.0.0.1:{api}"))
    }

    fn command(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_forge-server"));
        c.arg("--config").arg(&self.config).env("RUST_LOG", "warn").stdout(Stdio::null()).stderr(Stdio::null());

        c
    }

    fn init(&self) {
        let status = self
            .command()
            .args(["init", "--email", ADMIN_EMAIL])
            .env("FORGE_ADMIN_PASSWORD", PASSWORD)
            .status()
            .unwrap();
        assert!(status.success());
    }

    async fn serve(&self, base: &str) -> Child {
        let mut child = self.command().arg("serve").spawn().unwrap();

        for _ in 0..100 {
            if reqwest::get(format!("{base}/api/health")).await.is_ok_and(|r| r.status().is_success()) {
                return child;
            }

            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        let _ = child.kill();
        let _ = child.wait();
        panic!("server did not become healthy");
    }
}

/// GETs `path`, retrying transport errors for up to 10 seconds: this test
/// kills and restarts the server, and under load a request can meet a reset
/// connection (#320). HTTP errors are not retried.
async fn get_retrying(c: &Client, path: &str) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);

    loop {
        match c.try_call(reqwest::Method::GET, path, None).await {
            Ok((_, body)) => return body,
            Err(e) => assert!(tokio::time::Instant::now() < deadline, "GET {path} kept failing: {e}"),
        }

        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn steps(c: &Client, job: &str) -> Vec<Value> {
    get_retrying(c, &format!("/api/v1/jobs/{job}/steps")).await.as_array().cloned().unwrap_or_default()
}

/// Polls job `id` until it ends, riding out connection resets like [`steps`].
async fn wait_job(c: &Client, id: &str, timeout: Duration) -> Value {
    let deadline = tokio::time::Instant::now() + timeout;

    loop {
        let job = get_retrying(c, &format!("/api/v1/jobs/{id}")).await;

        if matches!(job["status"].as_str(), Some("succeeded" | "failed" | "cancelled")) {
            return job;
        }

        assert!(tokio::time::Instant::now() < deadline, "job {id} did not finish: {job}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn job_survives_control_plane_kill_and_resumes() {
    let dir = tempfile::tempdir().unwrap();
    let (inst, base) = Instance::new(dir.path());
    inst.init();

    let mut first = inst.serve(&base).await;
    let client = Client::login(&base, ADMIN_EMAIL, PASSWORD).await;
    let (_, workspaces) = client.get("/api/v1/workspace").await;
    let org = workspaces["id"].as_str().unwrap().to_owned();

    let (status, job) = client
        .post(
            "/api/v1/jobs",
            json!({ "kind": "diagnostics.sleep", "resource": format!("workspace:{org}"), "payload": { "step_ms": 1500 } }),
        )
        .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{job}");
    let id = job["id"].as_str().unwrap().to_owned();

    // Wait until step 0 has completed and step 1 is running, then hard-kill.
    let mut before = Vec::new();

    for _ in 0..100 {
        before = steps(&client, &id).await;

        if before.len() == 2 && before[0]["status"] == "succeeded" && before[1]["status"] == "running" {
            break;
        }

        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    assert_eq!(before.len(), 2, "did not reach step 1: {before:?}");
    first.kill().unwrap();
    first.wait().unwrap();

    // Restart. The session lives in the database, so the client stays logged in.
    let mut second = inst.serve(&base).await;
    let done = wait_job(&client, &id, Duration::from_secs(30)).await;
    let after = steps(&client, &id).await;
    second.kill().unwrap();
    let _ = second.wait();

    assert_eq!(done["status"], "succeeded", "{done}");
    assert_eq!(done["state"], json!({"step0": "done", "step1": "done", "step2": "done"}));
    assert_eq!(after.len(), 3);
    assert_eq!(after[0]["started_at"], before[0]["started_at"], "completed step 0 was not re-run");
    assert_ne!(after[1]["started_at"], before[1]["started_at"], "interrupted step 1 was re-run after restart");
}

/// The whole server refuses to start when the audit log has entries and its
/// key is gone, makes no new key, and starts again with the old one.
#[tokio::test]
async fn a_missing_audit_key_stops_the_start() {
    let dir = tempfile::tempdir().unwrap();
    let (inst, base) = Instance::new(dir.path());
    inst.init();
    let mut first = inst.serve(&base).await;
    first.kill().unwrap();
    first.wait().unwrap();

    let key = dir.path().join("data/keys/audit.key");
    let away = dir.path().join("audit.key.away");
    std::fs::rename(&key, &away).unwrap();
    let mut child = inst.command().arg("serve").stderr(Stdio::piped()).spawn().unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);

    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }

        if tokio::time::Instant::now() > deadline {
            let _ = child.kill();
            panic!("the server kept running without its audit key");
        }

        tokio::time::sleep(Duration::from_millis(50)).await;
    };

    let mut said = String::new();
    std::io::Read::read_to_string(&mut child.stderr.take().unwrap(), &mut said).unwrap();
    assert!(!status.success());
    assert!(said.contains("backup") && said.contains("audit new-key"), "it names the way out: {said}");
    assert!(!key.exists(), "no replacement was made");

    std::fs::rename(&away, &key).unwrap();
    let mut again = inst.serve(&base).await;
    again.kill().unwrap();
    let _ = again.wait();
}
