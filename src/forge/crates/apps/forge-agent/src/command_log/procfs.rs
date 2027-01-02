//! Reads processes from `/proc`.

use std::collections::HashMap;
use std::io::Read as _;

use super::tracker::{MAX_CMDLINE, Process, Processes, User};

/// The running system.
#[derive(Debug, Default)]
pub(super) struct ProcFs;

fn read(pid: u32, file: &str) -> Option<String> {
    let mut out = Vec::new();
    std::fs::File::open(format!("/proc/{pid}/{file}")).ok()?.take(MAX_CMDLINE as u64).read_to_end(&mut out).ok()?;

    Some(String::from_utf8_lossy(&out).into_owned())
}

/// `pid (name) state parent group …`: the name may hold spaces and brackets.
fn stat(line: &str) -> Option<Process> {
    let (open, close) = (line.find('(')?, line.rfind(')')?);
    let rest: Vec<&str> = line.get(close + 1..)?.split_whitespace().collect();

    Some(Process {
        name: line.get(open + 1..close)?.to_owned(),
        parent: rest.get(1)?.parse().ok()?,
        group: rest.get(2)?.parse().ok()?,
        started: rest.get(19)?.parse().ok()?,
    })
}

impl Processes for ProcFs {
    fn process(&self, pid: u32) -> Option<Process> {
        stat(&read(pid, "stat")?)
    }

    fn arguments(&self, pid: u32) -> Vec<String> {
        let Some(line) = read(pid, "cmdline").filter(|l| !l.is_empty()) else { return Vec::new() };

        line.trim_end_matches('\0').split('\0').map(str::to_owned).collect()
    }

    fn user(&self, pid: u32) -> Option<User> {
        let status = read(pid, "status")?;
        let mut ids = status.lines().find_map(|l| l.strip_prefix("Uid:"))?.split_whitespace().map(str::parse);

        Some(User { real: ids.next()?.ok()?, effective: ids.next()?.ok()? })
    }

    fn directory(&self, pid: u32) -> Option<String> {
        Some(std::fs::read_link(format!("/proc/{pid}/cwd")).ok()?.to_string_lossy().into_owned())
    }

    fn program(&self, pid: u32) -> Option<String> {
        Some(std::fs::read_link(format!("/proc/{pid}/exe")).ok()?.to_string_lossy().into_owned())
    }

    fn account(&self, uid: u32) -> Option<String> {
        let passwd = std::fs::read_to_string("/etc/passwd").ok()?;

        passwd.lines().find_map(|l| {
            let mut f = l.split(':');
            let (name, id) = (f.next()?, f.nth(1)?);

            (id.parse() == Ok(uid)).then(|| name.to_owned())
        })
    }

    fn all(&self) -> HashMap<u32, Process> {
        let entries = std::fs::read_dir("/proc").into_iter().flatten().flatten();

        entries
            .filter_map(|e| e.file_name().to_str()?.parse().ok())
            .filter_map(|pid| Some((pid, self.process(pid)?)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_with_brackets_does_not_shift_the_fields() {
        let tail = "S 7 42 7 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 9001 0";
        let p = stat(&format!("42 (a) b (c) {tail}")).unwrap();
        assert_eq!((p.name.as_str(), p.parent, p.group, p.started), ("a) b (c", 7, 42, 9001));
        assert!(stat("42 (x) S").is_none());
    }

    #[test]
    fn this_process_can_be_read() {
        let me = std::process::id();
        assert!(ProcFs.process(me).is_some() && ProcFs.user(me).is_some() && ProcFs.directory(me).is_some());
        assert!(!ProcFs.arguments(me).is_empty());
        assert!(ProcFs.all().contains_key(&me));
        assert_eq!(ProcFs.account(0).as_deref(), Some("root"));
    }
}
