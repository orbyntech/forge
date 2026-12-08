//! Taking over and giving back `nginx.conf` directives Forge sets globally.

/// Marker for `nginx.conf` lines Forge took over.
pub const TAKEN_OVER: &str = "# forge-managed: ";

/// Comments out `names` directly inside the `http {}` block of `nginx.conf`
/// (they are set in Forge's global config instead). Returns the new text.
#[must_use]
pub fn take_over(conf: &str, names: &[&str]) -> String {
    let mut depth = 0i32;
    let mut in_http = false;
    let mut out = String::with_capacity(conf.len() + 128);

    for line in conf.split_inclusive('\n') {
        let t = line.trim_start();
        let first = t.split(|c: char| c.is_whitespace() || c == ';').next().unwrap_or("");
        let code = t.split('#').next().unwrap_or("");

        if depth == 0 && first == "http" {
            in_http = true;
        }

        if in_http && depth == 1 && !t.starts_with('#') && names.contains(&first) {
            let indent = &line[..line.len() - t.len()];
            out.push_str(indent);
            out.push_str(TAKEN_OVER);
            out.push_str(t);
        } else {
            out.push_str(line);
        }

        depth += code.matches('{').count() as i32 - code.matches('}').count() as i32;

        if in_http && depth == 0 && code.contains('}') {
            in_http = false;
        }
    }

    out
}

/// Undoes [`take_over`].
#[must_use]
pub fn give_back(conf: &str) -> String {
    conf.split_inclusive('\n').map(|l| l.replacen(TAKEN_OVER, "", 1)).collect()
}
