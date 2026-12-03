INSERT INTO users(email,password_hash,role) VALUES('fixture@example.invalid','fixture','member');
INSERT INTO cli_capabilities(cli_name,version,capabilities) VALUES('fixture','1','{}');
INSERT INTO agents(owner_id,name,root_dir) VALUES(1,'fixture','fixture');
INSERT INTO agent_revisions(agent_id,revision,cli_id,model,manifest) VALUES(1,1,1,'fixture','{}');
INSERT INTO workflows(creator_id,agent_id,name,prompt,trigger_kind,approval_policy)
    VALUES(1,1,'fixture','fixture','manual','{}');
INSERT INTO runs(workflow_id,initiator_id,agent_id,revision_id,cli_version,model,
    trigger_kind,request_key,snapshot,status,tool_call_limit)
    VALUES(1,1,1,1,'1','fixture','manual',UUID_TO_BIN(UUID()),'{}','running',2);
