import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {resolveInsertionAnchor,synthesizeXmlSnippet} from '../../crates/valmatik/src/xray_guide.mjs';
const registry=JSON.parse(readFileSync(new URL('../../crates/valmatik/src/bt_registry.json',import.meta.url)));
const source='<CrossIndustryInvoice xmlns:qualified="urn:un:unece:uncefact:data:standard:QualifiedDataType:100" xmlns:plain="urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100"/>';
const view={meta:{syntax:'cii'},btByCode:new Map(registry.terms.map(x=>[x.bt,x])),containers:new Map()};
const snippet=id=>synthesizeXmlSnippet(resolveInsertionAnchor(id,view,source,registry),view,registry);
test('D16B date namespaces and exclusive alternatives',()=>{
  assert.match(snippet('BT-26'),/<qualified:DateTimeString/);
  assert.match(snippet('BT-2'),/<plain:DateTimeString/);
  const path='/CrossIndustryInvoice/ExchangedDocument/IssueDateTime';
  view.containers.set(path,[{name:'IssueDateTime',line:1,path,children:[{name:'DateTime',line:1}]}]);
  assert.equal(snippet('BT-2'),'');
});
