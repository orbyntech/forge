use super::*;

fn words(line: &[&str]) -> Analysis {
    let words: Vec<String> = line.iter().map(|w| (*w).to_owned()).collect();

    analyse(Sent::Words(&words))
}

fn programs(a: &Analysis) -> Vec<&str> {
    a.parts.iter().map(|p| p.program.as_str()).collect()
}

#[test]
fn plain_commands_are_understood() {
    let a = words(&["systemctl", "restart", "nginx"]);
    assert!(a.certain());
    assert_eq!((a.parts[0].program.as_str(), a.parts[0].arguments().as_str()), ("systemctl", "restart nginx"));

    for (line, found) in [
        ("df -h", &["df"][..]),
        ("/usr/bin/df -h", &["df"]),
        ("docker ps | grep 'my app' | wc -l", &["docker", "grep", "wc"]),
        ("systemctl stop a; systemctl start b && echo \"all done\"", &["systemctl", "systemctl", "echo"]),
        ("nice -n 5 tar -tf a.tar", &["tar"]),
        ("timeout 5 uptime", &["uptime"]),
        ("uptime # how long", &["uptime"]),
        ("uptime\ndf", &["uptime", "df"]),
    ] {
        let a = analyse(Sent::Line(line));
        assert_eq!(a.unknown, None, "{line}");
        assert_eq!(programs(&a), found, "{line}");
    }
}

#[test]
fn sudo_changes_the_account_and_not_the_command() {
    for (line, account) in [
        ("sudo systemctl restart nginx", "root"),
        ("sudo -n systemctl restart nginx", "root"),
        ("sudo -n -u app -- systemctl restart nginx", "app"),
        ("sudo --user=app systemctl restart nginx", "app"),
        ("sudo -uapp systemctl restart nginx", "app"),
    ] {
        let a = analyse(Sent::Line(line));
        assert!(a.certain(), "{line}: {:?}", a.unknown);
        assert_eq!(programs(&a), ["systemctl"], "{line}");
        assert_eq!(a.parts[0].account.as_deref(), Some(account), "{line}");
    }

    for line in ["sudo -i", "sudo -s", "sudo -e /etc/passwd", "sudo A=1 id", "sudo -R /srv id", "sudo"] {
        assert!(!analyse(Sent::Line(line)).certain(), "{line}");
    }
}

/// Test 2 of the plan: every trick is an unknown command, never an allowed one.
#[test]
fn whatever_can_run_something_else_is_unknown() {
    for line in [
        "sh -c 'systemctl status nginx'",
        "bash -lc uptime",
        "python3.12 -c 'import os'",
        "env X=1 uptime",
        "X=1 uptime",
        "LD_PRELOAD=/tmp/a.so uptime",
        "find /srv -name x -exec rm {} +",
        "ls | xargs rm",
        "ssh other uptime",
        "su - app",
        "/tmp/systemctl status nginx",
        "./uptime",
        "../bin/uptime",
        "uptime $(id)",
        "uptime `id`",
        "uptime \"$HOME\"",
        "$SHELL",
        "uptime > /etc/cron.d/x",
        "uptime < /etc/shadow",
        "(uptime)",
        "{ uptime; }",
        "uptime &",
        "rm *.log",
        "cat ~/.ssh/id_ed25519",
        "echo 'open",
        "echo \"open",
        "uptime \\",
        "eval uptime",
        ". /tmp/x",
        "vim /etc/hosts",
        "less /var/log/syslog",
        "tar cf a.tar --checkpoint-action=exec=id .",
        "tar --to-command=id -xf a.tar",
        "rsync --rsh=id a b",
        "docker exec web id",
        "docker run -v /:/host alpine",
        "docker --host=tcp://192.0.2.1 ps",
        "git -c core.pager=id log",
        "nice sh -c id",
        "sudo bash",
        "sudo sudo sudo sudo sudo sudo id",
        // Cyrillic letters that look like Latin ones.
        "ѕystemctl status nginx",
        "uptime\u{1b}[2K",
        "",
        "   ",
        ";",
    ] {
        assert!(!analyse(Sent::Line(line)).certain(), "understood by mistake: {line:?}");
    }

    // Words are not split again, so a space stays inside the program's name.
    for line in [&["systemctl status", "nginx"][..], &["sh", "-c", "uptime"], &["env", "uptime"], &[""], &[]] {
        assert!(!words(line).certain(), "{line:?}");
    }
}

/// Words arrive quoted, so what looks like an operator is only text.
#[test]
fn operators_inside_words_are_text() {
    let a = words(&["echo", "a; rm -rf /", "$(id)", "*"]);
    assert!(a.certain());
    assert_eq!(programs(&a), ["echo"]);
}

/// A strict rule still finds the program that a launcher starts.
#[test]
fn programs_inside_launchers_are_found() {
    for line in [
        "sh -c 'cd /srv && rm -rf shop'",
        "sudo sh -c \"rm -rf /srv/shop\"",
        "ls | xargs rm -rf",
        "env A=1 rm -rf /srv",
        "find /srv -exec rm -rf {} +",
        "bash -c \"bash -c 'rm -rf /srv'\"",
        "echo $(rm -rf /srv)",
        "timeout 5 sudo rm -rf /srv",
        "/tmp/rm -rf /srv",
        "docker exec web rm -rf /srv",
    ] {
        let a = analyse(Sent::Line(line));
        assert!(programs(&a).contains(&"rm"), "{line}: {:?}", programs(&a));
    }
}

#[test]
fn hostile_lines_end_quickly() {
    let nested = format!("sh -c '{}'", "sh -c x ".repeat(8_000));
    assert!(analyse(Sent::Line(&nested)).parts.len() <= MOST_PARTS);
    let many = "a ".repeat(30_000);
    assert!(!analyse(Sent::Line(&format!("xargs {many}"))).certain());
    let list = "id;".repeat(20_000);
    assert!(!analyse(Sent::Line(&list)).certain(), "too many to check one by one");
}
