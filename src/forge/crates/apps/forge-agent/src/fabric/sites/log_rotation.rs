//! Rotation of the logs each site writes under [`LOG_DIR`]. The rule of the
//! nginx package covers the files in `/var/log/nginx` only, not its folders.

use std::path::Path;

use forge_catalog::sites::LOG_DIR;

/// Where logrotate reads its rules.
pub(super) const RULES: &str = "/etc/logrotate.d";
const FILE: &str = "forge-nginx";

fn rule() -> String {
    format!(
        "# Written once by Orbyn Forge for the logs of its sites. Change it as you
# like: Forge does not write it again while the file exists.
{LOG_DIR}/*.log {{
    daily
    rotate 14
    missingok
    notifempty
    compress
    delaycompress
    sharedscripts
    postrotate
        [ ! -f /run/nginx.pid ] || kill -USR1 \"$(cat /run/nginx.pid)\"
    endscript
}}
"
    )
}

/// Writes the rule into `rules`, unless the node has no logrotate or some
/// rule names the folder already: logrotate refuses a log listed twice.
pub(super) fn ensure(rules: &Path) -> std::io::Result<()> {
    let file = rules.join(FILE);

    if !rules.is_dir() || file.exists() {
        return Ok(());
    }

    for entry in std::fs::read_dir(rules)? {
        // A rule that is not text does not name the folder.
        if std::fs::read_to_string(entry?.path()).is_ok_and(|text| text.contains(LOG_DIR)) {
            return Ok(());
        }
    }

    std::fs::write(file, rule())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rule_is_written_once_and_never_beside_another() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);

        ensure(&dir.path().join("missing")).unwrap();
        ensure(dir.path()).unwrap();
        assert!(std::fs::read_to_string(&file).unwrap().contains("/var/log/nginx/forge/*.log {\n    daily"));

        std::fs::write(&file, "# mine").unwrap();
        ensure(dir.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "# mine");

        std::fs::remove_file(&file).unwrap();
        std::fs::write(dir.path().join("own"), format!("{LOG_DIR}/*.log {{ weekly }}")).unwrap();
        ensure(dir.path()).unwrap();
        assert!(!file.exists());
    }
}
