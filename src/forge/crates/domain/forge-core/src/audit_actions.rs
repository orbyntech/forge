//! Audit action names. Each is defined once, so a success and its denial
//! are always recorded under the same name and the audit log can be searched
//! by one string.

/// `access.assign`.
pub const ACCESS_ASSIGN: &str = "access.assign";
/// `access.assignment.expire`.
pub const ACCESS_ASSIGNMENT_EXPIRE: &str = "access.assignment.expire";
/// `access.group.create`.
pub const ACCESS_GROUP_CREATE: &str = "access.group.create";
/// `access.group.delete`.
pub const ACCESS_GROUP_DELETE: &str = "access.group.delete";
/// `access.group.member.add`.
pub const ACCESS_GROUP_MEMBER_ADD: &str = "access.group.member.add";
/// `access.group.member.remove`.
pub const ACCESS_GROUP_MEMBER_REMOVE: &str = "access.group.member.remove";
/// `access.group.update`.
pub const ACCESS_GROUP_UPDATE: &str = "access.group.update";
/// `access.profile.archive`.
pub const ACCESS_PROFILE_ARCHIVE: &str = "access.profile.archive";
/// `access.profile.create`.
pub const ACCESS_PROFILE_CREATE: &str = "access.profile.create";
/// `access.profile.publish`.
pub const ACCESS_PROFILE_PUBLISH: &str = "access.profile.publish";
/// `access.unassign`.
pub const ACCESS_UNASSIGN: &str = "access.unassign";
/// `agent.auto_update.failed`.
pub const AGENT_AUTO_UPDATE_FAILED: &str = "agent.auto_update.failed";
/// `agent.auto_update.node_refused`.
pub const AGENT_AUTO_UPDATE_NODE_REFUSED: &str = "agent.auto_update.node_refused";
/// `agent.auto_update.refused`.
pub const AGENT_AUTO_UPDATE_REFUSED: &str = "agent.auto_update.refused";
/// `agent.auto_update.start`.
pub const AGENT_AUTO_UPDATE_START: &str = "agent.auto_update.start";
/// `agent.auto_update.update`.
pub const AGENT_AUTO_UPDATE_UPDATE: &str = "agent.auto_update.update";
/// `agent.rollout`.
pub const AGENT_ROLLOUT: &str = "agent.rollout";
/// `agent.update`.
pub const AGENT_UPDATE: &str = "agent.update";
/// `alert.alarm.acknowledge`.
pub const ALERT_ALARM_ACKNOWLEDGE: &str = "alert.alarm.acknowledge";
/// `alert.alarm.note`.
pub const ALERT_ALARM_NOTE: &str = "alert.alarm.note";
/// `alert.alarm.unacknowledge`.
pub const ALERT_ALARM_UNACKNOWLEDGE: &str = "alert.alarm.unacknowledge";
/// `alert.rule.create`.
pub const ALERT_RULE_CREATE: &str = "alert.rule.create";
/// `alert.rule.delete`.
pub const ALERT_RULE_DELETE: &str = "alert.rule.delete";
/// `alert.rule.update`.
pub const ALERT_RULE_UPDATE: &str = "alert.rule.update";
/// `apikey.create`.
pub const APIKEY_CREATE: &str = "apikey.create";
/// `apikey.revoke`.
pub const APIKEY_REVOKE: &str = "apikey.revoke";
/// `apikey.revoke_all`.
pub const APIKEY_REVOKE_ALL: &str = "apikey.revoke_all";
/// `audit.checkpoint`: a checkpoint failed or no longer matches the log.
pub const AUDIT_CHECKPOINT: &str = "audit.checkpoint";
/// `audit.checkpoint.accept`: an operator started new checkpoint files.
pub const AUDIT_CHECKPOINT_ACCEPT: &str = "audit.checkpoint.accept";
/// `audit.key.new`: an operator made a new signing key on the server.
pub const AUDIT_KEY_NEW: &str = "audit.key.new";
/// `audit.export`.
pub const AUDIT_EXPORT: &str = "audit.export";
/// `auth.login`.
pub const AUTH_LOGIN: &str = "auth.login";
/// `auth.logout`.
pub const AUTH_LOGOUT: &str = "auth.logout";
/// `auth.mfa.reset`.
pub const AUTH_MFA_RESET: &str = "auth.mfa.reset";
/// `auth.passkey.add`.
pub const AUTH_PASSKEY_ADD: &str = "auth.passkey.add";
/// `auth.passkey.add_begin`.
pub const AUTH_PASSKEY_ADD_BEGIN: &str = "auth.passkey.add_begin";
/// `auth.passkey.remove`.
pub const AUTH_PASSKEY_REMOVE: &str = "auth.passkey.remove";
/// `auth.passkey.remove_all`.
pub const AUTH_PASSKEY_REMOVE_ALL: &str = "auth.passkey.remove_all";
/// `auth.passkey.rename`.
pub const AUTH_PASSKEY_RENAME: &str = "auth.passkey.rename";
/// `auth.step_up`.
pub const AUTH_STEP_UP: &str = "auth.step_up";
/// `auth.totp.enroll`.
pub const AUTH_TOTP_ENROLL: &str = "auth.totp.enroll";
/// `certificate.delete`.
pub const CERTIFICATE_DELETE: &str = "certificate.delete";
/// `certificate.upload`.
pub const CERTIFICATE_UPLOAD: &str = "certificate.upload";
/// `cluster.create`.
pub const CLUSTER_CREATE: &str = "cluster.create";
/// `cluster.delete`.
pub const CLUSTER_DELETE: &str = "cluster.delete";
/// `cluster.profile.apply`.
pub const CLUSTER_PROFILE_APPLY: &str = "cluster.profile.apply";
/// `cluster.profile.remove`.
pub const CLUSTER_PROFILE_REMOVE: &str = "cluster.profile.remove";
/// `cluster.profile.update`.
pub const CLUSTER_PROFILE_UPDATE: &str = "cluster.profile.update";
/// `cluster.update`.
pub const CLUSTER_UPDATE: &str = "cluster.update";
/// `config.mfa`.
pub const CONFIG_MFA: &str = "config.mfa";
/// `connector.approve`.
pub const CONNECTOR_APPROVE: &str = "connector.approve";
/// `connector.revoke`.
pub const CONNECTOR_REVOKE: &str = "connector.revoke";
/// `container.env.reveal`.
pub const CONTAINER_ENV_REVEAL: &str = "container.env.reveal";
/// `container.exec_close`.
pub const CONTAINER_EXEC_CLOSE: &str = "container.exec_close";
/// `deployment.succeeded`.
pub const DEPLOYMENT_SUCCEEDED: &str = "deployment.succeeded";
/// `dns.change`.
pub const DNS_CHANGE: &str = "dns.change";
/// `environment.create`.
pub const ENVIRONMENT_CREATE: &str = "environment.create";
/// `environment.delete`.
pub const ENVIRONMENT_DELETE: &str = "environment.delete";
/// `environment.move`.
pub const ENVIRONMENT_MOVE: &str = "environment.move";
/// `environment.promote`.
pub const ENVIRONMENT_PROMOTE: &str = "environment.promote";
/// `environment.redeploy`.
pub const ENVIRONMENT_REDEPLOY: &str = "environment.redeploy";
/// `environment.rename`.
pub const ENVIRONMENT_RENAME: &str = "environment.rename";
/// `environment.set_project`.
pub const ENVIRONMENT_SET_PROJECT: &str = "environment.set_project";
/// `environment.update`.
pub const ENVIRONMENT_UPDATE: &str = "environment.update";
/// `fabric.apply`.
pub const FABRIC_APPLY: &str = "fabric.apply";
/// `fabric.delete`.
pub const FABRIC_DELETE: &str = "fabric.delete";
/// `fabric.resync`.
pub const FABRIC_RESYNC: &str = "fabric.resync";
/// `fabric.update`.
pub const FABRIC_UPDATE: &str = "fabric.update";
/// `file.acl`.
pub const FILE_ACL: &str = "file.acl";
/// `file.archive`.
pub const FILE_ARCHIVE: &str = "file.archive";
/// `file.archive.delete`.
pub const FILE_ARCHIVE_DELETE: &str = "file.archive.delete";
/// `file.archive.read`.
pub const FILE_ARCHIVE_READ: &str = "file.archive.read";
/// `file.chmod`.
pub const FILE_CHMOD: &str = "file.chmod";
/// `file.chown`.
pub const FILE_CHOWN: &str = "file.chown";
/// `file.compress`.
pub const FILE_COMPRESS: &str = "file.compress";
/// `file.copy`.
pub const FILE_COPY: &str = "file.copy";
/// `file.delete`.
pub const FILE_DELETE: &str = "file.delete";
/// `file.delete.permanent`.
pub const FILE_DELETE_PERMANENT: &str = "file.delete.permanent";
/// `file.download`.
pub const FILE_DOWNLOAD: &str = "file.download";
/// `file.extract`.
pub const FILE_EXTRACT: &str = "file.extract";
/// `file.grant.create`.
pub const FILE_GRANT_CREATE: &str = "file.grant.create";
/// `file.grant.reset_password`.
pub const FILE_GRANT_RESET_PASSWORD: &str = "file.grant.reset_password";
/// `file.grant.revoke`.
pub const FILE_GRANT_REVOKE: &str = "file.grant.revoke";
/// `file.hash`.
pub const FILE_HASH: &str = "file.hash";
/// `file.list`.
pub const FILE_LIST: &str = "file.list";
/// `file.mkdir`.
pub const FILE_MKDIR: &str = "file.mkdir";
/// `file.move`.
pub const FILE_MOVE: &str = "file.move";
/// `file.read`.
pub const FILE_READ: &str = "file.read";
/// `file.revision.read`.
pub const FILE_REVISION_READ: &str = "file.revision.read";
/// `file.root.create`.
pub const FILE_ROOT_CREATE: &str = "file.root.create";
/// `file.root.delete`.
pub const FILE_ROOT_DELETE: &str = "file.root.delete";
/// `file.search`.
pub const FILE_SEARCH: &str = "file.search";
/// `file.sftp.connect`.
pub const FILE_SFTP_CONNECT: &str = "file.sftp.connect";
/// `file.sftp.disconnect`.
pub const FILE_SFTP_DISCONNECT: &str = "file.sftp.disconnect";
/// `file.sftp.download`.
pub const FILE_SFTP_DOWNLOAD: &str = "file.sftp.download";
/// `file.sftp.upload`.
pub const FILE_SFTP_UPLOAD: &str = "file.sftp.upload";
/// `file.stat`.
pub const FILE_STAT: &str = "file.stat";
/// `file.trash.list`.
pub const FILE_TRASH_LIST: &str = "file.trash.list";
/// `file.trash.purge`.
pub const FILE_TRASH_PURGE: &str = "file.trash.purge";
/// `file.trash.restore`.
pub const FILE_TRASH_RESTORE: &str = "file.trash.restore";
/// `file.upload`.
pub const FILE_UPLOAD: &str = "file.upload";
/// `file.upload.abort`.
pub const FILE_UPLOAD_ABORT: &str = "file.upload.abort";
/// `file.upload.chunk`.
pub const FILE_UPLOAD_CHUNK: &str = "file.upload.chunk";
/// `idempotency.replay`.
pub const IDEMPOTENCY_REPLAY: &str = "idempotency.replay";
/// `ingress.dns.failover`.
pub const INGRESS_DNS_FAILOVER: &str = "ingress.dns.failover";
/// `job.retry`.
pub const JOB_RETRY: &str = "job.retry";
/// An AI connector became known, or its metadata document changed.
pub const OAUTH_CLIENT_REGISTER: &str = "oauth.client.register";
/// `mcp.approval.cancel`.
pub const MCP_APPROVAL_CANCEL: &str = "mcp.approval.cancel";
/// `mcp.approval.decide`.
pub const MCP_APPROVAL_DECIDE: &str = "mcp.approval.decide";
/// `mcp.approval.request`.
pub const MCP_APPROVAL_REQUEST: &str = "mcp.approval.request";
/// `mcp.tool.denied`.
pub const MCP_TOOL_DENIED: &str = "mcp.tool.denied";
/// `mcp.tool.read`: an agent read file contents, logs or the audit log
/// (D-367). Records the tool, node, status and size, never the contents.
pub const MCP_TOOL_READ: &str = "mcp.tool.read";
/// `names.suffix.update`.
pub const NAMES_SUFFIX_UPDATE: &str = "names.suffix.update";
/// `network.tunnel.close`.
pub const NETWORK_TUNNEL_CLOSE: &str = "network.tunnel.close";
/// `network.tunnel.direct`.
pub const NETWORK_TUNNEL_DIRECT: &str = "network.tunnel.direct";
/// `network.tunnel.grant.create`.
pub const NETWORK_TUNNEL_GRANT_CREATE: &str = "network.tunnel.grant.create";
/// `network.tunnel.grant.revoke`.
pub const NETWORK_TUNNEL_GRANT_REVOKE: &str = "network.tunnel.grant.revoke";
/// `network.tunnel.open`.
pub const NETWORK_TUNNEL_OPEN: &str = "network.tunnel.open";
/// `network.tunnel.revoke`.
pub const NETWORK_TUNNEL_REVOKE: &str = "network.tunnel.revoke";
/// `node.onboard`.
pub const NODE_ONBOARD: &str = "node.onboard";
/// `notification.delivery.retry`.
pub const NOTIFICATION_DELIVERY_RETRY: &str = "notification.delivery.retry";
/// `oauth.client.revoke`.
pub const OAUTH_CLIENT_REVOKE: &str = "oauth.client.revoke";
/// `oauth.device.approve`.
pub const OAUTH_DEVICE_APPROVE: &str = "oauth.device.approve";
/// `oauth.device.lookup`.
pub const OAUTH_DEVICE_LOOKUP: &str = "oauth.device.lookup";
/// `oauth.device.token`.
pub const OAUTH_DEVICE_TOKEN: &str = "oauth.device.token";
/// `package.install`.
pub const PACKAGE_INSTALL: &str = "package.install";
/// `package.update`.
pub const PACKAGE_UPDATE: &str = "package.update";
/// `package.update_notice`: an update was skipped, put off or shown again.
pub const PACKAGE_UPDATE_NOTICE: &str = "package.update_notice";
/// `package.rollback`.
pub const PACKAGE_ROLLBACK: &str = "package.rollback";
/// `package.update_policy`.
pub const PACKAGE_UPDATE_POLICY: &str = "package.update_policy";
/// `platform.init`.
pub const PLATFORM_INIT: &str = "platform.init";
/// `plugin.install`.
pub const PLUGIN_INSTALL: &str = "plugin.install";
/// `plugin.invoke`.
pub const PLUGIN_INVOKE: &str = "plugin.invoke";
/// `plugin.manage`.
pub const PLUGIN_MANAGE: &str = "plugin.manage";
/// `plugin.quarantine`.
pub const PLUGIN_QUARANTINE: &str = "plugin.quarantine";
/// `plugin.uninstall`.
pub const PLUGIN_UNINSTALL: &str = "plugin.uninstall";
/// `plugin.upgrade`.
pub const PLUGIN_UPGRADE: &str = "plugin.upgrade";
/// `project.create`.
pub const PROJECT_CREATE: &str = "project.create";
/// `project.delete`.
pub const PROJECT_DELETE: &str = "project.delete";
/// `project.update`.
pub const PROJECT_UPDATE: &str = "project.update";
/// `role.grant`.
pub const ROLE_GRANT: &str = "role.grant";
/// `role.revoke`.
pub const ROLE_REVOKE: &str = "role.revoke";
/// `secret.delete`.
pub const SECRET_DELETE: &str = "secret.delete";
/// `server.assign`.
pub const SERVER_ASSIGN: &str = "server.assign";
/// `server.dns_rename`.
pub const SERVER_DNS_RENAME: &str = "server.dns_rename";
/// `server.enrollment_token.create`.
pub const SERVER_ENROLLMENT_TOKEN_CREATE: &str = "server.enrollment_token.create";
/// `server.enrollment_token.revoke`.
pub const SERVER_ENROLLMENT_TOKEN_REVOKE: &str = "server.enrollment_token.revoke";
/// `server.hostname.accept`.
pub const SERVER_HOSTNAME_ACCEPT: &str = "server.hostname.accept";
/// `server.logins.update`.
pub const SERVER_LOGINS_UPDATE: &str = "server.logins.update";
/// `server.remove`.
pub const SERVER_REMOVE: &str = "server.remove";
/// `server.rename`.
pub const SERVER_RENAME: &str = "server.rename";
/// `server.revoke`.
pub const SERVER_REVOKE: &str = "server.revoke";
/// `server.ssh_endpoint`.
pub const SERVER_SSH_ENDPOINT: &str = "server.ssh_endpoint";
/// `server.terminal_account.create`.
pub const SERVER_TERMINAL_ACCOUNT_CREATE: &str = "server.terminal_account.create";
/// `service_account.create`.
pub const SERVICE_ACCOUNT_CREATE: &str = "service_account.create";
/// `service_account.delete`.
pub const SERVICE_ACCOUNT_DELETE: &str = "service_account.delete";
/// `service_account.token.create`.
pub const SERVICE_ACCOUNT_TOKEN_CREATE: &str = "service_account.token.create";
/// `service_account.token.revoke`.
pub const SERVICE_ACCOUNT_TOKEN_REVOKE: &str = "service_account.token.revoke";
/// `service.create`.
pub const SERVICE_CREATE: &str = "service.create";
/// `service.delete`.
pub const SERVICE_DELETE: &str = "service.delete";
/// `service.deploy`.
pub const SERVICE_DEPLOY: &str = "service.deploy";
/// `service.health.update`.
pub const SERVICE_HEALTH_UPDATE: &str = "service.health.update";
/// `service.place`.
pub const SERVICE_PLACE: &str = "service.place";
/// `service.traffic`: whether unhealthy copies leave the endpoints.
pub const SERVICE_TRAFFIC: &str = "service.traffic";
/// `service.traffic.copies`: unhealthy copies left the endpoints or came back.
pub const SERVICE_TRAFFIC_COPIES: &str = "service.traffic.copies";
/// `session.revoke`.
pub const SESSION_REVOKE: &str = "session.revoke";
/// `settings.delete`.
pub const SETTINGS_DELETE: &str = "settings.delete";
/// `settings.update`.
pub const SETTINGS_UPDATE: &str = "settings.update";
/// `site.apply`.
pub const SITE_APPLY: &str = "site.apply";
/// `site.cache_clear`.
pub const SITE_CACHE_CLEAR: &str = "site.cache_clear";
/// `site.certificate.renew`.
pub const SITE_CERTIFICATE_RENEW: &str = "site.certificate.renew";
/// `site.create`.
pub const SITE_CREATE: &str = "site.create";
/// `site.delete`.
pub const SITE_DELETE: &str = "site.delete";
/// `site.logs_read`.
pub const SITE_LOGS_READ: &str = "site.logs_read";
/// `site.remove`.
pub const SITE_REMOVE: &str = "site.remove";
/// `site.update`.
pub const SITE_UPDATE: &str = "site.update";
/// `stack.create`.
pub const STACK_CREATE: &str = "stack.create";
/// `stack.delete`.
pub const STACK_DELETE: &str = "stack.delete";
/// `stack.deploy`.
pub const STACK_DEPLOY: &str = "stack.deploy";
/// `stack.down`.
pub const STACK_DOWN: &str = "stack.down";
/// `stack.expose`.
pub const STACK_EXPOSE: &str = "stack.expose";
/// `stack.service`.
pub const STACK_SERVICE: &str = "stack.service";
/// `stack.update`.
pub const STACK_UPDATE: &str = "stack.update";
/// `system.update`.
pub const SYSTEM_UPDATE: &str = "system.update";
/// `system.update.agents`.
pub const SYSTEM_UPDATE_AGENTS: &str = "system.update.agents";
/// `system.update.completed`.
pub const SYSTEM_UPDATE_COMPLETED: &str = "system.update.completed";
/// `system.update.failed`.
pub const SYSTEM_UPDATE_FAILED: &str = "system.update.failed";
/// `tags.update`.
pub const TAGS_UPDATE: &str = "tags.update";
/// `tenant.create`.
pub const TENANT_CREATE: &str = "tenant.create";
/// `terminal.exec`.
pub const TERMINAL_EXEC: &str = "terminal.exec";
/// `terminal.exec_close`.
pub const TERMINAL_EXEC_CLOSE: &str = "terminal.exec_close";
/// `remote.login_grant.create`.
pub const REMOTE_LOGIN_GRANT_CREATE: &str = "remote.login_grant.create";
/// `remote.login_grant.delete`.
pub const REMOTE_LOGIN_GRANT_DELETE: &str = "remote.login_grant.delete";
/// `remote.rule.create`.
pub const REMOTE_RULE_CREATE: &str = "remote.rule.create";
/// `remote.rule.update`.
pub const REMOTE_RULE_UPDATE: &str = "remote.rule.update";
/// `remote.rule.delete`.
pub const REMOTE_RULE_DELETE: &str = "remote.rule.delete";
/// `remote.request.create`: somebody asks others to decide.
pub const REMOTE_REQUEST_CREATE: &str = "remote.request.create";
/// `remote.request.approve`.
pub const REMOTE_REQUEST_APPROVE: &str = "remote.request.approve";
/// `remote.request.deny`.
pub const REMOTE_REQUEST_DENY: &str = "remote.request.deny";
/// `remote.request.cancel`.
pub const REMOTE_REQUEST_CANCEL: &str = "remote.request.cancel";
/// `remote.break_glass`: somebody goes past the approvals.
pub const REMOTE_BREAK_GLASS: &str = "remote.break_glass";
/// `remote.break_glass.review`.
pub const REMOTE_BREAK_GLASS_REVIEW: &str = "remote.break_glass.review";
/// `remote.approval_times.update`.
pub const REMOTE_APPROVAL_TIMES_UPDATE: &str = "remote.approval_times.update";
/// `remote.login_policy.update`.
pub const REMOTE_LOGIN_POLICY_UPDATE: &str = "remote.login_policy.update";
/// `terminal.revoke`.
pub const TERMINAL_REVOKE: &str = "terminal.revoke";
/// Somebody watched or downloaded a recording (D-337).
pub const TERMINAL_REPLAY: &str = "terminal.replay";
/// A session that has to be recorded could not be.
pub const TERMINAL_UNRECORDED: &str = "terminal.unrecorded";
/// Recordings were deleted before their time, to make room.
pub const TERMINAL_RECORDINGS_REMOVED: &str = "terminal.recordings.removed";
/// What is recorded changed.
pub const REMOTE_RECORDINGS_UPDATE: &str = "remote.recordings.update";
/// `user.create`.
pub const USER_CREATE: &str = "user.create";
/// `user.delete`.
pub const USER_DELETE: &str = "user.delete";
/// `user.disable`.
pub const USER_DISABLE: &str = "user.disable";
/// `user.enable`.
pub const USER_ENABLE: &str = "user.enable";
/// `user.password.change`.
pub const USER_PASSWORD_CHANGE: &str = "user.password.change";
/// `user.profile.update`.
pub const USER_PROFILE_UPDATE: &str = "user.profile.update";
/// `user.update`.
pub const USER_UPDATE: &str = "user.update";
/// `vault.create`.
pub const VAULT_CREATE: &str = "vault.create";
/// `vault.delete`.
pub const VAULT_DELETE: &str = "vault.delete";
/// `vault.reveal`.
pub const VAULT_REVEAL: &str = "vault.reveal";
/// `vault.update`.
pub const VAULT_UPDATE: &str = "vault.update";
