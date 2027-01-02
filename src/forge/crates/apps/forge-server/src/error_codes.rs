//! The `code` field of API error responses. Clients match on these, so each
//! is defined once here.

/// `agent_outdated`.
pub const AGENT_OUTDATED: &str = "agent_outdated";
/// `agent_update_required`.
pub const AGENT_UPDATE_REQUIRED: &str = "agent_update_required";
/// `bad_node_response`.
pub const BAD_NODE_RESPONSE: &str = "bad_node_response";
/// `bad_request`.
pub const BAD_REQUEST: &str = "bad_request";
/// `container_name_in_use`: a first side-by-side release takes away a
/// container name other services use.
pub const CONTAINER_NAME_IN_USE: &str = "container_name_in_use";
/// `busy`.
pub const BUSY: &str = "busy";
/// `challenge_failed`.
pub const CHALLENGE_FAILED: &str = "challenge_failed";
/// `challenge_required`.
pub const CHALLENGE_REQUIRED: &str = "challenge_required";
/// `conflict`.
pub const CONFLICT: &str = "conflict";
/// `disabled`.
pub const DISABLED: &str = "disabled";
/// `elevated_tokens_disabled`.
pub const ELEVATED_TOKENS_DISABLED: &str = "elevated_tokens_disabled";
/// `escalation`.
pub const ESCALATION: &str = "escalation";
/// `file_error`.
pub const FILE_ERROR: &str = "file_error";
/// `forbidden`.
pub const FORBIDDEN: &str = "forbidden";
/// `idempotency_in_progress`.
pub const IDEMPOTENCY_IN_PROGRESS: &str = "idempotency_in_progress";
/// `idempotency_key_reused`.
pub const IDEMPOTENCY_KEY_REUSED: &str = "idempotency_key_reused";
/// `internal`.
pub const INTERNAL: &str = "internal";
/// `invalid`.
pub const INVALID: &str = "invalid";
/// `invalid_api_key`.
pub const INVALID_API_KEY: &str = "invalid_api_key";
/// `invalid_credentials`.
pub const INVALID_CREDENTIALS: &str = "invalid_credentials";
/// `invalid_grant`.
pub const INVALID_GRANT: &str = "invalid_grant";
/// `invalid_mfa`.
pub const INVALID_MFA: &str = "invalid_mfa";
/// `invalid_passkey`.
pub const INVALID_PASSKEY: &str = "invalid_passkey";
/// `invalid_password`.
pub const INVALID_PASSWORD: &str = "invalid_password";
/// `invalid_redirect_uri`.
pub const INVALID_REDIRECT_URI: &str = "invalid_redirect_uri";
/// `invalid_target`.
pub const INVALID_TARGET: &str = "invalid_target";
/// `invalid_token`.
pub const INVALID_TOKEN: &str = "invalid_token";
/// `mfa_method_off`.
pub const MFA_METHOD_OFF: &str = "mfa_method_off";
/// `mfa_not_enrolled`: the caller has no MFA factor of their own.
pub const MFA_NOT_ENROLLED: &str = "mfa_not_enrolled";
/// `mfa_required`.
pub const MFA_REQUIRED: &str = "mfa_required";
/// `passkey_required`: the account has a passkey, so nothing else proves it is them.
pub const PASSKEY_REQUIRED: &str = "passkey_required";
/// `multiple_workspaces`.
pub const MULTIPLE_WORKSPACES: &str = "multiple_workspaces";
/// `node_error`.
pub const NODE_ERROR: &str = "node_error";
/// `node_timeout`.
pub const NODE_TIMEOUT: &str = "node_timeout";
/// `not_configured`.
pub const NOT_CONFIGURED: &str = "not_configured";
/// `not_found`.
pub const NOT_FOUND: &str = "not_found";
/// `password_required`.
pub const PASSWORD_REQUIRED: &str = "password_required";
/// `pin_limit`.
pub const PIN_LIMIT: &str = "pin_limit";
/// `provider_error`.
pub const PROVIDER_ERROR: &str = "provider_error";
/// `query_limit`.
pub const QUERY_LIMIT: &str = "query_limit";
/// `query_name_taken`.
pub const QUERY_NAME_TAKEN: &str = "query_name_taken";
/// `rate_limited`.
pub const RATE_LIMITED: &str = "rate_limited";
/// `reauthentication_required`.
pub const REAUTHENTICATION_REQUIRED: &str = "reauthentication_required";
/// `rollout_running`.
pub const ROLLOUT_RUNNING: &str = "rollout_running";
/// `sftp_disabled`.
pub const SFTP_DISABLED: &str = "sftp_disabled";
/// `signal_limit`.
pub const SIGNAL_LIMIT: &str = "signal_limit";
/// `signal_name_taken`.
pub const SIGNAL_NAME_TAKEN: &str = "signal_name_taken";
/// `login_not_granted`: no login grant covers the account, the command or
/// the shell.
pub const LOGIN_NOT_GRANTED: &str = "login_not_granted";
/// `not_recorded`: this session has to be recorded, and cannot be (D-337).
pub const NOT_RECORDED: &str = "not_recorded";
/// `blocked_by_rule`: a rule blocks this command or shell (D-336).
pub const BLOCKED_BY_RULE: &str = "blocked_by_rule";
/// `approval_required`: a rule asks for an approval.
pub const APPROVAL_REQUIRED: &str = "approval_required";
/// `approval_pending`: asked for, and the client does not wait.
pub const APPROVAL_PENDING: &str = "approval_pending";
/// `approval_denied`.
pub const APPROVAL_DENIED: &str = "approval_denied";
/// `approval_expired`: nobody answered in time.
pub const APPROVAL_EXPIRED: &str = "approval_expired";
/// `approval_cancelled`: the requester took the request back.
pub const APPROVAL_CANCELLED: &str = "approval_cancelled";
/// `approval_used`: an approval is for one start.
pub const APPROVAL_USED: &str = "approval_used";
/// `node_lacks`: a node has no Docker network or address the service names.
pub const NODE_LACKS: &str = "node_lacks";
/// `stale_version`.
pub const STALE_VERSION: &str = "stale_version";
/// `reason_required`.
pub const REASON_REQUIRED: &str = "reason_required";
/// `step_up_required`.
pub const STEP_UP_REQUIRED: &str = "step_up_required";
/// `throttled`.
pub const THROTTLED: &str = "throttled";
/// `timeout`.
pub const TIMEOUT: &str = "timeout";
/// `too_large`.
pub const TOO_LARGE: &str = "too_large";
/// `tunnel_limit`.
pub const TUNNEL_LIMIT: &str = "tunnel_limit";
/// `unauthenticated`.
pub const UNAUTHENTICATED: &str = "unauthenticated";
/// `unsupported_grant_type`.
pub const UNSUPPORTED_GRANT_TYPE: &str = "unsupported_grant_type";
/// `unsupported_media_type`.
pub const UNSUPPORTED_MEDIA_TYPE: &str = "unsupported_media_type";
