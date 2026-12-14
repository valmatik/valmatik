// ============================================================================
// ValMatik v1.0.0 Community Edition - Created & Architected by Can Matik (2025-2026)
// High-Throughput In-Process Node.js N-API v8 Driver (Zero `child_process`)
// ============================================================================
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const __dirname = dirname(fileURLToPath(import.meta.url));

/**
 * In-process V8 Buffer -> Rust SIMD/Decimal validator via native Node-API (`valmatik.node`).
 * Eliminates per-request `execFile` process spawning.
 */
export class ValMatik {
  constructor(label = 'ValMatik v1.0.0 (by Can Matik)', addonPath = join(__dirname, 'valmatik.node')) {
    this._addon = require(addonPath);
    this._handle = this._addon.createPipeline(label);
    this.author = this._addon.author;
    this.version = this._addon.version;
  }

  addSch(filePath, sourceLabel = 'Schematron', layerKey = 'rules') {
    this._addon.addSch(this._handle, filePath, sourceLabel, layerKey);
    return this;
  }

  addXsd(filePath, sourceLabel = 'W3C XSD 1.0') {
    this._addon.addXsd(this._handle, filePath, sourceLabel);
    return this;
  }

  /**
   * Validates a Node.js `Buffer` (or UTF-8 string) in-process.
   * Supports raw `.xml`, `.json`, `.vmt`, and hybrid Factur-X/ZUGFeRD `.pdf` buffers.
   */
  validate(bufferOrString) {
    const rawJson = this._addon.validateBuffer(this._handle, bufferOrString);
    return JSON.parse(rawJson);
  }
}
