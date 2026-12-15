// ValMatik Browser Sandbox Worker (100% client-side, zero uploads)
// Runs #![forbid(unsafe_code)] valmatik.wasm inside an isolated Web Worker.
'use strict';

const WASM_URL = '/wasm/valmatik.wasm?v=' + __WASM_REVISION__;
const MAX_COMBINED_BYTES = 32 * 1024 * 1024;
let wasmExports = null;
let wasmInitPromise = null;
let wasmLoadMs = 0;
const packCache = new Map();
const textDecoder = new TextDecoder('utf-8');
const textEncoder = new TextEncoder();

async function ensureWasm() {
  if (wasmExports) return wasmExports;
  if (!wasmInitPromise) {
    wasmInitPromise = (async () => {
      const t0 = performance.now();
      const resp = await fetch(WASM_URL, { credentials: 'same-origin' });
      if (!resp.ok) {
        throw new Error('Failed to load valmatik.wasm (HTTP ' + resp.status + ')');
      }
      let instance;
      if (typeof WebAssembly.instantiateStreaming === 'function') {
        try {
          const streamed = await WebAssembly.instantiateStreaming(resp.clone(), {});
          instance = streamed.instance;
        } catch (_streamErr) {
          const buf = await resp.arrayBuffer();
          const mod = await WebAssembly.compile(buf);
          instance = await WebAssembly.instantiate(mod, {});
        }
      } else {
        const buf = await resp.arrayBuffer();
        const mod = await WebAssembly.compile(buf);
        instance = await WebAssembly.instantiate(mod, {});
      }
      const exp = instance.exports;
      if (
        typeof exp.vm_inspect_reserve !== 'function' ||
        typeof exp.vm_inspect_run !== 'function' ||
        typeof exp.vm_inspect_size !== 'function' ||
        !exp.memory
      ) {
        throw new Error('Unexpected WASM module exports.');
      }
      wasmLoadMs = performance.now() - t0;
      wasmExports = exp;
      return exp;
    })().catch((error) => {
      // A failed fetch or compile must not poison future validations in this worker.
      wasmInitPromise = null;
      throw error;
    });
  }
  return wasmInitPromise;
}

async function ensurePack(packId) {
  if (packId === 'preview') return new Uint8Array();
  if (!/^[a-zA-Z0-9_-]+$/.test(packId)) {
    throw new Error('Unknown rule pack: ' + packId);
  }
  if (packCache.has(packId)) {
    return packCache.get(packId);
  }
  const resp = await fetch('/packs/' + packId + '.vmpack', { credentials: 'same-origin' });
  if (!resp.ok) {
    throw new Error('Failed to load rule pack ' + packId + ' (HTTP ' + resp.status + ')');
  }
  const bytes = new Uint8Array(await resp.arrayBuffer());
  packCache.set(packId, bytes);
  return bytes;
}

function runInspection(exportsObj, docBytes, packBytes) {
  const total = docBytes.length + packBytes.length;
  if (total > MAX_COMBINED_BYTES) {
    throw new Error('Combined document and rule pack exceed the 32 MiB browser sandbox limit.');
  }
  const t0 = performance.now();
  const ptr = exportsObj.vm_inspect_reserve(total);
  if (!ptr) {
    throw new Error('WASM allocator rejected input size (' + total + ' bytes).');
  }
  const view = new Uint8Array(exportsObj.memory.buffer, ptr, total);
  view.set(packBytes, 0);
  view.set(docBytes, packBytes.length);

  const outPtr = exportsObj.vm_inspect_run(packBytes.length);
  const outSize = exportsObj.vm_inspect_size();
  const rawJson = textDecoder.decode(new Uint8Array(exportsObj.memory.buffer, outPtr, outSize));
  const elapsedMs = performance.now() - t0;

  const parsed = JSON.parse(rawJson);
  if (parsed && parsed.error) {
    throw new Error(String(parsed.error));
  }
  if (!Array.isArray(parsed) || !parsed[0] || !parsed[0].data) {
    throw new Error('Malformed inspector response from WASM engine.');
  }
  return {
    elapsedMs,
    source: typeof parsed[0].source === 'string' ? parsed[0].source : '',
    data: parsed[0].data,
  };
}

self.addEventListener('message', async (event) => {
  const msg = event.data;
  if (!msg || typeof msg !== 'object') return;

  if (msg.type === 'encode') {
    try {
      const w = await ensureWasm();
      const data = textEncoder.encode(msg.docText);
      const ptr = w.vm_inspect_reserve(data.length);
      if (!ptr) throw Error('VMT input too large');
      new Uint8Array(w.memory.buffer, ptr, data.length).set(data);
      const out = w.vm_encode_vmt();
      if (!out) throw Error('VMT encoding failed');
      self.postMessage({
        type: 'encoded',
        id: msg.id,
        bytes: new Uint8Array(w.memory.buffer, out, w.vm_inspect_size()).slice(),
      });
    } catch (e) {
      self.postMessage({ type: 'error', id: msg.id, message: e.message });
    }
    return;
  }

  if (msg.type === 'simulate') {
    const reqId = msg.id || 0;
    try {
      const exportsObj = await ensureWasm();
      if (typeof exportsObj.vm_simulate_edits !== 'function') {
        throw new Error('WASM module does not support on-demand simulation.');
      }
      const packBytes =
        msg.customPackBytes instanceof Uint8Array && msg.customPackBytes.length > 0
          ? msg.customPackBytes
          : await ensurePack(msg.packId);
      const docBytes =
        msg.docBytes instanceof Uint8Array
          ? msg.docBytes
          : typeof msg.docText === 'string'
            ? textEncoder.encode(msg.docText)
            : null;
      if (!docBytes) throw new Error('Missing document payload.');
      const specText = (Array.isArray(msg.edits) ? msg.edits : [])
        .map((e) => `${e.byteStart}\t${e.byteEnd}\t${String(e.to).replace(/[\t\r\n]/g, '')}`)
        .join('\n');
      const specBytes = textEncoder.encode(specText);
      const total = packBytes.length + docBytes.length + specBytes.length;
      if (total > MAX_COMBINED_BYTES) {
        throw new Error('Combined payload exceeds the 32 MiB browser sandbox limit.');
      }
      const t0 = performance.now();
      const ptr = exportsObj.vm_inspect_reserve(total);
      if (!ptr) throw new Error('WASM allocator rejected input size.');
      const view = new Uint8Array(exportsObj.memory.buffer, ptr, total);
      view.set(packBytes, 0);
      view.set(docBytes, packBytes.length);
      view.set(specBytes, packBytes.length + docBytes.length);
      const outPtr = exportsObj.vm_simulate_edits(packBytes.length, docBytes.length);
      const outSize = exportsObj.vm_inspect_size();
      const rawJson = textDecoder.decode(new Uint8Array(exportsObj.memory.buffer, outPtr, outSize));
      const impact = JSON.parse(rawJson);
      if (impact && impact.error) throw new Error(String(impact.error));
      self.postMessage({
        type: 'simulated',
        id: reqId,
        elapsedMs: performance.now() - t0,
        impact,
      });
    } catch (err) {
      self.postMessage({
        type: 'error',
        id: reqId,
        message: err && err.message ? err.message : String(err),
      });
    }
    return;
  }

  if (msg.type === 'validate') {
    const reqId = msg.id || 0;
    try {
      const exportsObj = await ensureWasm();
      let packBytes;
      if (msg.customPackBytes instanceof Uint8Array && msg.customPackBytes.length > 0) {
        packBytes = msg.customPackBytes;
      } else {
        packBytes = await ensurePack(msg.packId);
      }
      let docBytes;
      if (msg.docBytes instanceof Uint8Array) {
        docBytes = msg.docBytes;
      } else if (typeof msg.docText === 'string') {
        docBytes = textEncoder.encode(msg.docText);
      } else {
        throw new Error('Missing document payload.');
      }

      const result = runInspection(exportsObj, docBytes, packBytes);
      if (msg.format && !result.data.sourceKind.startsWith(msg.format)) throw Error('Unexpected file format');
      self.postMessage({
        type: 'result',
        id: reqId,
        elapsedMs: result.elapsedMs,
        wasmLoadMs,
        packSizeBytes: packBytes.length,
        docSizeBytes: docBytes.length,
        source: result.source,
        data: result.data,
      });
    } catch (err) {
      self.postMessage({
        type: 'error',
        id: reqId,
        message: err && err.message ? err.message : String(err),
      });
    }
  }
});
