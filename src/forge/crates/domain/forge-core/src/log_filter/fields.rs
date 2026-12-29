//! The built-in names of an event. `@Level` always means the built-in one;
//! plain `Level` means the event's own property of that name when it has
//! one, else the built-in; `"Level"` in double quotes is always the property.

use super::expr::{PlaceKind, TextColumn, TimeColumn};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Builtin {
    Level,
    EventType,
    Text(TextColumn),
    Time(TimeColumn),
    Place(PlaceKind),
}

/// The built-in field called `name`, without its `@`, in any case.
pub(super) fn builtin(name: &str) -> Option<Builtin> {
    Some(match name.to_ascii_lowercase().as_str() {
        "level" => Builtin::Level,
        "eventtype" => Builtin::EventType,
        "message" => Builtin::Text(TextColumn::Message),
        "messagetemplate" => Builtin::Text(TextColumn::Template),
        "exception" => Builtin::Text(TextColumn::Exception),
        "traceid" => Builtin::Text(TextColumn::TraceId),
        "spanid" => Builtin::Text(TextColumn::SpanId),
        "source" => Builtin::Text(TextColumn::Source),
        "stream" => Builtin::Text(TextColumn::Stream),
        "container" => Builtin::Text(TextColumn::Container),
        "containerid" => Builtin::Text(TextColumn::ContainerId),
        "stack" => Builtin::Text(TextColumn::Stack),
        "properties" => Builtin::Text(TextColumn::Properties),
        "timestamp" => Builtin::Time(TimeColumn::Event),
        "ingested" => Builtin::Time(TimeColumn::Ingested),
        "service" => Builtin::Place(PlaceKind::Service),
        "environment" => Builtin::Place(PlaceKind::Environment),
        "project" => Builtin::Place(PlaceKind::Project),
        "node" => Builtin::Place(PlaceKind::Node),
        _ => return None,
    })
}

/// The built-in names, for messages.
pub(super) const NAMES: &str = "@Level, @Message, @MessageTemplate, @Exception, @Timestamp, @Ingested, @Service, \
    @Environment, @Project, @Node, @Source, @Stream, @Container, @ContainerId, @Stack, @TraceId, @SpanId, \
    @EventType, @Properties";
