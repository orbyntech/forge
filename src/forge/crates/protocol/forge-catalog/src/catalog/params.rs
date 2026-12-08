//! Shorthands for declaring package parameters.

use crate::{Param, ParamKind};

pub(super) const fn p(
    key: &'static str,
    label: &'static str,
    kind: ParamKind,
    default: &'static str,
    help: &'static str,
) -> Param {
    Param { key, label, kind, default, help, must_accept: false }
}

pub(super) const PORT: ParamKind = ParamKind::Port;
pub(super) const BIND: Param = p(
    "bind",
    "Listen on",
    ParamKind::Choice { options: &["localhost", "all"] },
    "localhost",
    "`all` exposes the service on every interface; keep `localhost` unless other nodes connect to it.",
);
