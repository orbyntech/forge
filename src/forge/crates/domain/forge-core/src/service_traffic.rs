//! Copies of a service that get no requests while their node reports them
//! unhealthy (D-330).

use async_trait::async_trait;
use serde::Serialize;

use crate::clock::Timestamp;
use crate::error::DomainResult;
use crate::ids::{ServerId, ServiceId};

/// A copy that is out of the service's endpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct HeldCopy {
    pub server_id: ServerId,
    pub since: Timestamp,
}

/// What is stored for one service.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServiceTraffic {
    /// Whether unhealthy copies leave the endpoints.
    pub take_out_unhealthy: bool,
    /// The held copies changed and the endpoints were not applied since.
    pub apply_pending: bool,
    pub held: Vec<HeldCopy>,
}

/// Storage of the switch and of the held copies.
#[async_trait]
pub trait ServiceTrafficRepository: Send + Sync + std::fmt::Debug {
    /// The services with the switch on, a held copy or endpoints to apply.
    async fn watched_services(&self) -> DomainResult<Vec<ServiceId>>;
    /// The default (off, nothing held) for a service nothing is stored for.
    async fn service_traffic(&self, service: ServiceId) -> DomainResult<ServiceTraffic>;
    async fn set_take_out_unhealthy(&self, service: ServiceId, on: bool) -> DomainResult<()>;
    /// Replaces the held copies and marks the endpoints as still to apply,
    /// in one transaction.
    async fn put_held_copies(&self, service: ServiceId, held: &[HeldCopy]) -> DomainResult<()>;
    /// The endpoints follow the held copies again.
    async fn endpoints_applied(&self, service: ServiceId) -> DomainResult<()>;
}

/// What a node's health checks say about its copy of a service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyHealth {
    /// It passes every required check.
    Healthy,
    /// A required check fails.
    Unhealthy,
    /// No current result: the node is offline or has not reported yet.
    Unknown,
}

/// Reads the health of a service's copies.
#[async_trait]
pub trait CopyHealthReader: Send + Sync + std::fmt::Debug {
    async fn copies(&self, service: ServiceId) -> DomainResult<Vec<(ServerId, CopyHealth)>>;
}
