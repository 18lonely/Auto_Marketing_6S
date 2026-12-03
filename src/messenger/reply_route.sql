SELECT c.id AS conversation, c.version AS conversation_version, c.psid,
       r.revision_id, CAST(w.approval_policy->>'$.mode' AS CHAR CHARACTER SET utf8mb4) AS policy_mode, w.approver_id, rt.version AS route_version, p.meta_page_id
FROM messenger_conversations c
JOIN runs r ON r.id = c.active_run_id
JOIN pages p ON p.id = c.page_id
JOIN messenger_routes rt ON rt.page_id = p.id
    AND rt.agent_id = r.agent_id AND rt.workflow_id = r.workflow_id
JOIN workflows w ON w.id = rt.workflow_id
JOIN webhook_events e ON e.id = r.webhook_event_id AND e.page_id = p.id AND e.topic = 'message'
JOIN messenger_messages first_input ON first_input.event_id = e.id AND first_input.run_id = r.id
    AND first_input.conversation_id = c.id AND first_input.author = 'customer'
LEFT JOIN resource_grants g ON g.page_id = p.id AND g.grantee_id = r.initiator_id AND g.permission = 'run'
LEFT JOIN resource_grants approver ON approver.page_id=p.id AND approver.grantee_id=w.approver_id AND approver.permission='approve'
WHERE r.id = ? AND r.status = ? AND r.trigger_kind = 'message'
    AND c.mode = 'auto' AND w.enabled AND w.action = 'messenger_reply' AND w.trigger_kind = 'message'
    AND (p.owner_id = r.initiator_id OR g.id IS NOT NULL)
    AND (r.snapshot->'$.route_version' IS NULL OR r.snapshot->'$.route_version'=rt.version)
    AND (r.snapshot->'$.conversation_version' IS NULL OR r.snapshot->'$.conversation_version'=c.version)
    AND p.token_state = 'valid' AND JSON_CONTAINS(p.capabilities, 'true', '$.pages_messaging')
    AND JSON_UNQUOTE(JSON_EXTRACT(r.snapshot, '$.approval_policy.mode')) = JSON_UNQUOTE(JSON_EXTRACT(w.approval_policy, '$.mode'))
    AND JSON_UNQUOTE(JSON_EXTRACT(w.approval_policy, '$.mode')) IN ('immediate','required')
    AND (w.approval_policy->>'$.mode' = 'immediate' OR
         (r.snapshot->>'$.approver_id' = CAST(w.approver_id AS CHAR) AND (p.owner_id=w.approver_id OR approver.id IS NOT NULL)))
    AND w.page_id = p.id AND w.agent_id = r.agent_id
FOR UPDATE
