// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
'use strict';
const api=require('vscode'),cp=require('node:child_process');
const pos=p=>new api.Position(p.line,p.character);
const range=r=>new api.Range(pos(r.start),pos(r.end));
function activate(ctx){
 const cfg=api.workspace.getConfiguration('valmatik');
 const flags=['lsp',...cfg.get('schematron',[]).flatMap(x=>['--sch',x]),...cfg.get('xsd',[]).flatMap(x=>['--xsd',x])];
 const child=cp.spawn(cfg.get('executable','valmatik'),flags,{cwd:api.workspace.workspaceFolders?.[0]?.uri.fsPath,shell:false});
 const output=api.window.createOutputChannel('ValMatik');
 const diagnostics=api.languages.createDiagnosticCollection('ValMatik');
 const pending=new Map();let id=0,buf=Buffer.alloc(0);
 const fail=e=>{output.appendLine(String(e));for(const waiter of pending.values())waiter.reject(e);pending.clear();diagnostics.clear()};
 child.on('error',fail);child.stdin.on('error',fail);child.on('exit',n=>fail(new Error('Engine stopped ('+n+')')));
 child.stderr.on('data',b=>output.append(b.toString()));
 const send=(method,params,rid)=>{const msg=Buffer.from(JSON.stringify({jsonrpc:'2.0',id:rid,method,params}));child.stdin.write('Content-Length: '+msg.length+'\r\n\r\n');child.stdin.write(msg)};
 const ask=(name,params)=>new Promise((resolve,reject)=>{const key=++id;pending.set(key,{resolve,reject});send(name,params,key)});
 const active=d=>d.languageId==='xml'&&d.uri.scheme==='file';
 const ref=d=>({uri:d.uri.toString(),version:d.version});
 function receive(msg){
   if(pending.has(msg.id)){let p=pending.get(msg.id);pending.delete(msg.id);if(msg.error)p.reject(new Error(msg.error.message));else p.resolve(msg.result);return}
   if(msg.method!=='textDocument/publishDiagnostics')return;
   const {uri,version,diagnostics:items}=msg.params;
   const doc=api.workspace.textDocuments.find(d=>d.uri.toString()===uri);
   if(!doc||version!==undefined&&version!==doc.version)return;
   diagnostics.set(doc.uri,items.map(x=>{
     const d=new api.Diagnostic(range(x.range),x.message,x.severity-1);d.source=x.source;d.code=x.code;
     d.relatedInformation=x.relatedInformation.map(r=>new api.DiagnosticRelatedInformation(new api.Location(api.Uri.parse(r.location.uri),range(r.location.range)),r.message));
     return d;
   }));
 }
 child.stdout.on('data',b=>{buf=Buffer.concat([buf,b]);while(true){
   const idx=buf.indexOf('\r\n\r\n');if(idx<0)return;
   const length=Number(/Content-Length:\s*(\d+)/i.exec(buf.toString('ascii',0,idx))?.[1]);
   if(!Number.isSafeInteger(length)){fail('Invalid server response');child.kill();return}
   if(buf.length<idx+4+length)return;
   receive(JSON.parse(buf.toString('utf8',idx+4,idx+4+length)));buf=buf.subarray(idx+4+length)
 }});
 ctx.subscriptions.push(output,diagnostics,{dispose:()=>child.kill()});
 const open=d=>{if(active(d))send('textDocument/didOpen',{textDocument:{...ref(d),languageId:'xml',text:d.getText()}})};
 const selector={language:'xml',scheme:'file'};
 return ask('initialize',{processId:process.pid,capabilities:{}}).then(()=>{
   send('initialized',{});api.workspace.textDocuments.forEach(open);
   ctx.subscriptions.push(api.workspace.onDidOpenTextDocument(open),
    api.workspace.onDidCloseTextDocument(d=>{if(active(d)){send('textDocument/didClose',{textDocument:ref(d)});diagnostics.delete(d.uri)}}),
    api.workspace.onDidChangeTextDocument(e=>{if(active(e.document)&&e.contentChanges.length){
      let changes=e.contentChanges.length===1?e.contentChanges.map(c=>({text:c.text,range:{start:c.range.start,end:c.range.end}})):[{text:e.document.getText()}];
      send('textDocument/didChange',{textDocument:ref(e.document),contentChanges:changes})
    }}),
    api.languages.registerHoverProvider(selector,{async provideHover(d,position){const r=await ask('textDocument/hover',{textDocument:ref(d),position});if(r)return new api.Hover(new api.MarkdownString().appendText(r.contents.value),range(r.range))}}),
    api.languages.registerCodeActionsProvider(selector,{async provideCodeActions(d,r){const list=await ask('textDocument/codeAction',{textDocument:ref(d),range:{start:r.start,end:r.end},context:{diagnostics:[]}});return list.flatMap(x=>{
      const change=x.edit.documentChanges[0];if(change.textDocument.version!==d.version||!r.intersection(range(change.edits[0].range)))return [];
      const a=new api.CodeAction(x.title,api.CodeActionKind.QuickFix);a.edit=new api.WorkspaceEdit();for(const part of change.edits)a.edit.replace(d.uri,range(part.range),part.newText);return [a]
    })}})
   )
 }).catch(e=>api.window.showErrorMessage('ValMatik: '+e.message));
}
module.exports={activate};
