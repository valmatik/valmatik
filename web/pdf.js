import { getDocument, GlobalWorkerOptions } from 'pdfjs-dist';
GlobalWorkerOptions.workerSrc = '/assets/pdf.worker.min.mjs';
export async function showPDF(file, panel, active, t, meta) {
  const job = getDocument({
    data: file.bytes.slice(),
    useWasm: false,
    enableXfa: false,
    maxImageSize: 16000000,
  });
  const pdf = await job.promise;
  try {
    const { metadata } = await pdf.getMetadata();
    const xmp = Object.fromEntries(metadata || []);
    const value = (key) => Object.entries(xmp).find(([k]) => k.toLowerCase().endsWith(':' + key))?.[1] || '';
    const level = value('conformancelevel') || file.envelope?.profile || meta.profileVersion;
    const part = value('part') || file.envelope?.part || '',
      conformance = value('conformance') || file.envelope?.conformance || '';
    meta.visualMismatch = null;
    meta.xmpProfile = level;
    if (!active()) return;
    const description = document.createElement('p');
    description.textContent =
      'XMP · ' + level + ' · PDF/A ' + (part + conformance || '—') + ' · PDF/A-3B · ' + t('unknown');
    panel.replaceChildren(description);
    if (file.envelope) {
      const checks = document.createElement('p');
      checks.textContent =
        'OutputIntent · ' +
        t(file.envelope.outputIntent ? 'valid' : 'invalid') +
        ' · AFRelationship · ' +
        (file.envelope.relationship || '—') +
        ' · ' +
        file.envelope.file;
      panel.append(checks);
    }
    if (file.modified) panel.append(t('modified') + ' · XML');
    for (let n = 1; n <= Math.min(50, pdf.numPages) && active(); n++) {
      const page = await pdf.getPage(n);
      if (!active()) break;
      const canvas = document.createElement('canvas');
      const size = page.getViewport({ scale: 1 });
      const view = page.getViewport({ scale: Math.min(1000 / size.width, 1500 / size.height) });
      canvas.width = view.width;
      canvas.height = view.height;
      canvas.setAttribute('aria-label', 'PDF ' + n + ' / ' + pdf.numPages);
      canvas.setAttribute('role', 'img');
      panel.append(canvas);
      await page.render({ canvasContext: canvas.getContext('2d'), viewport: view }).promise;
      page.cleanup();
    }
    if (active() && pdf.numPages > 50) panel.append('50 / ' + pdf.numPages);
  } finally {
    await job.destroy();
  }
}
