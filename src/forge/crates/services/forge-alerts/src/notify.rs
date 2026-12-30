//! Alarm notifications (#11, D-110): channels, policies and durable delivery.
//!
//! Three steps, each safe to repeat:
//!
//! 1. **Outbox.** The store writes an alarm transition in the transaction
//!    that opens or closes the alarm.
//! 2. **Plan** ([`Notifier::plan`]). Each unplanned transition becomes one
//!    delivery per matching policy and channel, added together with the
//!    "planned" mark. A unique key per alarm, event, policy and channel makes
//!    a repeat add nothing.
//! 3. **Dispatch** ([`Notifier::dispatch`]). Due deliveries are leased, sent
//!    and recorded with every attempt. Failures retry with backoff up to a
//!    limit, then the delivery is `failed`.
//!
//! **Silences** (D-112) are checked in one place, just before a message
//! would be sent: a delivery whose alarm an active silence covers is recorded
//! as `suppressed` with that silence. When the silence has ended, planning
//! settles what it held back: one message per channel that brings the
//! receiver up to date (still firing, or recovered where the receiver had
//! been told it fired), or nothing when nothing is left to say.
//!
//! Nothing here writes to an alarm or a rule: a receiver that is down can
//! delay or lose a message, never change what the evaluator recorded.
//! Delivery is at least once: when a receiver accepts a message and the
//! answer is lost, the retry sends it again with the same delivery id.

pub mod background;
pub mod direct;
pub mod email;
pub mod payload;
pub mod people;
pub mod target;

mod channels;
mod config;
mod dispatch;
mod notifier;
mod pauses;
mod planning;
mod policies;
mod retry;
mod transport;
mod work;

pub use config::*;
pub use notifier::*;
pub use pauses::*;
pub use retry::retry_key;
pub use transport::*;
pub use work::*;

#[cfg(test)]
mod tests;
