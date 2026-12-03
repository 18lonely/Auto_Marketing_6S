INSERT INTO pages(owner_id,name,meta_page_id,official_name,token_ref,token_state,capabilities,webhook_state)
VALUES(2,'B','page-B','B','fixture','valid','{}','verified');
INSERT INTO agents(owner_id,name,root_dir,messenger_page_id) VALUES(2,'Agent B','b',2);
INSERT INTO agent_revisions(agent_id,revision,cli_id,model,manifest) VALUES(2,7,1,'fixture','{}');
INSERT INTO workflows(creator_id,agent_id,page_id,name,prompt,action,trigger_kind,approval_policy)
VALUES(2,2,2,'B','','messenger_reply','message','{}');
INSERT INTO messenger_routes(page_id,agent_id,workflow_id,version,zalo_bot_ref,zalo_group_ref)
VALUES(2,2,2,1,'bot-B','group-B');
INSERT INTO messenger_conversations(page_id,psid) VALUES(2,'recipient-B');
INSERT INTO resource_grants(grantee_id,granted_by,page_id,permission) VALUES(1,2,1,'test'),(1,2,2,'rate');
INSERT INTO sessions(user_id,token_hash,expires_at)
VALUES(1,UNHEX(SHA2(UNHEX(REPEAT('11',32)),256)),UTC_TIMESTAMP()+INTERVAL 1 HOUR),
      (2,UNHEX(SHA2(UNHEX(REPEAT('22',32)),256)),UTC_TIMESTAMP()+INTERVAL 1 HOUR);
UPDATE messenger_messages SET content=JSON_OBJECT('text','Giá SP-12?') WHERE id=1;
INSERT INTO messenger_messages(conversation_id,author,occurred_at,content,status)
VALUES(1,'agent',UTC_TIMESTAMP(),'{}','accepted'),(2,'agent',UTC_TIMESTAMP(),'{}','accepted');
INSERT INTO knowledge_sources(agent_id,relative_path,version_hash,media_type,status)
VALUES(1,'a',UNHEX(SHA2('A',256)),'text/plain','ready'),(2,'b',UNHEX(SHA2('B',256)),'text/plain','ready');
INSERT INTO messenger_reviews(message_id,revision,reviewer_id,agent_id,agent_revision_id,score,comment,
case_snapshot,approved_by,approved_at,approved_answer,source_id)
VALUES(2,1,2,1,1,10,'','{"sku":"SP-12","question":"Giá SP-12?"}',2,UTC_TIMESTAMP(),'85.000 đồng',1),
      (3,1,2,2,2,10,'','{"sku":"SP-12","question":"Giá SP-12?"}',2,UTC_TIMESTAMP(),'59.000 đồng',2);
