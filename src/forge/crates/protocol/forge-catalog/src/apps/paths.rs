//! Where an app lives on a node: paths, users, units and launchers.

use super::*;

impl AppSpec {
    /// `<ns>-<name>`: unit and container suffix.
    #[must_use]
    pub fn key(&self) -> String {
        format!("{}-{}", self.environment, self.name)
    }

    /// Where a release's fetched code lives: `<home>/releases/<release>`.
    #[must_use]
    pub fn release_dir(&self) -> String {
        format!("{}/releases/{}", self.home(), self.release)
    }

    /// `--<slot>` for a slot, empty for the single instance.
    #[must_use]
    pub fn slot_suffix(&self) -> String {
        if self.slot.is_empty() { String::new() } else { format!("--{}", self.slot) }
    }

    /// The root-only folder of this copy's secret and config files (D-179).
    #[must_use]
    pub fn secrets_dir(&self) -> String {
        crate::secret_files::host_dir(&self.environment, &self.name, &self.slot_suffix())
    }

    /// The container that runs this service now: the adopted one until the
    /// first deploy (D-180), otherwise [`Self::unit`].
    #[must_use]
    pub fn current_container(&self) -> String {
        if self.adopted_container.is_empty() { self.unit() } else { self.adopted_container.clone() }
    }

    /// The systemd unit (without `.service`) that runs this service: the
    /// adopted unit (D-186), otherwise [`Self::unit`].
    #[must_use]
    pub fn systemd_unit(&self) -> String {
        if self.adopted_unit.is_empty() {
            self.unit()
        } else {
            self.adopted_unit.trim_end_matches(".service").to_owned()
        }
    }

    /// systemd unit (without suffix) or container name; slots add `--a`/`--b`.
    #[must_use]
    pub fn unit(&self) -> String {
        format!("forge-app-{}{}", self.key(), self.slot_suffix())
    }

    /// The GECOS comment that marks the app's own account as Forge's (D-081).
    /// The agent adopts an existing account only when it carries exactly this
    /// mark, so it never takes over a system or human account.
    #[must_use]
    pub fn user_mark(&self) -> String {
        app_user_mark(&self.environment, &self.name)
    }

    /// Names for the app's own system account, in order of preference
    /// (D-081): `<environment>-<app>`, readable in `ps`, `ls -l` and audit
    /// records, when it fits Linux's 32 characters; then the same shortened
    /// with a hash suffix, used when the readable name is too long or an
    /// account Forge did not create already has it. Slugs start with a
    /// letter and use `a-z`, `0-9` and `-`, so every name is a valid user name.
    #[must_use]
    pub fn user_candidates(&self) -> Vec<String> {
        app_user_candidates(&self.environment, &self.name)
    }

    /// The account name before D-081 (`fa-<app>-<hash>`). The next deploy
    /// renames it to the readable name and keeps its uid, so file ownership
    /// survives.
    #[must_use]
    pub fn legacy_user(&self) -> String {
        let name: String = self.name.chars().take(22).collect();
        format!("fa-{}-{}", name.trim_end_matches('-'), short_hash(&self.key()))
    }

    /// The folders this service's log files may be in: its own folder and
    /// the host side of its bind mounts.
    #[must_use]
    pub fn log_file_roots(&self) -> Vec<String> {
        let mut roots = vec![self.home()];
        roots.extend(self.volumes.iter().filter_map(|v| volume_host_path(v)).map(str::to_owned));

        roots
    }

    #[must_use]
    pub fn home(&self) -> String {
        app_home(&self.environment, &self.name)
    }

    #[must_use]
    pub fn env_path(&self) -> String {
        format!("/etc/forge/apps/{}/{}{}.env", self.environment, self.name, self.slot_suffix())
    }

    #[must_use]
    pub fn launcher(&self) -> String {
        format!("{}/.forge/{}", self.home(), self.launcher_file())
    }

    /// The launcher's file name in `<home>/.forge`.
    #[must_use]
    pub fn launcher_file(&self) -> String {
        format!("run{}.sh", self.slot_suffix())
    }

    /// The default `FORGE_LOG_URL` for this runtime (D-142): where the app
    /// sends Seq/CLEF logs, the node's local listener. A value the app sets
    /// itself wins.
    #[must_use]
    pub fn log_url(&self) -> &'static str {
        if self.runtime == Runtime::Container { LOG_URL_CONTAINER } else { LOG_URL_HOST }
    }

    /// `KEY=value` lines, valid for systemd `EnvironmentFile=` and `docker --env-file`.
    #[must_use]
    pub fn env_file(&self) -> String {
        let mut s = format!("# Managed by Orbyn Forge: {}/{}\n", self.environment, self.name);

        for (k, v) in &self.env {
            s.push_str(k);
            s.push('=');
            s.push_str(v);
            s.push('\n');
        }

        s
    }

    #[must_use]
    pub fn launcher_script(&self) -> String {
        format!(
            "#!/bin/sh\n# Managed by Orbyn Forge: {}/{}\n{}exec {}\n",
            self.environment,
            self.name,
            self.runtime_env(),
            self.command.trim()
        )
    }

    /// Shell lines that put the app's runtimes on `PATH` and set their usual
    /// variables. Versions are validated against the catalog, so they are safe
    /// to interpolate.
    pub(crate) fn runtime_env(&self) -> String {
        let mut s = String::new();

        for d in &self.dependencies {
            let v = &d.version;

            match d.package.as_str() {
                "dotnet" => s.push_str(&format!("DOTNET_ROOT=/opt/forge/pkgs/dotnet/{v}; export DOTNET_ROOT\nPATH=\"$DOTNET_ROOT:$PATH\"\n")),
                "go" => s.push_str(&format!("GOROOT=/opt/forge/pkgs/go/{v}; export GOROOT\nPATH=\"$GOROOT/bin:$PATH\"\n")),
                "java" => s.push_str("if [ -n \"${FORGE_PKG_JAVA_HOME:-}\" ]; then JAVA_HOME=\"$FORGE_PKG_JAVA_HOME\"; export JAVA_HOME; PATH=\"$JAVA_HOME/bin:$PATH\"; fi\n"),
                _ => {}
            }
        }

        if !self.runtime_links().is_empty() {
            s.push_str(&format!("PATH=\"{}/.forge/bin:$PATH\"\n", self.home()));
        }

        if !s.is_empty() {
            s.push_str("export PATH\n");
        }

        s
    }

    /// Commands that must resolve to a chosen runtime version, as
    /// `(name, target)` links under `<home>/.forge/bin` (e.g. `php` → `/usr/bin/php8.3`).
    #[must_use]
    pub fn runtime_links(&self) -> Vec<(String, String)> {
        self.dependencies
            .iter()
            .filter(|d| d.package == "php")
            .map(|d| ("php".to_owned(), format!("/usr/bin/php{}", d.version)))
            .collect()
    }

    /// Package env files to load: `env_files` plus every runtime dependency.
    #[must_use]
    pub fn pkg_env_files(&self) -> Vec<String> {
        let mut out = self.env_files.clone();

        for d in &self.dependencies {
            if !out.contains(&d.package) {
                out.push(d.package.clone());
            }
        }

        out
    }

    pub(crate) fn working_dir_or_home(&self) -> String {
        if self.working_dir.is_empty() { self.home() } else { self.working_dir.clone() }
    }

    /// The systemd service unit, running as `user` (the app's own account,
    /// resolved on the node).
    #[must_use]
    pub fn service_unit(&self, user: &str) -> String {
        let mut env_files = String::new();

        for f in &self.pkg_env_files() {
            env_files.push_str(&format!("EnvironmentFile=-/etc/forge/pkgs/{f}.env\n"));
        }

        let mut limits = String::new();

        if self.cpu_millis > 0 {
            limits.push_str(&format!("CPUQuota={}%\n", self.cpu_millis.div_ceil(10)));
        }

        if self.memory_mb > 0 {
            limits.push_str(&format!("MemoryMax={}M\n", self.memory_mb));
        }

        let restart = match self.effective_restart() {
            RestartPolicy::No => String::new(),
            RestartPolicy::Always | RestartPolicy::UnlessStopped => "Restart=always\nRestartSec=3\n".to_owned(),
            RestartPolicy::OnFailure => "Restart=on-failure\nRestartSec=3\n".to_owned(),
        };

        // systemd counts every start in a window, the first one included,
        // so n restarts need a burst of n + 1; one day stands in for "ever".
        // The agent resets the count before each deploy and operator start.
        let start_limit = match (self.effective_restart(), self.restart_max_attempts) {
            (RestartPolicy::OnFailure, n) if n > 0 => {
                format!("StartLimitIntervalSec=86400\nStartLimitBurst={}\n", n.saturating_add(1))
            }
            _ => String::new(),
        };

        format!(
            "# Managed by Orbyn Forge\n[Unit]\nDescription=Orbyn Forge app {ns}/{name}\nAfter=network-online.target\nWants=network-online.target\n{start_limit}\n\
             [Service]\nUser={user}\nGroup={user}\nWorkingDirectory={wd}\n{log_env}{env_files}EnvironmentFile={env}\nExecStart={launcher}\n{restart}{limits}\
             NoNewPrivileges=true\nPrivateTmp=true\nProtectSystem=full\nSyslogIdentifier={unit}\n\n[Install]\nWantedBy=multi-user.target\n",
            ns = self.environment,
            name = self.name,
            log_env = log_env(LOG_URL_HOST).iter().map(|(k, v)| format!("Environment={k}={v}\n")).collect::<String>(),
            wd = self.working_dir_or_home(),
            env = self.env_path(),
            launcher = self.launcher(),
            unit = self.unit(),
        )
    }
}
