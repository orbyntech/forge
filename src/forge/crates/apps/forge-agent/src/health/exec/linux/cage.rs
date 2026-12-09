//! The cgroup each run is placed in.

use super::*;

/// The cgroup of one run: everything the worker starts stays in it,
/// whatever session or process group it makes for itself, and the
/// kernel kills all of it at once.
pub(crate) struct Cage {
    pub(crate) path: PathBuf,
}

impl Cage {
    /// Creates (or empties and reuses) the cgroup for `r` with its
    /// limits. `None` where this node has no cgroup v2 that can do it.
    pub(crate) async fn create(r: &CheckRef) -> Option<Self> {
        use tokio::fs;
        let root = Path::new(CGROUP_ROOT);
        let has =
            |controllers: &str| ["pids", "memory"].iter().all(|c| controllers.split_whitespace().any(|x| x == *c));

        // cgroup v2 only: v1 and hybrid layouts have no such file here.
        let available = fs::read_to_string(root.join("cgroup.controllers")).await.ok()?;
        if !has(&available) {
            return None;
        }

        let parent = root.join(CGROUP_PARENT);
        match fs::create_dir(&parent).await {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return None,
        }

        // The controllers must be handed down twice: root to the
        // parent, the parent to the run. Writing what is already set
        // is not an error; whether it worked is read back.
        let _ = fs::write(root.join("cgroup.subtree_control"), "+pids +memory").await;

        if !has(&fs::read_to_string(parent.join("cgroup.controllers")).await.ok()?) {
            return None;
        }

        let _ = fs::write(parent.join("cgroup.subtree_control"), "+pids +memory").await;
        let path = parent.join(format!("{}--{}--{}--{}", r.environment, r.app, r.purpose.as_str(), r.check));
        let cage = Self { path };
        match fs::create_dir(&cage.path).await {
            Ok(()) => {}
            // Left by a run that was cut short: nothing of it may live on.
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => cage.kill(),
            Err(_) => return None,
        }

        // Without the kill switch and both limits there is no cage.
        if fs::metadata(cage.path.join("cgroup.kill")).await.is_err() {
            return None;
        }

        fs::write(cage.path.join("pids.max"), PIDS_MAX.to_string()).await.ok()?;
        fs::write(cage.path.join("memory.max"), MEMORY_MAX.to_string()).await.ok()?;

        // Where the kernel has them: no swap, and an out-of-memory kill takes the whole run.
        let _ = fs::write(cage.path.join("memory.swap.max"), "0").await;
        let _ = fs::write(cage.path.join("memory.oom.group"), "1").await;

        Some(cage)
    }

    /// Moves a process into the cgroup; its children are born in it.
    pub(crate) async fn add(&self, pid: u32) -> bool {
        tokio::fs::write(self.path.join("cgroup.procs"), pid.to_string()).await.is_ok()
    }

    /// Kills every process in the cgroup. A write to a cgroup control
    /// file does not block, so it is done in place, also from `Drop`.
    pub(crate) fn kill(&self) {
        let _ = std::fs::write(self.path.join("cgroup.kill"), "1");
    }

    /// Kills what is left and removes the cgroup once it is empty.
    pub(crate) async fn end(self) {
        self.kill();
        for _ in 0..50 {
            if tokio::fs::remove_dir(&self.path).await.is_ok() {
                return;
            }

            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        // Still dying: the next run of the check empties and reuses it.
    }
}

impl Drop for Cage {
    fn drop(&mut self) {
        // Also when the agent disconnects mid-run and the future is dropped.
        self.kill();
    }
}
