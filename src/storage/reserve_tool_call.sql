UPDATE runs
SET tool_calls_used = tool_calls_used + 1
WHERE id = ? AND status = 'running' AND tool_calls_used < tool_call_limit
