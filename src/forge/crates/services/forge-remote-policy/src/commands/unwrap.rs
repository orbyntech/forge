//! Takes the wrappers off a command: `sudo -u app`, `nice -n 5`, `sh -c`.

use super::launchers::starts_others;
use super::{Analysis, DEEPEST, MOST_PARTS, Part, read_line};

/// Folders whose programs are what their names say.
const SYSTEM_FOLDERS: &[&str] =
    &["/usr/local/sbin", "/usr/local/bin", "/usr/sbin", "/usr/bin", "/sbin", "/bin", "/snap/bin"];

/// Wrappers that change nothing about what the next program does, and their
/// options that take a value.
const WRAPPERS: &[(&str, &[&str])] = &[
    ("nohup", &[]),
    ("nice", &["-n", "--adjustment"]),
    ("ionice", &["-c", "-n", "--class", "--classdata"]),
    ("setsid", &[]),
    ("stdbuf", &["-i", "-o", "-e"]),
    ("time", &["-o", "-f"]),
    ("timeout", &["-s", "-k", "--signal", "--kill-after"]),
];

/// The program's name: `Err` with why its path or letters say nothing.
fn name_of(word: &str) -> (String, Option<&'static str>) {
    let (folder, name) = word.rsplit_once('/').map_or((None, word), |(f, n)| (Some(f), n));

    let doubt = if folder.is_some_and(|f| !SYSTEM_FOLDERS.contains(&f)) {
        Some("it runs a program outside the system's folders")
    } else if !name.chars().all(|c| c.is_ascii_graphic()) || name.is_empty() {
        Some("the program's name has unusual characters")
    } else {
        None
    };

    (name.to_owned(), doubt)
}

fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(n, _)| {
        !n.is_empty()
            && !n.starts_with(|c: char| c.is_ascii_digit())
            && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// Drops the options of a wrapper; those in `valued` take the next word.
fn skip_options(args: &[String], valued: &[&str]) -> usize {
    let mut i = 0;

    while let Some(a) = args.get(i) {
        if a == "--" {
            return i + 1;
        }

        if !a.starts_with('-') || a.len() < 2 {
            break;
        }

        i += if valued.contains(&a.as_str()) { 2 } else { 1 };
    }

    i.min(args.len())
}

/// `sudo`'s account and where its command starts; `None` for an option that
/// could mean something else (`-s`, `-i`, `-e`, `--chroot`).
fn sudo(args: &[String]) -> Option<(String, usize)> {
    let mut account = "root".to_owned();
    let mut i = 0;

    while let Some(a) = args.get(i) {
        match a.as_str() {
            "--" => return Some((account, i + 1)),
            "-n" | "-H" | "-S" | "-k" | "-b" | "-nH" | "--non-interactive" | "--set-home" | "--stdin" => i += 1,
            "-u" | "--user" => {
                account.clone_from(args.get(i + 1)?);
                i += 2;
            }
            x if x.starts_with("--user=") => {
                x["--user=".len()..].clone_into(&mut account);
                i += 1;
            }
            x if x.starts_with("-u") => {
                x["-u".len()..].clone_into(&mut account);
                i += 1;
            }
            x if x.starts_with('-') || is_assignment(x) => return None,
            _ => return Some((account, i)),
        }
    }

    None
}

/// Lists the programs that `words` starts.
pub(super) fn command(words: Vec<String>, account: Option<&str>, depth: usize, found: &mut Analysis) {
    if depth > DEEPEST {
        return found.doubt("it starts programs through too many others");
    }

    let set = words.iter().take_while(|w| is_assignment(w)).count();

    if set > 0 {
        found.doubt("it sets variables for the program");
    }

    let Some((first, args)) = words[set..].split_first() else { return };
    let (program, doubt) = name_of(first);

    if let Some(why) = doubt {
        found.doubt(why);
    }

    if program == "sudo" {
        return match sudo(args) {
            Some((user, at)) if at < args.len() => command(args[at..].to_vec(), Some(&user), depth + 1, found),
            _ => {
                found.doubt("`sudo` gets options that change what runs");
                add(program, args, account, found);
                inner(args, Some("root"), depth, found);
            }
        };
    }

    if let Some((_, valued)) = WRAPPERS.iter().find(|(p, _)| *p == program) {
        // `timeout` takes the time before the command.
        let at = skip_options(args, valued) + usize::from(program == "timeout");

        return match args.get(at..) {
            Some(rest) if !rest.is_empty() => command(rest.to_vec(), account, depth + 1, found),
            _ => add(program, args, account, found),
        };
    }

    if let Some(why) = starts_others(&program, args) {
        found.doubt(why);
        add(program, args, account, found);

        return inner(args, account, depth, found);
    }

    add(program, args, account, found);
}

fn add(program: String, args: &[String], account: Option<&str>, found: &mut Analysis) {
    if found.parts.len() >= MOST_PARTS {
        return found.doubt("it has too many commands");
    }

    found.parts.push(Part { program, args: args.to_vec(), account: account.map(str::to_owned) });
}

/// What a launcher may start, for strict rules only: the command is unknown
/// already. Each argument with a space is read as a line (`sh -c "…"`), and
/// each word after the options as the start of a command (`xargs rm -r`).
fn inner(args: &[String], account: Option<&str>, depth: usize, found: &mut Analysis) {
    if found.parts.len() >= MOST_PARTS {
        return;
    }

    for a in args.iter().filter(|a| a.contains(|c: char| c.is_whitespace() || c == ';')) {
        read_line(a, account, depth + 1, found);
    }

    let plain = |a: &String| !a.starts_with('-') && !is_assignment(a) && !a.contains(char::is_whitespace);

    for (i, _) in args.iter().enumerate().filter(|(_, a)| plain(a)).take(8) {
        let (program, _) = name_of(&args[i]);
        add(program, &args[i + 1..], account, found);
    }
}
