//! `worker_connections`, which only `nginx.conf` itself can set.

use super::TAKEN_OVER;

/// Ends the lines Forge adds to `nginx.conf`.
pub(super) const ADDED: &str = "# forge-added";

/// `nginx.conf` with `n` connections for each worker, and enough open files
/// for them (two for each: the client and the upstream). The line that was
/// there is kept as a comment, and [`super::give_back`] restores it. `None`
/// when the file has no `events` block Forge can change safely.
#[must_use]
pub fn with_worker_connections(conf: &str, n: u32) -> Option<String> {
    let lines: Vec<&str> = conf.split_inclusive('\n').collect();
    let first =
        |l: &str| l.trim_start().split(|c: char| c.is_whitespace() || matches!(c, ';' | '{')).next() == Some("events");
    let at = lines.iter().position(|l| first(l))?;
    let code = |l: &str| l.split('#').next().unwrap_or("").to_owned();

    // `events {` on one line and nothing behind it, as every package writes it.
    if code(lines[at]).split_whitespace().collect::<String>() != "events{" {
        return None;
    }

    let end = at + lines[at..].iter().position(|l| code(l).contains('}'))?;
    let names_files = lines.iter().any(|l| l.trim_start().starts_with("worker_rlimit_nofile"));
    let mut out = String::with_capacity(conf.len() + 128);

    for (i, line) in lines.iter().enumerate() {
        if i == at && !names_files {
            out.push_str(&format!("worker_rlimit_nofile {}; {ADDED}\n", n.saturating_mul(2)));
        }

        let text = line.trim_start();

        if i > at && i < end && text.starts_with("worker_connections") {
            out.push_str(&line[..line.len() - text.len()]);
            out.push_str(TAKEN_OVER);
            out.push_str(text);
        } else {
            out.push_str(line);
        }

        if i == at {
            out.push_str(&format!("    worker_connections {n}; {ADDED}\n"));
        }
    }

    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ingress::give_back;

    const DEBIAN: &str =
        "user www-data;\nevents {\n\tworker_connections 768;\n\t# multi_accept on;\n}\nhttp {\n\tgzip on;\n}\n";

    #[test]
    fn the_value_is_written_and_given_back() {
        let c = with_worker_connections(DEBIAN, 4096).unwrap();
        assert!(c.contains(
            "worker_rlimit_nofile 8192; # forge-added\nevents {\n    worker_connections 4096; # forge-added\n"
        ));
        assert!(c.contains("\t# forge-managed: worker_connections 768;\n"), "{c}");
        assert_eq!(give_back(&c), DEBIAN);

        let again = with_worker_connections(&give_back(&c), 1024).unwrap();
        assert_eq!(again.matches("worker_connections 1024;").count(), 1);
    }

    #[test]
    fn an_own_file_limit_stays_and_odd_files_are_left_alone() {
        let own = format!("worker_rlimit_nofile 65535;\n{DEBIAN}");
        assert_eq!(with_worker_connections(&own, 4096).unwrap().matches("worker_rlimit_nofile").count(), 1);
        assert_eq!(with_worker_connections("events { worker_connections 1024; }\n", 4096), None);
        assert_eq!(with_worker_connections("http {\n}\n", 4096), None);
    }
}
