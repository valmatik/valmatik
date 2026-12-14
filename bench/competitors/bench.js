// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
const fs=require("fs"), S=require("saxon-js"), platform=S.getPlatform();
const src=Array.from({length:100},(_,i)=>fs.readFileSync("xml/"+String(i).padStart(3,'0')+".xml"));
const styles=["CEN","PEPPOL"].map(x=>JSON.parse(fs.readFileSync(x+".sef.json","utf-8")));
function validate(buf) {
 const doc=platform.parseXmlFromString(buf.toString("utf-8"));
 return styles.map(stylesheetInternal=>S.transform({stylesheetInternal,sourceNode:doc,destination:"document"},"sync").principalResult);
}
const rows=[];
for(let i=0;i<100;i++){
 const errors=new Set(),warnings=new Set();
 for(let r of validate(src[i])){
   for(let n of S.XPath.evaluate("//*[local-name()='failed-assert' or local-name()='successful-report']",r,{resultForm:'array'})){
     (["warning","info"].includes(n.getAttribute('flag')) ? warnings : errors).add(n.getAttribute('id') || "(anonymous)");
   }
 }
 rows.push([i,errors.size?"FAIL":"PASS",[...errors].sort().join(" | "),[...warnings].sort().join(" | ")].join("\t"));
}
fs.writeFileSync("js.tsv",rows.join("\n")+"\n");
const times=[];let used=0;
const begin=process.hrtime.bigint();
for(let j=0;j<Number(process.argv[2]);j++){
 for(let x of src){
  const t=process.hrtime.bigint();let res=validate(x);used+=res.length;times.push(Number(process.hrtime.bigint()-t));
 }
}
const elapsed=Number(process.hrtime.bigint()-begin)/1e9;
times.sort((a,b)=>a-b);
console.log([1276,...[.5,.95,.99].map(p=>times[Math.ceil(p*times.length)-1]),(times.length/elapsed).toFixed(2),used,process.resourceUsage().maxRSS].join(","));
