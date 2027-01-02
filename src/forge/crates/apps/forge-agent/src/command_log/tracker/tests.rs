use std::cell::RefCell;
use std::rc::Rc;

use super::*;

const S: &str = "0123456789abcdef0123456789abcdef";

#[derive(Debug, Clone, Default)]
struct Entry {
    name: String,
    parent: u32,
    group: u32,
    args: Vec<String>,
    program: String,
    uid: u32,
    /// Whose rights it uses, when not its own.
    acts_as: Option<u32>,
}

/// A node with made-up processes.
#[derive(Debug, Clone, Default)]
struct Node(Rc<RefCell<HashMap<u32, Entry>>>);

impl Node {
    fn run(&self, pid: u32, parent: u32, group: u32, args: &[&str]) {
        let program = args[0].trim_start_matches('-');
        let e = Entry {
            name: base(program).to_owned(),
            parent,
            group,
            args: args.iter().map(|a| (*a).to_owned()).collect(),
            program: program.to_owned(),
            uid: 0,
            acts_as: None,
        };
        self.0.borrow_mut().insert(pid, e);
    }
}

impl Processes for Node {
    fn process(&self, pid: u32) -> Option<Process> {
        let n = self.0.borrow();
        let e = n.get(&pid)?;

        Some(Process { name: e.name.clone(), parent: e.parent, group: e.group, started: 1 })
    }

    fn arguments(&self, pid: u32) -> Vec<String> {
        self.0.borrow().get(&pid).map(|e| e.args.clone()).unwrap_or_default()
    }

    fn user(&self, pid: u32) -> Option<User> {
        self.0.borrow().get(&pid).map(|e| User { real: e.uid, effective: e.acts_as.unwrap_or(e.uid) })
    }

    fn directory(&self, _: u32) -> Option<String> {
        Some("/srv".into())
    }

    fn program(&self, pid: u32) -> Option<String> {
        self.0.borrow().get(&pid).map(|e| e.program.clone())
    }

    fn account(&self, uid: u32) -> Option<String> {
        (uid == 0).then(|| "root".to_owned())
    }

    fn all(&self) -> HashMap<u32, Process> {
        self.0.borrow().keys().filter_map(|p| Some((*p, self.process(*p)?))).collect()
    }
}

/// Somebody signed in over SSH: sshd is 10, their shell 20.
fn signed_in() -> (Node, Tracker<Node>) {
    let n = Node::default();
    n.run(10, 1, 10, &["/usr/sbin/sshd-session"]);
    n.run(11, 10, 10, &[HELPER, "ssh-principals", "ann", &format!("forge:user:7:node:ann@example.com:{S}")]);

    // sshd asks with the rights of `nobody`.
    n.0.borrow_mut().get_mut(&10).unwrap().acts_as = Some(65_534);
    let mut t = Tracker::new(n.clone());
    assert!(t.executed(11, 0).is_none());
    step(&n, &mut t, 20, 10, 20, &["-bash"]);

    (n, t)
}

fn step(n: &Node, t: &mut Tracker<Node>, pid: u32, parent: u32, group: u32, args: &[&str]) -> Option<SessionCommand> {
    n.run(pid, parent, group, args);
    t.forked(parent, pid);

    t.executed(pid, 1_000)
}

#[test]
fn a_typed_command_belongs_to_the_terminal() {
    let (n, mut t) = signed_in();
    let c = step(&n, &mut t, 30, 20, 30, &["rm", "-rf", "/srv/shop"]).unwrap();
    assert_eq!((c.session.as_str(), c.command.as_str(), c.typed), (S, "rm -rf /srv/shop", true));
    assert_eq!((c.account.as_str(), c.directory.as_str()), ("root", "/srv"));
}

#[test]
fn sign_in_noise_is_left_out_but_nothing_typed_hides_behind_it() {
    let (n, mut t) = signed_in();
    assert!(step(&n, &mut t, 12, 10, 10, &["/bin/sh", "/etc/update-motd.d/10-uname"]).is_none());
    assert!(step(&n, &mut t, 13, 10, 10, &["/usr/sbin/unix_chkpwd", "ann", "chkexpiry"]).is_none());
    assert!(step(&n, &mut t, 30, 20, 30, &["rm", "-rf", "/srv", "/etc/update-motd.d"]).is_some());
    assert!(step(&n, &mut t, 31, 20, 31, &[HELPER, "ssh-principals", "ann"]).is_some());
    assert!(step(&n, &mut t, 14, 10, 10, &["bash", "-c", "rm -rf /srv # /etc/update-motd.d"]).is_some());
}

#[test]
fn what_a_script_starts_is_marked_as_such() {
    let (n, mut t) = signed_in();
    assert!(step(&n, &mut t, 30, 20, 30, &["bash", "deploy.sh"]).unwrap().typed);
    assert!(!step(&n, &mut t, 31, 30, 30, &["systemctl", "stop", "shop"]).unwrap().typed);
}

#[test]
fn a_shell_inside_the_shell_is_followed() {
    let (n, mut t) = signed_in();
    assert!(step(&n, &mut t, 30, 20, 30, &["sudo", "-i"]).unwrap().typed);
    assert!(step(&n, &mut t, 31, 30, 31, &["-bash"]).is_none(), "a bare shell is no command");
    assert!(step(&n, &mut t, 32, 31, 32, &["reboot"]).unwrap().typed);
}

#[test]
fn a_single_command_over_ssh_is_recorded_as_it_was_given() {
    let (n, mut t) = signed_in();
    let c = step(&n, &mut t, 21, 10, 21, &["bash", "-c", "systemctl stop shop; TOKEN=hunter2 ./x"]).unwrap();
    assert_eq!((c.command.as_str(), c.typed), ("systemctl stop shop; TOKEN=*** ./x", true));
}

#[test]
fn other_processes_and_pretended_sign_ins_are_left_alone() {
    let (n, mut t) = signed_in();
    assert!(step(&n, &mut t, 50, 1, 50, &["cron"]).is_none());

    // Somebody else's shell claims to be sshd asking about a certificate.
    let key = format!("forge:user:8:node:{}", "f".repeat(32));
    n.run(60, 1, 60, &["bash"]);
    n.run(61, 60, 61, &[HELPER, "ssh-principals", "ann", &key]);
    assert!(t.executed(61, 0).is_none());
    assert!(step(&n, &mut t, 62, 60, 62, &["id"]).is_none());

    // Somebody runs a real sshd of their own.
    n.run(70, 1, 70, &["/usr/sbin/sshd"]);
    n.0.borrow_mut().get_mut(&70).unwrap().uid = 1000;
    n.run(71, 70, 71, &[HELPER, "ssh-principals", "ann", &key]);
    assert!(t.executed(71, 0).is_none());
    assert!(step(&n, &mut t, 72, 70, 72, &["id"]).is_none());
}

#[test]
fn a_container_shell_is_followed_from_its_process() {
    let n = Node::default();
    n.run(70, 2, 70, &["bash"]);
    n.run(71, 70, 71, &["top"]);
    let mut t = Tracker::new(n.clone());
    t.follow_container(S, 70);
    assert!(t.members.contains_key(&71), "started before it was followed");
    let c = step(&n, &mut t, 72, 70, 72, &["cat", "/etc/hosts"]).unwrap();
    assert!(c.typed && c.account == "0", "accounts in a container are not the node's");
}

#[test]
fn a_flood_is_counted_instead_of_recorded() {
    let (n, mut t) = signed_in();
    n.run(30, 20, 30, &["make"]);
    t.forked(20, 30);
    let mut kept = 0;

    for pid in 100..100 + STARTED_PER_MINUTE + 50 {
        kept += u32::from(step(&n, &mut t, pid, 30, 30, &["cc", "a.c"]).is_some());
    }

    assert_eq!(kept, STARTED_PER_MINUTE);
    let typed = step(&n, &mut t, 31, 20, 31, &["ls"]).unwrap();
    assert_eq!(typed.skipped, 50, "typed commands have their own room and carry the count");
}

#[test]
fn ended_and_reused_processes_are_forgotten() {
    let (n, mut t) = signed_in();
    assert!(t.exited(20, 0).is_none());
    assert!(t.exited(10, 0).is_none(), "nothing was missed");
    assert!(t.members.is_empty() && t.budgets.is_empty());
    assert!(step(&n, &mut t, 30, 20, 30, &["ls"]).is_none());
}

/// 0.1.5 lost these without a trace in the first terminal after a restart.
#[test]
fn a_command_that_ended_too_soon_is_counted() {
    let (n, mut t) = signed_in();

    // `true`: gone before its fork was handled.
    t.forked(20, 30);
    assert!(t.executed(30, 0).is_none());
    assert!(t.exited(30, 0).is_none());
    assert_eq!(step(&n, &mut t, 31, 20, 31, &["ls"]).unwrap().skipped, 1);
    assert!(t.exited(31, 0).is_none());

    // The last command of the terminal has none after it to say so.
    t.forked(20, 32);
    assert!(t.executed(32, 0).is_none());

    for pid in [32, 20] {
        assert!(t.exited(pid, 0).is_none());
    }

    let end = t.exited(10, 7).unwrap();
    assert_eq!((end.session.as_str(), end.command.as_str(), end.skipped, end.at_ms), (S, "", 1, 7));
}

#[test]
fn what_a_vanished_script_started_still_belongs_to_the_terminal() {
    let (n, mut t) = signed_in();
    t.forked(20, 30);
    t.forked(30, 31);
    n.run(31, 1, 30, &["reboot"]);
    assert_eq!(t.executed(31, 0).unwrap().command, "reboot");
}
