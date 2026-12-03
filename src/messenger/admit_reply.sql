SELECT c.id AS conversation, m.id AS first_message,
       e.id AS first_event, w.id AS workflow, w.creator_id, w.agent_id,
       CAST(JSON_OBJECT('prompt',w.prompt,'approval_policy',w.approval_policy,'approver_id',w.approver_id,
           'route_version',rt.version,'conversation_version',c.version) AS CHAR CHARACTER SET utf8mb4) AS snapshot,
       rev.id AS revision_id, rev.model, rev.reasoning_level, cli.version AS cli_version
FROM webhook_events e
JOIN messenger_messages m ON m.event_id=e.id AND m.author='customer' AND m.run_id IS NULL
JOIN messenger_conversations c ON c.id=m.conversation_id AND c.page_id=e.page_id
JOIN pages p ON p.id=c.page_id
JOIN messenger_routes rt ON rt.page_id=p.id
JOIN workflows w ON w.id=rt.workflow_id AND w.agent_id=rt.agent_id AND w.page_id=p.id
JOIN agent_revisions rev ON rev.id=(
    SELECT r.id FROM agent_revisions r WHERE r.agent_id=rt.agent_id ORDER BY r.revision DESC LIMIT 1
)
JOIN cli_capabilities cli ON cli.id=rev.cli_id AND cli.enabled
LEFT JOIN resource_grants g ON g.page_id=p.id AND g.grantee_id=w.creator_id AND g.permission='run'
LEFT JOIN resource_grants a ON a.page_id=p.id AND a.grantee_id=w.approver_id AND a.permission='approve'
WHERE e.topic='message' AND e.status='pending' AND c.mode='auto' AND c.active_run_id IS NULL
  AND (c.enabled_since IS NULL OR m.occurred_at>=c.enabled_since)
  AND m.occurred_at BETWEEN UTC_TIMESTAMP(6)-INTERVAL 24 HOUR AND UTC_TIMESTAMP(6)
  AND w.enabled AND w.action='messenger_reply' AND w.trigger_kind='message'
  AND (w.creator_id=p.owner_id OR g.id IS NOT NULL)
  AND p.token_state='valid' AND p.webhook_state='verified'
  AND JSON_CONTAINS(p.capabilities,'true','$.pages_messaging')
  AND (w.approval_policy->>'$.mode'='immediate' OR
      (w.approval_policy->>'$.mode'='required' AND (w.approver_id=p.owner_id OR a.id IS NOT NULL)))
  AND NOT EXISTS (SELECT 1 FROM messenger_messages unresolved WHERE unresolved.conversation_id=c.id
      AND (unresolved.author='unknown' OR unresolved.status IN ('sending','reconcile')))
ORDER BY m.id LIMIT 1 FOR UPDATE SKIP LOCKED
