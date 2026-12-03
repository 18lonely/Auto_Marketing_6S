import assert from "node:assert/strict";
import {spawn} from "node:child_process";
import {once} from "node:events";
import {createInterface} from "node:readline";
import {createHmac} from "node:crypto";
import {readFile} from "node:fs/promises";

const [binary, log] = process.argv.slice(2);
const command = JSON.parse((await readFile(log,"utf8")).trim());
const secret = "local-callback-fixture";
const child = spawn(binary, [], {env:{...process.env, AUTOMARKETING_WEB_PORT:"0",
  AUTOMARKETING_META_APP_SECRET:secret,AUTOMARKETING_META_APP_ID:"123",
  AUTOMARKETING_META_VERIFY_TOKEN:"fixture-token"},windowsHide:true,stdio:["ignore","pipe","inherit"]});
const stopped=once(child,"exit");
const lines=createInterface({input:child.stdout});
const timeout=setTimeout(()=>child.kill(),20000);
try{
  const first=await lines[Symbol.asyncIterator]().next();
  const address=/^Listening on (127\.0\.0\.1:\d+)$/.exec(first.value)?.[1];
  assert(address);
  const url="http://"+address+"/webhooks/meta";
  for(const [token,status] of [["wrong",403],["fixture-token",200]]){
    const res=await fetch(url+"?hub.mode=subscribe&hub.challenge=4123&hub.verify_token="+token);
    assert.equal(res.status,status);
    if(res.ok)assert.equal(await res.text(),"4123");
  }
  const post=async(event,valid=true)=>{
    const body=JSON.stringify({object:"page",entry:[{id:command.page,messaging:[event]}]});
    const signature=createHmac("sha256",valid?secret:"wrong").update(body).digest("hex");
    const res=await fetch(url,{method:"POST",headers:{"x-hub-signature-256":"sha256="+signature},body});
    assert.equal(res.status,valid?200:403);
  };
  const echo={sender:{id:command.page},recipient:{id:Buffer.from(command.psid).toString()},
    message:{mid:"receipt-after-restart",is_echo:true,text:command.text,app_id:123,metadata:"automarketing:"+command.message_id}};
  echo.timestamp=1700000000100;
  const peer={sender:echo.recipient,recipient:echo.sender};
  const delivery={...peer,delivery:{mids:[echo.message.mid,"absent-mid"]}};
  const read={...peer,read:{watermark:echo.timestamp}};
  await post(read,false);
  await post({...peer,read:{watermark:echo.timestamp-1}});
  await post({...delivery,sender:{id:"different-recipient"}});
  await post(delivery);
  await post(delivery);
  await post(read);
  await post(read);
  await post(echo,false);
  await post({...echo,message:{...echo.message,mid:"alien-mid",app_id:124}});
  await post({...echo,recipient:{id:"different-recipient"},message:{...echo.message,mid:"alien-recipient"}});
  await post({...echo,message:{...echo.message,mid:"alien-text",text:"different text"}});
  const {timestamp,...legacyEcho}=echo;
  await post(legacyEcho);
  await post(echo);
  await post(echo);
  const incoming={sender:{id:"new-recipient"},recipient:{id:command.page},timestamp:Date.now(),message:{mid:"inbound-duplicate",text:"Xin chào"}};
  await post(incoming);
  await post(incoming);
}finally{
  clearTimeout(timeout);lines.close();child.kill();await stopped;
}
