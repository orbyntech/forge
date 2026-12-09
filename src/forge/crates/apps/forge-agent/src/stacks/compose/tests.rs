use serde_json::json;

use super::*;

#[test]
fn compose_versions_parse_and_gw_priority_is_found() {
    assert_eq!(parse_version("2.33.1\n"), Some((2, 33, 1)));
    assert_eq!(parse_version("v2.29.7-desktop.1"), Some((2, 29, 7)));
    assert_eq!(parse_version("2.40"), Some((2, 40, 0)));
    assert_eq!(parse_version("unknown"), None);
    assert!(parse_version("2.32.4").is_some_and(|v| v < GW_PRIORITY_COMPOSE));

    let mesh = serde_json::json!({ "services": { "a": { "networks": { "forge-mesh": { "gw_priority": -1 } } } } });
    let plain = serde_json::json!({ "services": { "a": { "networks": ["default"] } } });
    assert!(uses_gw_priority(&mesh) && !uses_gw_priority(&plain));
}

#[test]
fn compose_error_keeps_the_reason_not_the_progress() {
    let mut err = String::new();

    for i in 0..60 {
        err.push_str(&format!(" {i:012x} Extracting 1B\n"));
    }

    err.push_str(" Container p-web-1 Started \n Container p-web-1 Waiting \ncontainer p-web-1 is unhealthy\n");
    assert_eq!(compose_error(&err), "container p-web-1 is unhealthy");
    let only_progress = " Network p_default Creating \n Network p_default Created \n";
    assert!(compose_error(only_progress).contains("Network p_default Created"));
}

#[test]
fn ps_output_parses_both_formats() {
    let lines = "{\"Service\":\"web\",\"Name\":\"p-web-1\",\"State\":\"running\",\"Health\":\"healthy\"}\n{\"Service\":\"db\",\"State\":\"exited\",\"ExitCode\":1}\n";
    let v = parse_ps(lines);
    assert_eq!(v.len(), 2);
    assert_eq!(v[0]["service"], "web");
    assert_eq!(v[0]["health"], "healthy");
    assert_eq!(v[1]["exit_code"], 1);
    let arr = "[{\"Service\":\"web\",\"State\":\"running\"}]";
    assert_eq!(parse_ps(arr)[0]["state"], "running");
    assert!(parse_ps("").is_empty());
}

#[test]
fn ps_rows_get_replica_number_and_mesh_address() {
    let mut rows = parse_ps("{\"Service\":\"api\",\"Name\":\"p-api-2\"}\n{\"Service\":\"db\",\"Name\":\"p-db-1\"}");
    let containers = json!([
        { "Names": ["/p-api-2"], "Labels": { "com.docker.compose.container-number": "2" },
          "NetworkSettings": { "Networks": {
              "p_default": { "IPAddress": "172.18.0.3" },
              "forge-forgea1b2c3": { "IPAddress": "10.64.12.4" } } } },
        { "Names": ["/p-db-1"], "Labels": { "com.docker.compose.container-number": "1" },
          "NetworkSettings": { "Networks": { "p_default": { "IPAddress": "172.18.0.2" } } } },
    ]);
    add_mesh_addresses(&mut rows, &containers);

    assert_eq!(rows[0]["number"], 2);
    assert_eq!(rows[0]["mesh_ip"], "10.64.12.4");
    assert_eq!(rows[1]["number"], 1);
    assert!(rows[1].get("mesh_ip").is_none());
}

#[test]
fn states_group_by_stack_with_health_and_mesh_address() {
    let list = json!([
        { "Names": ["/p-api-1"], "State": "running", "Status": "Up 2 minutes (healthy)",
          "Labels": { "forge.stack": "prod/orders", "com.docker.compose.service": "api",
                      "com.docker.compose.container-number": "1" },
          "NetworkSettings": { "Networks": { "forge-forgea1b2c3": { "IPAddress": "10.64.12.4" } } } },
        { "Names": ["/p-api-2"], "State": "exited", "Status": "Exited (1)",
          "Labels": { "forge.stack": "prod/orders", "com.docker.compose.service": "api",
                      "com.docker.compose.container-number": "2" } },
        { "Names": ["/other"], "State": "running", "Labels": {} },
    ]);
    let g = group_states(&list);

    assert_eq!(g["prod/orders"].as_array().map(Vec::len), Some(2));
    assert_eq!(g["prod/orders"][0]["health"], "healthy");
    assert_eq!(g["prod/orders"][0]["mesh_ip"], "10.64.12.4");
    assert_eq!(g["prod/orders"][1]["number"], 2);
    assert!(g.get("").is_none());
}

#[test]
fn errors_keep_the_last_lines() {
    let s = (0..30).map(|i| i.to_string()).collect::<Vec<_>>().join("\n");
    assert_eq!(last_lines(&s, 2), "28\n29");
}
