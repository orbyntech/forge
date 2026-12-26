//! Containers that ended although nobody stopped them, read from Docker's
//! events (D-324): a stop is a `kill` event followed by a `die`, a crash or a
//! finished program is a `die` alone.

use std::collections::{HashMap, HashSet, VecDeque};

use forge_proto::messages::{ContainerExit, MAX_CONTAINER_EXITS};
use serde_json::Value;

/// Exits held until the agent asks.
const KEPT: usize = 256;
/// Containers remembered between two of their events.
const PENDING: usize = 4096;
/// Signals that programs take without ending: HUP, USR1 and USR2.
const HARMLESS: [&str; 3] = ["1", "10", "12"];

#[derive(Debug, Default)]
pub(super) struct Exits {
    /// Containers told to stop, until they end or start.
    stopping: HashSet<String>,
    /// Containers that ran out of memory, until they end.
    out_of_memory: HashSet<String>,
    /// Oldest first.
    kept: VecDeque<ContainerExit>,
    /// The newest exit of each container, so that a repeated event is known.
    last: HashMap<String, i64>,
}

impl Exits {
    /// Takes one container event as Docker sent it.
    pub(super) fn push(&mut self, event: &Value) {
        if event["Type"].as_str() != Some("container") {
            return;
        }

        let attributes = &event["Actor"]["Attributes"];
        let text = |key: &str| attributes[key].as_str().unwrap_or("");
        let (Some(id), Some(ns)) = (event["Actor"]["ID"].as_str(), event["timeNano"].as_i64()) else { return };

        // A node with very many short-lived containers: forget rather than grow.
        if self.stopping.len() + self.out_of_memory.len() + self.last.len() > PENDING {
            self.stopping.clear();
            self.out_of_memory.clear();
            self.last.clear();
        }

        match event["Action"].as_str().unwrap_or("") {
            "kill" if !HARMLESS.contains(&text("signal")) => {
                self.stopping.insert(id.to_owned());
            }
            "oom" => {
                self.out_of_memory.insert(id.to_owned());
            }
            "start" => {
                self.stopping.remove(id);

                if let Some(e) = self.kept.iter_mut().rev().find(|e| e.container_id == id) {
                    e.restarted = true;
                }
            }
            "destroy" => {
                self.stopping.remove(id);
                self.out_of_memory.remove(id);
                self.last.remove(id);
            }
            "die" => {
                let stopped = self.stopping.remove(id);
                let out_of_memory = self.out_of_memory.remove(id);
                let repeated = self.last.insert(id.to_owned(), ns).is_some_and(|last| last >= ns);
                let exit_code = text("exitCode").parse().unwrap_or(-1);
                let of_forge = !text("forge.app").is_empty() || !text("forge.stack").is_empty();

                // A finished one-off container is no news, a service that
                // ends by itself is.
                if stopped || repeated || (exit_code == 0 && !out_of_memory && !of_forge) {
                    return;
                }

                if self.kept.len() == KEPT {
                    self.kept.pop_front();
                }

                self.kept.push_back(ContainerExit {
                    container_id: id.to_owned(),
                    name: text("name").to_owned(),
                    app: text("forge.app").to_owned(),
                    stack: text("forge.stack").to_owned(),
                    exit_code,
                    out_of_memory,
                    restarted: false,
                    at_ms: ns / 1_000_000,
                });
            }
            _ => {}
        }
    }

    /// The exits after `after_ms`, oldest first, at most [`MAX_CONTAINER_EXITS`].
    pub(super) fn after(&self, after_ms: i64) -> Vec<ContainerExit> {
        self.kept.iter().filter(|e| e.at_ms > after_ms).take(MAX_CONTAINER_EXITS).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn event(at: i64, action: &str, attributes: &Value) -> Value {
        let mut a = json!({ "name": "shop-api-1", "forge.app": "staging/shop-api" });
        a.as_object_mut().unwrap().extend(attributes.as_object().unwrap().clone());

        json!({ "Type": "container", "Action": action, "timeNano": at * 1_000_000,
                "Actor": { "ID": "0123456789abcdef", "Attributes": a } })
    }

    fn feed(events: &[Value]) -> Vec<ContainerExit> {
        let mut x = Exits::default();
        events.iter().for_each(|e| x.push(e));

        x.after(0)
    }

    #[test]
    fn a_crash_is_reported_and_a_stop_is_not() {
        let crash = feed(&[
            event(1, "start", &json!({})),
            event(2, "oom", &json!({})),
            event(3, "die", &json!({ "exitCode": "137" })),
            event(4, "start", &json!({})),
        ]);
        assert_eq!(crash.len(), 1);
        assert_eq!((crash[0].exit_code, crash[0].out_of_memory, crash[0].restarted), (137, true, true));
        assert_eq!((crash[0].name.as_str(), crash[0].app.as_str()), ("shop-api-1", "staging/shop-api"));

        let stop = [
            event(5, "kill", &json!({ "signal": "15" })),
            event(6, "die", &json!({ "exitCode": "143" })),
            event(7, "stop", &json!({})),
        ];
        assert!(feed(&stop).is_empty());

        // The next end after a stop counts again.
        let again = [stop.as_slice(), &[event(8, "start", &json!({})), event(9, "die", &json!({ "exitCode": "1" }))]];
        assert_eq!(feed(&again.concat()).len(), 1);
    }

    #[test]
    fn a_reload_signal_is_not_a_stop() {
        let out = feed(&[event(1, "kill", &json!({ "signal": "1" })), event(2, "die", &json!({ "exitCode": "1" }))]);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn finished_one_off_containers_and_repeated_events_are_left_out() {
        let once = event(1, "die", &json!({ "exitCode": "0", "forge.app": "" }));
        assert!(feed(&[once]).is_empty());

        let service = event(1, "die", &json!({ "exitCode": "0" }));
        assert_eq!(feed(&[service.clone(), service]).len(), 1);
    }
}
