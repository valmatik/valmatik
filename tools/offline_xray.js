// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
function bytes(x) {
  return Uint8Array.from(atob(x), (c) => c.charCodeAt(0));
}
const runtime = new WebAssembly.Instance(new WebAssembly.Module(bytes('__MODULE__'))).exports;
let pack = bytes('__PACK__'),
  input = bytes('__EXAMPLE__');
function engine(documentBytes, rulePack) {
  const ptr = runtime.vm_inspect_reserve(documentBytes.length + rulePack.length);
  if (!ptr) throw Error('Combined document and rule pack exceed the 32 MiB browser limit.');
  const view = new Uint8Array(runtime.memory.buffer, ptr, documentBytes.length + rulePack.length);
  view.set(rulePack);
  view.set(documentBytes, rulePack.length);
  const out = runtime.vm_inspect_run(rulePack.length);
  const response = JSON.parse(
    new TextDecoder().decode(new Uint8Array(runtime.memory.buffer, out, runtime.vm_inspect_size())),
  );
  if (response.error) throw Error(response.error);
  return response;
}
const bar = document.querySelector('.bar');
let request = 0;
function picker(label, ext, onload) {
  const btn = document.createElement('button');
  btn.textContent = label;
  const file = document.createElement('input');
  file.type = 'file';
  file.accept = ext;
  file.hidden = true;
  btn.onclick = () => file.click();
  file.onchange = async () => {
    try {
      const f = file.files[0];
      if (!f) return;
      const id = ++request;
      for (const key of ['source', 'paper', 'cards', 'msg', 'hint', 'calc', 'pos', 'title', 'type', 'note'])
        $(key).replaceChildren();
      $('state').textContent = t('validating');
      $('state').className = 'pill';
      $('language').disabled = true;
      try {
        if (!f.size || f.size > 32 * 1024 * 1024) throw Error(t('invalidFile'));
        const data = new Uint8Array(await f.arrayBuffer());
        if (id === request) {
          onload(data, f.name);
          $('language').disabled = false;
        }
      } catch (err) {
        if (id === request) $('state').textContent = t('load_error') + ' · ' + err.message;
      }
    } catch (err) {
      alert(err.message);
    } finally {
      file.value = '';
    }
  };
  bar.lastElementChild.prepend(btn, file);
}
function update(src, rules) {
  const checked = engine(src, rules);
  states.splice(0, states.length, ...checked);
  stage = 0;
  input = src;
  pack = rules;
  show();
}
picker(t('open'), '.xml,.json,.pdf,.vmt', (data) => update(data, pack));
picker(t('pack'), '.vmpack', (data, name) => {
  update(input, data);
  $('packname').textContent = name;
});
const nameplate = el(document.querySelector('header'), 'small', 'Sample rule · BR-CO-10');
nameplate.id = 'packname';
$('fix').onclick = () => {
  if (stage) {
    stage = 0;
    show();
    return;
  }
  try {
    const rerun = engine(new TextEncoder().encode(states[1].source), pack);
    if (!rerun[0].data.report.isValid) throw Error('Re-validation check failed.');
    states[1] = rerun[0];
    stage = 1;
    show();
    $('note').textContent = 'Repaired copy re-validated in browser via WebAssembly.';
  } catch (e) {
    alert(e.message);
  }
};
update(input, pack);
