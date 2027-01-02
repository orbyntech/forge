//! Asks Docker for a new container's first health check soon after it
//! starts. Docker otherwise waits one whole interval (30 s unless the image
//! says so) before it runs a `HEALTHCHECK` for the first time, and a rollout
//! waits with it.

use serde_json::{Map, Value};

const NANOS: u64 = 1_000_000_000;

/// How long after its start Docker checks a container often. A failure in
/// this time does not count: the program may still be starting. It ends
/// with the first check that passes.
const START_PERIOD: u64 = 60 * NANOS;

/// Time between checks until the first one passes.
const START_INTERVAL: u64 = 2 * NANOS;

/// Sets the start period and interval in the create `body`, over the
/// service's own health check, else over the one of `image` (Docker's
/// answer to an image inspect). Docker takes everything left out here from
/// the image. A longer start period and a chosen start interval stay.
/// Engines before 25 ignore the interval.
pub(crate) fn check_early(body: &mut Value, image: Option<&Value>) {
    let own = body.get("Healthcheck").filter(|h| !h.is_null()).cloned();
    let Some(check) = own.as_ref().or_else(|| image?.pointer("/Config/Healthcheck")) else { return };
    let test = check["Test"].as_array().and_then(|t| t.first()).and_then(Value::as_str);

    // No check, or one the image turned off.
    if test.is_none_or(|t| t == "NONE") {
        return;
    }

    let of = |key: &str| check[key].as_u64().unwrap_or(0);
    let period = of("StartPeriod").max(START_PERIOD);
    let interval = Some(of("StartInterval")).filter(|n| *n > 0).unwrap_or(START_INTERVAL);

    if own.is_none() {
        body["Healthcheck"] = Value::Object(Map::new());
    }

    body["Healthcheck"]["StartPeriod"] = period.into();
    body["Healthcheck"]["StartInterval"] = interval.into();
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_health_check_first_runs_soon_after_the_start() {
        let early = |mut body: Value, image: Value| {
            check_early(&mut body, Some(&image));
            body["Healthcheck"].clone()
        };
        let image = |check: Value| json!({ "Config": { "Healthcheck": check } });
        let (minute, two) = (60 * NANOS, 2 * NANOS);

        // Only the timings: Docker takes the test itself from the image.
        assert_eq!(
            early(json!({}), image(json!({ "Test": ["CMD", "ok"], "Interval": 30 * NANOS }))),
            json!({ "StartPeriod": minute, "StartInterval": two })
        );

        // What the image chose stays.
        assert_eq!(
            early(
                json!({}),
                image(json!({ "Test": ["CMD", "ok"], "StartPeriod": 90 * NANOS, "StartInterval": NANOS }))
            ),
            json!({ "StartPeriod": 90 * NANOS, "StartInterval": NANOS })
        );

        // The service's own check wins over the image's.
        let own = json!({ "Healthcheck": { "Test": ["CMD-SHELL", "mine"], "StartPeriod": 0 } });
        assert_eq!(
            early(own, image(json!({ "Test": ["CMD", "ok"], "StartPeriod": 90 * NANOS }))),
            json!({ "Test": ["CMD-SHELL", "mine"], "StartPeriod": minute, "StartInterval": two })
        );

        for none in [image(json!({ "Test": ["NONE"] })), image(Value::Null), json!({})] {
            assert_eq!(early(json!({}), none), Value::Null);
        }
    }
}
