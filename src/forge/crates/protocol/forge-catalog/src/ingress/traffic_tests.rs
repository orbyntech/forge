//! Tests of the traffic log parser.

#[test]
fn traffic_counts_errors_and_latency_per_upstream() {
    let log = "100.0 shop a:1 10 20 30 40 us=200 rt=0.010
100.5 shop a:1 10 20 30 40 us=502 rt=0.200
101.0 shop a:1, b:2 10 20 30, 31 40, 41 us=502, 200 rt=0.300, 0.020
101.5 shop b:2 10 20 30 40 us=- rt=-
102.0 shop b:2 10 20 30 40
";
    let t = super::traffic(log, 110.0, 60.0);
    let shop = &t["shop"];
    assert_eq!(shop.requests, 5);
    let (a, b) = (&shop.upstreams["a:1"], &shop.upstreams["b:2"]);
    assert_eq!((a.requests, a.errors, a.p95_ms), (3, 2, 300));

    // A failed connection (`-`) counts as an error; an old line counts as a request only.
    assert_eq!((b.requests, b.errors, b.p95_ms), (3, 1, 20));
}

use super::*;

#[test]
fn traffic_rates_per_site_and_upstream() {
    let log = "\
1000.000 py.lab.local 10.64.0.16:8101 400 2400 420 2300
1010.500 py.lab.local 10.64.0.17:8101 600 3600 610 3500
1015.000 php.lab.local 10.64.0.16:8102 100 1000 120 900
1020.000 py.lab.local 10.64.0.16:8101, 10.64.0.17:8101 200 1200 0, 210 0, 1100
1030.000 py.lab.local - 300 150 - -
900.000 py.lab.local 10.64.0.16:8101 99999 99999 99999 99999
garbage line
";
    let t = traffic(log, 1040.0, 60.0);
    let py = &t["py.lab.local"];
    assert_eq!(py.requests, 4, "old lines are outside the window");
    assert!((py.in_bps - (400.0 + 600.0 + 200.0 + 300.0) / 60.0).abs() < 1e-9);
    assert!((py.out_bps - (2400.0 + 3600.0 + 1200.0 + 150.0) / 60.0).abs() < 1e-9);
    let a = &py.upstreams["10.64.0.16:8101"];
    assert_eq!(a.requests, 2);
    assert!((a.received_bps - (2300.0 + 0.0) / 60.0).abs() < 1e-9);
    let b = &py.upstreams["10.64.0.17:8101"];
    assert_eq!(b.requests, 2, "the retry counts for the second upstream");
    assert!((b.received_bps - (3500.0 + 1100.0) / 60.0).abs() < 1e-9);
    assert_eq!(t["php.lab.local"].requests, 1);
}

#[test]
fn global_config_keeps_the_traffic_log_when_the_access_log_is_off() {
    let n = NginxSettings { access_log: "off".into(), ..NginxSettings::default() };
    let r = n.render();
    assert!(r.contains("access_log /var/log/nginx/forge-traffic.log forge_traffic;"));
    assert!(!r.contains("access_log off"));
}
