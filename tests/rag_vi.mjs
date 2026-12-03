// Run once per configuration in a fresh Node process. Both use the same corpus and scorer.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import path from "node:path";
import { pathToFileURL } from "node:url";

const [method, modelDir, transformersModule] = process.argv.slice(2);
assert(["keyword", "embedding", "gguf"].includes(method));
async function fixture(name) {
  const text = await readFile(new URL("./fixtures/rag_vi/" + name + ".json", import.meta.url), "utf8");
  return JSON.parse(text.replace(/^\uFEFF/, ""));
}
const sources = await fixture("sources");
const dev = await fixture("dev");
const holdout = await fixture("holdout");
const words = s => new Set(s.toLowerCase().normalize("NFD").replace(/\p{M}/gu, "").replaceAll("đ","d").match(/[\p{L}\p{N}-]+/gu) || []);
let encode = async text => words(text);
let similarity = (a,b) => [...a].filter(w => b.has(w)).length / Math.sqrt(a.size*b.size);
if (method === "embedding") {
  const {env,pipeline} = await import(pathToFileURL(path.resolve(transformersModule)).href);
  env.allowRemoteModels=false;
  const extractor = await pipeline("feature-extraction", path.resolve(modelDir), {device:"cpu",dtype:"q8",local_files_only:true});
  encode = async (text,role) => (await extractor(role + ": " + text,{pooling:"mean",normalize:true})).data;
  similarity = (a,b) => a.reduce((sum,v,i) => sum+v*b[i],0);
}
if (method === "gguf") {
  const address = process.env.AUTOMARKETING_EMBED_ADDR;
  assert(/^127\.0\.0\.1:\d+$/.test(address));
  encode = async (text, role) => {
    const res = await fetch("http://"+address+"/v1/embeddings", {
      method:"POST", headers:{"Content-Type":"application/json"}, redirect:"error",
      body:JSON.stringify({model:"multilingual-e5-small",input:[role+": "+text],encoding_format:"float"})
    });
    assert(res.ok);
    return (await res.json()).data[0].embedding;
  };
  similarity = (a,b) => a.reduce((sum,v,i) => sum+v*b[i],0)/(Math.hypot(...a)*Math.hypot(...b));
}
const index = new Map();
for (const s of sources.filter(s => s.active)) {
  index.set(s.id,await encode([s.sku,s.document,s.answer].join(" "),"passage"));
}
async function rank(q) {
  const start=performance.now();
  const vector=await encode(q.question,"query");
  const hits=sources.filter(s => s.page===q.page && s.agent==="agent-"+q.page && s.active)
    .map(s => ({s,score:similarity(vector,index.get(s.id))})).sort((a,b)=>b.score-a.score);
  if(method==="gguf") {
    const tokens = q.question.toUpperCase().match(/[\p{L}\p{N}-]+/gu) || [];
    const exact = hits.filter(h => tokens.includes(h.s.sku.toUpperCase()));
    if(exact.length) hits.splice(0,hits.length,...exact);
  }
  return {q,hits,ms:performance.now()-start};
}
const predict = (r,t) => r.hits[0]?.score >= t ? r.hits[0].s : null;
const training=[];
for (const q of dev) training.push(await rank(q));
// Choose the strictest threshold among those with best development accuracy.
const candidates=[Infinity,...training.map(r=>r.hits[0].score)].sort((a,b)=>b-a);
let threshold=candidates[0], best=-1;
for (const t of candidates) {
  const correct=training.filter(r=>(predict(r,t)?.id ?? null)===r.q.gold).length;
  if(correct>best){best=correct;threshold=t;}
}
const cases=[],times=[];
for(let repeat=0;repeat<5;repeat++){
  for(const q of holdout){
    const r=await rank(q);
    times.push(r.ms);
    const pick=predict(r,threshold);
    assert(r.hits.every(({s})=>s.page===q.page && s.agent==="agent-"+q.page && s.active));
    assert(!pick?.answer.includes("PRIVATE-CANARY"));
    if(!repeat)cases.push({id:q.id,gold:q.gold,expectedAnswer:q.expectedAnswer,picked:pick?.id??null,answer:pick?.answer??null,top:r.hits.slice(0,2).map(h=>h.s.id)});
  }
}
const positive=cases.filter(c=>c.gold);
const negative=cases.filter(c=>!c.gold);
console.log(JSON.stringify({method,model:method==="embedding"?path.basename(modelDir):method==="gguf"?"multilingual-e5-small":null,threshold,
  correct:cases.filter(c=>c.gold===c.picked && c.answer===c.expectedAnswer).length,total:cases.length,
  top2:positive.filter(c=>c.top.includes(c.gold)).length,answerable:positive.length,
  correctHandoffs:negative.filter(c=>!c.picked).length,needsHandoff:negative.length,
  p95ms:times.sort((a,b)=>a-b)[Math.ceil(times.length*.95)-1],peakMiB:process.resourceUsage().maxRSS/1024,cases},null,2));
