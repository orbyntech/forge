use clap::CommandFactory;

use super::*;

#[test]
fn cli_definition_is_valid() {
    Cli::command().debug_assert();
}

#[test]
fn command_tree_lists_groups() {
    let t = command_tree(&Cli::command());
    let names: Vec<&str> =
        t["subcommands"].as_array().into_iter().flatten().filter_map(|s| s["name"].as_str()).collect();

    for g in ["contexts", "auth", "nodes", "jobs", "audit", "plugins", "api", "completion", "commands"] {
        assert!(names.contains(&g), "missing {g}");
    }

    assert!(!names.contains(&"servers"), "deprecated aliases stay hidden");
}

/// A command arg with the same id as a global one (`token`, `server`, …)
/// silently replaces it: `revoke <token>` once dropped FORGE_TOKEN and was
/// refused as unauthenticated. Only commands that never connect may do it.
#[test]
fn no_arg_shadows_a_global_one() {
    let root = Cli::command();
    let globals: Vec<String> =
        root.get_arguments().filter(|a| a.is_global_set()).map(|a| a.get_id().to_string()).collect();
    let allowed = ["forge contexts add server", "forge contexts update server"];
    let mut found = Vec::new();
    let mut stack: Vec<(String, clap::Command)> =
        root.get_subcommands().map(|c| (format!("forge {}", c.get_name()), c.clone())).collect();

    while let Some((path, cmd)) = stack.pop() {
        for a in cmd.get_arguments().filter(|a| !a.is_global_set()) {
            let id = a.get_id().to_string();
            let at = format!("{path} {id}");

            if globals.contains(&id) && !allowed.contains(&at.as_str()) {
                found.push(at);
            }
        }

        stack.extend(cmd.get_subcommands().map(|c| (format!("{path} {}", c.get_name()), c.clone())));
    }

    assert!(found.is_empty(), "args that shadow a global one: {found:?}");
}
