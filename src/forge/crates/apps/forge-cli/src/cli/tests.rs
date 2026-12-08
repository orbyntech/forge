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
