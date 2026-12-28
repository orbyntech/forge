//! Programs that can start any other program, so that their name says little
//! about what happens.

/// Shells and interpreters, tools that run a command they are given, and
/// programs with a shell escape.
const LAUNCHERS: &[&str] = &[
    // Shells and what they build in.
    "sh",
    "bash",
    "dash",
    "ash",
    "zsh",
    "ksh",
    "fish",
    "csh",
    "tcsh",
    "busybox",
    "toybox",
    "pwsh",
    "powershell",
    "cmd",
    "eval",
    "exec",
    "command",
    "builtin",
    "source",
    ".",
    "trap",
    "alias",
    "if",
    "then",
    "else",
    "elif",
    "for",
    "while",
    "until",
    "case",
    "do",
    "function",
    "!",
    "[[",
    "coproc",
    // Interpreters.
    "python",
    "pypy",
    "perl",
    "ruby",
    "node",
    "nodejs",
    "deno",
    "bun",
    "php",
    "lua",
    "luajit",
    "tclsh",
    "expect",
    "awk",
    "gawk",
    "mawk",
    "nawk",
    "osascript",
    "java",
    "Rscript",
    // Tools that run what they are given.
    "env",
    "xargs",
    "parallel",
    "ssh",
    "slogin",
    "mosh",
    "su",
    "runuser",
    "setpriv",
    "doas",
    "pkexec",
    "machinectl",
    "systemd-run",
    "at",
    "batch",
    "crontab",
    "watch",
    "entr",
    "script",
    "screen",
    "tmux",
    "nsenter",
    "unshare",
    "chroot",
    "setarch",
    "strace",
    "ltrace",
    "gdb",
    "flock",
    "start-stop-daemon",
    "make",
    "ninja",
    "npm",
    "npx",
    "yarn",
    "pnpm",
    "ansible",
    "ansible-playbook",
    "salt",
    "salt-call",
    "puppet",
    "ld.so",
    // Editors and pagers with a shell escape.
    "vi",
    "vim",
    "nvim",
    "view",
    "ex",
    "ed",
    "emacs",
    "nano",
    "less",
    "more",
    "most",
    "man",
    "psql",
    "mysql",
    "mariadb",
    "sqlite3",
    "ftp",
    "sftp",
    "gdbserver",
];

/// A program that starts another one only with some words among its
/// arguments.
const WITH_WORDS: &[(&str, &[&str])] = &[
    ("find", &["-exec", "-execdir", "-ok", "-okdir"]),
    ("docker", &["exec", "run", "compose", "create", "-H", "--host", "--context"]),
    ("podman", &["exec", "run", "create", "unshare"]),
    ("kubectl", &["exec", "run", "debug", "apply", "create"]),
    ("ctr", &["exec", "run"]),
    ("crictl", &["exec"]),
    ("nerdctl", &["exec", "run", "compose"]),
    ("git", &["-c", "--exec-path", "bisect", "rebase", "submodule", "filter-branch"]),
    ("systemctl", &["edit", "link", "set-environment", "import-environment", "enable"]),
];

/// Options that name a command, whatever the program: `tar
/// --checkpoint-action=exec=…`, `rsync -e`, `scp -o ProxyCommand=…`.
const COMMAND_OPTIONS: &[&str] = &[
    "--to-command",
    "--checkpoint-action",
    "--use-compress-program",
    "--rsh",
    "--rsync-path",
    "ProxyCommand",
    "LocalCommand",
    "--exec",
    "--pager",
];

/// `python3.12` and `lua5.4` are `python` and `lua`.
fn family(program: &str) -> &str {
    program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '-')
}

/// Why nobody can tell from `program` and `args` what will run.
pub(super) fn starts_others(program: &str, args: &[String]) -> Option<&'static str> {
    if LAUNCHERS.contains(&program) || (program != "." && LAUNCHERS.contains(&family(program))) {
        return Some("it starts a program that can run any other command");
    }

    let with_word = WITH_WORDS
        .iter()
        .any(|(p, words)| *p == program && args.iter().any(|a| words.iter().any(|w| a == w || starts(a, w))));

    if with_word || args.iter().any(|a| COMMAND_OPTIONS.iter().any(|o| a.contains(o))) {
        return Some("it hands a command to another program");
    }

    None
}

/// `--host=x` for the option `--host`.
fn starts(arg: &str, option: &str) -> bool {
    option.starts_with("--") && arg.strip_prefix(option).is_some_and(|rest| rest.starts_with('='))
}
