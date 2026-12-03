-- Apply after budget.sql in a fresh fixture database.
UPDATE runs SET tool_call_limit=1 WHERE id=1;
INSERT INTO agents(owner_id,name,root_dir) VALUES(1,'peer','fixture-peer');
INSERT INTO knowledge_sources(agent_id,relative_path,version_hash,media_type,status)
VALUES (1,'fixture',UNHEX(SHA2('v1',256)),'text/plain','ready'),
       (2,'fixture',UNHEX(SHA2('v1',256)),'text/plain','ready');
