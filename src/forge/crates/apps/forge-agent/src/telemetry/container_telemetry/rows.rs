//! A helper answer as spool rows (D-142).

use forge_core::spool::{self, ContainerLine, ContainerMinuteRow, Row};

use super::{Batch, Labels, Sample, Stream};

fn labels(l: &Labels) -> spool::Labels {
    spool::Labels {
        forge_app: l.forge_app.clone(),
        forge_stack: l.forge_stack.clone(),
        compose_project: l.compose_project.clone(),
        compose_service: l.compose_service.clone(),
    }
}

/// The batch's lines, one row each.
pub fn lines(b: &Batch) -> impl Iterator<Item = Row> + '_ {
    b.lines.iter().map(|l| {
        Row::ContainerLog(ContainerLine {
            ts: l.ts_ns.div_euclid(1_000_000),
            stream: match l.stream {
                Stream::Stdout => spool::Stream::Stdout,
                Stream::Stderr => spool::Stream::Stderr,
            },
            cid: l.container.id.clone(),
            name: l.container.name.clone(),
            image: l.container.image.clone(),
            labels: labels(&l.container.labels),
            line: l.line.clone(),
        })
    })
}

/// The samples as rows of the minute starting at `minute` (epoch ms).
pub fn samples(s: &[Sample], minute: i64) -> impl Iterator<Item = Row> + '_ {
    s.iter().take(forge_proto::messages::MAX_CONTAINER_SAMPLES).map(move |s| {
        Row::ContainerMinute(ContainerMinuteRow {
            minute,
            cid: s.container.id.clone(),
            name: s.container.name.clone(),
            image: s.container.image.clone(),
            labels: labels(&s.container.labels),
            cpu: s.cpu_percent,
            mem_used: s.mem_used,
            mem_limit: s.mem_limit,
            rx: s.rx_per_sec,
            tx: s.tx_per_sec,
            block_read: s.read_per_sec,
            block_write: s.write_per_sec,
            restarts: s.restarts,
        })
    })
}
