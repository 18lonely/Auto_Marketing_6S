INSERT INTO users(email,password_hash,role) VALUES('owner@example.invalid','fixture','member');
INSERT INTO pages(owner_id,name,meta_page_id,official_name,token_ref,token_state,capabilities,webhook_state)
VALUES(2,'A','page-A','A','fixture','valid','{"pages_messaging":true}','verified');
INSERT INTO resource_grants(grantee_id,granted_by,page_id,permission) VALUES(1,2,1,'run');
UPDATE agents SET messenger_page_id=1 WHERE id=1;
UPDATE workflows SET action='messenger_reply',page_id=1,trigger_kind='message',
    approval_policy='{"mode":"immediate"}' WHERE id=1;
INSERT INTO messenger_routes(page_id,agent_id,workflow_id,version,zalo_bot_ref,zalo_group_ref)
VALUES(1,1,1,1,'fixture','fixture');
INSERT INTO webhook_events(page_id,event_key,topic,payload,status) VALUES(1,'event-1','message','{}','processed');
UPDATE runs SET trigger_kind='message',request_key=NULL,webhook_event_id=1,
    snapshot='{"approval_policy":{"mode":"immediate"}}' WHERE id=1;
INSERT INTO messenger_conversations(page_id,psid,active_run_id) VALUES(1,'recipient-A',1);
INSERT INTO messenger_messages(conversation_id,event_id,author,run_id,occurred_at,content,status)
VALUES(1,1,'customer',1,UTC_TIMESTAMP(6),'{}','received');
