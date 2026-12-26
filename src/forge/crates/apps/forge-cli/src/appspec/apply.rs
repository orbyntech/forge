//! Applying flag changes to a definition and building the create body.

use forge_catalog::apps::looks_secret_env;
use serde_json::{Value, json};

use super::{
    AppFlags, RestartPolicy, apply_console, env_secret, list_flag, parse_env, parse_file_ref, parse_tmpfs, set_env,
};
use crate::error::{CliError, Result};

/// Changes to one definition: the flags, the resolved secret values and the
/// variables to drop.
#[derive(Debug)]
pub struct Changes<'a> {
    pub flags: &'a AppFlags,
    pub secrets: Vec<(String, String)>,
    pub unset_env: &'a [String],
}

impl<'a> Changes<'a> {
    /// The flags alone: no secret values, nothing dropped.
    #[cfg(test)]
    pub const fn of(flags: &'a AppFlags) -> Self {
        Self { flags, secrets: Vec::new(), unset_env: &[] }
    }
}

/// Applies `changes` to the definition `body`.
pub fn apply(body: &mut Value, changes: Changes<'_>) -> Result<()> {
    let Some(b) = body.as_object_mut() else {
        return Err(CliError::usage("the definition must be a JSON object"));
    };

    let f = changes.flags;
    if let Some(r) = f.runtime {
        b.insert("runtime".into(), json!(r.as_str()));
    }

    if let Some(i) = &f.image {
        b.insert("image".into(), json!(i));
    }

    if let Some(c) = &f.command {
        b.insert("command".into(), json!(c));
    }

    for (key, list) in [("ports", &f.ports), ("volumes", &f.volumes)] {
        if !list.is_empty() {
            b.insert(key.into(), json!(list_flag(list)));
        }
    }

    if let Some(p) = f.listen_port {
        b.insert("listen_port".into(), json!(p));
    }

    // `--restart` alone sets the matching policy: a stored policy would
    // otherwise win over the flag on the server.
    let policy =
        f.restart_policy.or(f.restart.map(|r| if r { RestartPolicy::UnlessStopped } else { RestartPolicy::No }));

    if let Some(p) = policy {
        b.insert("restart_policy".into(), json!(p.as_str()));
        b.insert("restart".into(), json!(p != RestartPolicy::No));
    }

    if let Some(n) = f.restart_max_attempts {
        b.insert("restart_max_attempts".into(), json!(n));
    }

    if let Some(secs) = f.stop_timeout {
        b.insert("stop_timeout_secs".into(), Value::from(secs));
    }

    // Attempts apply to on-failure only. A count the user asked for is an
    // error under another policy; a stored one is dropped, since the server
    // would otherwise refuse the policy the user just changed.
    if b.get("restart_policy").and_then(Value::as_str) != Some("on-failure") {
        if f.restart_max_attempts.is_some_and(|n| n > 0) {
            return Err(CliError::usage(
                "--restart-max-attempts applies to the on-failure policy only; add --restart-policy on-failure",
            ));
        }

        b.remove("restart_max_attempts");
    }

    let lists = [
        ("cap_add", &f.cap_add),
        ("cap_drop", &f.cap_drop),
        ("dns", &f.dns),
        ("networks", &f.networks),
        ("extra_hosts", &f.extra_hosts),
    ];

    for (key, list) in lists {
        if !list.is_empty() {
            b.insert(key.into(), json!(list_flag(list)));
        }
    }

    if !f.tmpfs.is_empty() {
        let t = list_flag(&f.tmpfs).iter().map(|t| parse_tmpfs(t)).collect::<Result<Vec<_>>>()?;
        b.insert("tmpfs".into(), Value::Array(t));
    }

    if let Some(i) = f.init {
        b.insert("init".into(), json!(i));
    }

    apply_console(b, f)?;

    if let Some(on) = f.inject_log_key {
        b.insert("inject_log_key".into(), Value::Bool(on));
    }

    if let Some(on) = f.collect_logs {
        b.insert("collect_logs".into(), Value::Bool(on));
    }

    if !f.log_files.is_empty() {
        let files: Vec<Value> = f
            .log_files
            .iter()
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
            .map(|p| Value::String(p.to_owned()))
            .collect();
        b.insert("log_files".into(), Value::Array(files));
    }

    if !f.secrets.is_empty() || !f.configs.is_empty() {
        use forge_catalog::secret_files::FileKind;

        let mut refs = Vec::new();

        for s in &f.secrets {
            refs.push(parse_file_ref(s, FileKind::Secret)?);
        }

        for c in &f.configs {
            refs.push(parse_file_ref(c, FileKind::Config)?);
        }

        b.insert(forge_catalog::secret_files::SPEC_KEY.into(), Value::Array(refs));
    }

    for key in changes.unset_env {
        let had = b.get("env").and_then(Value::as_array).is_some_and(|l| l.iter().any(|e| e["key"] == *key));
        if !had {
            return Err(CliError::usage(format!("--unset-env {key}: the service has no such variable")));
        }

        if let Some(list) = b.get_mut("env").and_then(Value::as_array_mut) {
            list.retain(|e| e["key"] != *key);
        }
    }

    // `--env` keeps a stored variable as it is (sealed or plain). A new one
    // is sealed when its name says it holds a secret, the console's default;
    // `--plain-env` overrides that guess.
    for (key, value) in parse_env(&f.env)? {
        let sealed = match env_secret(b, &key) {
            Some(stored) => stored,
            None if looks_secret_env(&key) => {
                crate::errln!(
                    "warning: `{key}` looks like a secret and is stored sealed; use --plain-env {key}=… to keep it readable"
                );
                true
            }
            None => false,
        };

        let entry = if sealed {
            json!({ "key": key, "value": value, "secret": true })
        } else {
            json!({ "key": key, "value": value })
        };

        set_env(b, entry);
    }

    for (key, value) in parse_env(&f.plain_env)? {
        set_env(b, json!({ "key": key, "value": value, "secret": false }));
    }

    for (key, value) in changes.secrets {
        set_env(b, json!({ "key": key, "value": value, "secret": true }));
    }

    Ok(())
}

/// What `forge services create` sends: the file (if any) with the flags applied,
/// in the environment and under the name given.
pub fn create_body(
    file: Option<Value>,
    environment_id: Option<String>,
    name: Option<&str>,
    changes: Changes<'_>,
) -> Result<Value> {
    let mut body = file.unwrap_or_else(|| json!({}));
    apply(&mut body, changes)?;

    if let Some(ns) = environment_id {
        body["environment_id"] = json!(ns);
    }

    if let Some(n) = name {
        body["name"] = json!(n);
    }

    for (field, flag) in [("environment_id", "--environment"), ("name", "--name"), ("runtime", "--runtime")] {
        if body[field].as_str().is_none_or(str::is_empty) {
            return Err(CliError::usage(format!("pass {flag} (or `{field}` in --file)")));
        }
    }

    // A definition made from a stored service has its sealed variables
    // without their values, and a new service has nothing to keep.
    let missing: Vec<&str> = body["env"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["secret"] == true && e["value"].is_null())
        .filter_map(|e| e["key"].as_str())
        .collect();

    if !missing.is_empty() {
        return Err(CliError::usage(format!(
            "the file has no value for the sealed variables {}; pass each with --secret-env KEY=@FILE",
            missing.join(", ")
        )));
    }

    if let Some(b) = body.as_object_mut() {
        b.remove("version");
    }

    Ok(body)
}
