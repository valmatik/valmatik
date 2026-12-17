import { chromium } from 'playwright';
import { execFileSync } from 'node:child_process';
import { previewServer } from '../preview.js';
import { pathToFileURL } from 'node:url';
import { readFileSync, existsSync } from 'node:fs';
import { resolve } from 'node:path';
import assert from 'node:assert/strict';
const dir = resolve(process.env.SITE_DIR || '../../valmatik-site');
const cli = process.platform === 'win32' ? 'target/debug/valmatik.exe' : 'target/debug/valmatik';
const invoke = (bin, args) => execFileSync(bin, args, { cwd: '..', stdio: 'inherit' });
invoke('cargo', ['build', '--locked', '--bin', 'valmatik']);
invoke(cli, [
  'xray',
  'examples/xray/invoice.xml',
  '--sch',
  'examples/xray/total.sch',
  '-o',
  'target/inspection.html',
]);
invoke(cli, ['transcode', 'examples/xray/invoice.xml', '-o', 'target/sample.vmt']);
invoke(process.platform === 'win32' ? 'python' : 'python3', [
  'tools/offline_xray.py',
  resolve(dir, 'wasm/valmatik.wasm'),
  resolve(dir, 'packs/xray-demo.vmpack'),
  'examples/xray/invoice.xml',
  'target/standalone.html',
]);
const server = previewServer(dir);
await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
const url = 'http://127.0.0.1:' + server.address().port;
const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH || undefined });
const p = await browser.newPage({ viewport: { width: 1440, height: 980 }, locale: 'en-US' });
const errors = [];
p.on('pageerror', (e) => {
  errors.push(e.message);
  console.log(e.stack);
});
p.on('console', (e) => {
  if (e.type() === 'error') console.log('console', e.text().slice(0, 400));
});
p.on('request', (r) => {
  if (!['GET', 'HEAD'].includes(r.method()) || (/^https?:/.test(r.url()) && !r.url().startsWith(url)))
    errors.push(r.url());
});
p.setDefaultTimeout(5000);
const loc = (s) => p.locator(s),
  txt = (s) => loc(s).textContent();
const phase = async (name) => loc('#pg-status[data-state="' + name + '"]').waitFor();
const upload = async (name, buffer) =>
  loc('#pg-file-input').setInputFiles({
    name,
    buffer: Buffer.from(buffer),
    mimeType: 'application/octet-stream',
  });
const note = () => txt('#pg-editor-focus-note');
const edit = async (s) => {
  await loc('.cm-content').focus();
  await p.keyboard.press('Control+a');
  await p.keyboard.press('Backspace');
  if (s) await p.keyboard.insertText(s);
};
async function audit(selector) {
  if (!(await p.evaluate(() => !!window.axe)))
    await p.evaluate(readFileSync('node_modules/axe-core/axe.min.js', 'utf8'));
  const findings = await p.evaluate(
    async (sel) =>
      (await axe.run(document.querySelector(sel))).violations
        .filter((v) => ['critical', 'serious'].includes(v.impact))
        .map((v) => [v.id, v.nodes.slice(0, 4).map((n) => [n.target, n.failureSummary])]),
    selector,
  );
  console.log('axe', selector, JSON.stringify(findings));
  if (findings.length) errors.push(...findings);
}
try {
  if (existsSync(resolve(dir, 'assets/intro.js'))) {
    // First visit to "/" plays the intro once, persists localStorage, and never replays on new tabs or reloads.
    const firstCtx = await browser.newContext({ reducedMotion: 'no-preference' });
    const firstVisit = await firstCtx.newPage();
    // Keep the fast path inside its start budget even on a busy hosted runner.
    // Use a fresh, unmodified context for the real paint measurement below.
    const startTime = Date.now();
    await firstVisit.clock.install({ time: new Date(startTime) });
    await firstVisit.clock.pauseAt(new Date(startTime + 300));
    await firstVisit.goto(url + '/', { waitUntil: 'domcontentloaded' });
    await firstVisit.locator('.vm-intro-mark').waitFor();
    await firstVisit.locator('html.vm-intro-pending').waitFor();
    assert.equal(await firstVisit.evaluate(() => localStorage.getItem('valmatik-intro-seen')), '1');
    assert.equal(await firstVisit.locator('#vm-intro').evaluate((el) => el.hidden), false);
    await firstVisit.keyboard.press('Escape');
    await firstVisit.locator('#vm-intro').waitFor({ state: 'hidden' });
    await firstVisit.locator('#pg-drop').waitFor({ state: 'visible' });

    const secondTab = await firstCtx.newPage();
    await secondTab.goto(url + '/');
    await secondTab.locator('#pg-drop').waitFor({ state: 'visible' });
    await secondTab.locator('#pg-launch').waitFor({ state: 'visible' });
    assert.equal(await secondTab.locator('html.vm-intro-pending').count(), 0);
    assert.equal(await secondTab.locator('html.vm-intro-loading').count(), 0);
    assert.equal(await secondTab.locator('#vm-intro').isVisible(), false);
    await firstCtx.close();

    // A late module must leave the page usable without consuming the first play.
    const late = await browser.newPage({ reducedMotion: 'no-preference' });
    const lateStart = Date.now();
    await late.clock.install({ time: new Date(lateStart) });
    await late.clock.pauseAt(new Date(lateStart + 300));
    await late.route('**/assets/intro.js*', async (route) => {
      await late.clock.runFor(900);
      await route.continue();
    });
    const loaded = late.waitForResponse(response => response.url().includes('/assets/intro.js'));
    await late.goto(url + '/');
    await loaded;
    await late.locator('html.vm-intro-loading').waitFor({ state: 'detached' });
    assert.equal(await late.locator('#vm-intro').isVisible(), false);
    assert.equal(await late.evaluate(() => localStorage.getItem('valmatik-intro-seen')), null);
    await late.close();

    // Observe the uninterrupted cold load. Input would end LCP observation early.
    const cold = await browser.newPage({ reducedMotion: 'no-preference', viewport: { width: 390, height: 844 } });
    await cold.addInitScript(() => {
      new PerformanceObserver((list) => {
        window.lastPaint = list.getEntries().at(-1).startTime;
      }).observe({ type: 'largest-contentful-paint', buffered: true });
    });
    await cold.goto(url + '/');
    await cold.waitForFunction(() => !document.querySelector('.vm-intro-pending, .vm-intro-loading'));
    await cold.locator('.vm-intro-grid h1').waitFor({ state: 'visible' });
    const visibleAt = await cold.evaluate(() => performance.now());
    await cold.waitForFunction(() => performance.now() >= 2600 && window.lastPaint > 0);
    const paint = await cold.evaluate(() => window.lastPaint);
    console.log('Cold mobile LCP (ms)', paint, 'uncovered by (ms)', visibleAt);
    assert.ok(paint < 2500 && visibleAt < 2500);
    await cold.close();

    const restricted = await browser.newPage({ reducedMotion: 'no-preference' });
    restricted.on('pageerror', (e) => errors.push(e.message));
    await restricted.addInitScript(() => {
      Object.defineProperty(window, 'localStorage', { get() { throw new DOMException('Blocked', 'SecurityError'); } });
    });
    await restricted.goto(url + '/');
    assert.equal(await restricted.locator('#vm-intro').isVisible(), false);
    await restricted.goto(url + '/?intro=1');
    await restricted.getByRole('button', { name: 'Skip intro' }).click();
    await restricted.reload();
    assert.equal(await restricted.url(), url + '/');
    assert.equal(await restricted.locator('#vm-intro').isVisible(), false);
    await restricted.close();

    // Deep links and reduced-motion visitors never trigger the automatic first-visit splash.
    const deep = await browser.newPage({ reducedMotion: 'no-preference' });
    await deep.goto(url + '/#benchmarks');
    await deep.locator('#pg-drop').waitFor({ state: 'visible' });
    assert.equal(await deep.locator('html.vm-intro-pending').count(), 0);
    assert.equal(await deep.locator('#vm-intro').isVisible(), false);
    await deep.goto(url + '/#quickstart');
    const cargo = deep.getByRole('tab', { name: 'Cargo', exact: true });
    await cargo.focus();
    for (const [key, command] of [['ArrowRight', 'cargo binstall'], ['ArrowRight', 'brew install'],
      ['End', 'valmatik/validate-action@v1'], ['Home', 'cargo install']]) {
      await deep.keyboard.press(key);
      const panel = deep.locator('#quickstart [role=tabpanel]:visible');
      assert.equal(await panel.count(), 1);
      assert.ok((await panel.innerText()).includes(command));
      assert.equal(await panel.locator('button').getAttribute('data-copy'), await panel.locator('code').textContent());
    }
    await deep.close();

    const reduced = await browser.newPage({ reducedMotion: 'reduce' });
    await reduced.goto(url + '/');
    await reduced.locator('#pg-drop').waitFor({ state: 'visible' });
    assert.equal(await reduced.locator('html.vm-intro-pending').count(), 0);
    assert.equal(await reduced.locator('#vm-intro').isVisible(), false);
    await reduced.close();

    // Opt-in intro replay works cleanly via /?intro=1 and /#intro, and strips the trigger URL on dismiss.
    const intro = await browser.newPage({ reducedMotion: 'no-preference' });
    await intro.goto(url + '/?intro=1');
    await intro.locator('.vm-intro-mark').waitFor();
    await intro.locator('html.vm-intro-pending').waitFor();
    await intro.getByRole('button',{name:'Skip intro'}).click();
    await intro.locator('#vm-intro').waitFor({ state: 'hidden' });
    assert.equal(await intro.evaluate(() => location.href), url + '/');
    assert.equal(await intro.evaluate(() => localStorage.getItem('valmatik-intro-seen')), '1');
    await intro.reload();
    assert.equal(await intro.locator('.vm-intro-pending, .vm-intro-loading').count(), 0);
    assert.equal(await intro.locator('#vm-intro').evaluate((el) => el.hidden), true);
    await intro.goto('about:blank');
    await intro.goto(url + '/#intro');
    await intro.locator('html.vm-intro-pending').waitFor();
    await intro.keyboard.press('Tab');
    assert.equal(await intro.locator('.vm-intro-pending').count(), 0);
    assert.equal(await intro.locator('.skip-link:focus').count(), 1);
    assert.equal(await intro.evaluate(() => location.href), url + '/');
    await intro.goto(url + '/?intro=1');
    await intro.locator('html.vm-intro-pending').waitFor();
    await intro.keyboard.press('Escape');
    await intro.locator('#vm-intro').waitFor({ state: 'hidden' });
    assert.equal(await intro.evaluate(() => location.href), url + '/');
    await intro.close();

    // Exercise uninterrupted opt-in intro playback in both themes without waiting for wall-clock time.
    for (const theme of ['dark', 'light']) {
      const page = await browser.newPage({
        reducedMotion: 'no-preference',
        viewport: theme === 'dark' ? { width: 390, height: 844 } : { width: 1440, height: 900 },
      });
      await page.addInitScript((name) => localStorage.setItem('valmatik-theme', name), theme);
      const epoch = Date.now();
      await page.clock.install({ time: new Date(epoch) });
      await page.clock.pauseAt(new Date(epoch + 1000));
      await page.goto(url + '/?intro=1');
      const mark = page.locator('.vm-intro-mark');
      await mark.waitFor({ state: 'attached', timeout: 3000 });
      for (const [delta, m, check] of [
        [500, 'hidden', 'hidden'],
        [1000, 'drawing', 'hidden'],
        [750, 'done', 'hidden'],
        [550, 'done', 'drawing'],
        [800, 'done', 'done'],
      ]) {
        await page.clock.runFor(delta);
        const parts = await mark.evaluate((logo) =>
          ['.brand-m', '.brand-v'].map((selector) => {
            const part = logo.querySelector(selector);
            const original = document.querySelector('#brand-logo ' + selector);
            if (getComputedStyle(part).fill !== getComputedStyle(original).fill) return 'recolored';
            if (getComputedStyle(part).visibility === 'hidden') return 'hidden';
            return part.hasAttribute('mask') ? 'drawing' : 'done';
          }),
        );
        assert.deepEqual(parts, [m, check], theme);
      }
      // Verify the outgoing canvas splits into both Valid (emerald/mint) and Invalid (crimson) branches.
      const splitColors = await page.locator('#vm-intro-canvas').evaluate((canvas) => {
        const ctx = canvas.getContext('2d');
        const { width, height } = canvas;
        const leftData = ctx.getImageData(0, 0, Math.floor(width * 0.45), height).data;
        let validPixels = 0;
        let invalidPixels = 0;
        for (let i = 0; i < leftData.length; i += 4) {
          const a = leftData[i + 3];
          if (a < 25) continue;
          const r = leftData[i], g = leftData[i + 1], b = leftData[i + 2];
          if (g > r + 25 && g > b) validPixels++;
          if (r > g + 30 && r > b) invalidPixels++;
        }
        return { validPixels, invalidPixels };
      });
      assert.ok(splitColors.validPixels > 100, `${theme} intro missing valid emerald output (${splitColors.validPixels})`);
      assert.ok(splitColors.invalidPixels > 80, `${theme} intro missing invalid crimson output (${splitColors.invalidPixels})`);
      await page.clock.runFor(1650);
      assert.equal(await page.locator('#vm-intro').count(), 0);
      assert.equal(await page.evaluate(() => location.href), url + '/');
      await page.close();
    }
  }
  // Exercise both forms without sending data to a live service.
  const forms = await browser.newPage({ reducedMotion: 'reduce' });
  forms.setDefaultTimeout(7000);
  const submissions = [];
  await forms.route('**/api/**', async (route) => {
    const request = route.request();
    submissions.push([new URL(request.url()).pathname, request.postDataJSON()]);
    if (submissions.length % 2) {
      await route.fulfill({ status: 429, contentType: 'text/plain', body: 'Rate limited' });
    } else {
      await route.fulfill({ json: { ok: true } });
    }
  });
  await forms.goto(url);
  for (const endpoint of ['/api/subscribe', '/api/contact']) {
    const form = forms.locator('form[action="' + endpoint + '"]');
    if (endpoint === '/api/subscribe' && !(await form.count())) continue;
    await form.locator('[name=email]').fill('test@example.invalid');
    if (endpoint === '/api/contact') {
      await form.locator('[name=name]').fill('Test');
      await form.locator('[name=message]').fill('Synthetic form routing test');
      await form.locator('[name=company]').fill('Example');
      await form.locator('[name=inquiryType]').selectOption('poc_pilot');
    }
    const before = submissions.length;
    await form.locator('button[type=submit]').click();
    await form.getByRole('status').filter({ hasText: /Too many attempts/ }).waitFor();
    assert.equal(submissions.length, before + 1);
    const [path, payload] = submissions[before];
    assert.equal(path, endpoint);
    assert.equal(payload.email, 'test@example.invalid');
    if (endpoint === '/api/contact') {
      assert.equal(payload.company, 'Example');
      assert.equal(payload.inquiryType, 'poc_pilot');
    }
    await form.locator('button[type=submit]').click();
    await form.getByRole('status').filter({ hasText: /Subscribed|Message sent/ }).waitFor();
    assert.equal(submissions.length, before + 2);
    assert.deepEqual(submissions.at(-1), [path, payload]);
    assert.equal(await form.locator('[name=email]').inputValue(), '');
  }
  await forms.close();
  for (const [name, count, query] of [['lean', 2, 'kernels.rounding_error'], ['kani', 5, 'cpu::decimal_compare_matches_evaluator']]) {
    await p.goto(url + '/proofs/?graph=' + name);
    await loc('#roots button').first().waitFor({timeout:12000});
    assert.equal(await loc('#roots button').count(), count);
    await loc('#lookup').fill(query);
    await loc('#lookup').press('Enter');
    assert.equal(await txt('#selected'), query);
    assert.equal(await p.evaluate(() => document.activeElement.id), 'selected');
    const more = loc('#neighbors button').filter({hasText:'Show more'}).first();
    await more.press('Enter');
    assert.ok(await p.evaluate(() => document.activeElement.closest('.links') !== null));
    await loc('#plus').click();
    await loc('#fit').click();
    assert.equal(await txt('#selected'), '');
    await audit('body');
  }
  const bulk = await browser.newPage({locale: 'en-US', reducedMotion: 'reduce'});
  bulk.setDefaultTimeout(12000);
  await bulk.goto(url);
  for (const theme of ['dark','light']) {
    if ((await bulk.locator('html').getAttribute('data-theme')) !== theme) await bulk.click('#theme-toggle');
    await bulk.keyboard.press('Control+a');
    const selection = await bulk.locator('.hero h1').evaluate(el => {
      const s = getComputedStyle(el, '::selection');
      return [s.color, s.backgroundColor];
    });
    assert.deepEqual(selection, theme === 'light' ? ['rgb(255, 255, 255)', 'rgb(21, 62, 108)'] : ['rgb(8, 22, 43)', 'rgb(167, 243, 223)']);
    await bulk.evaluate(() => getSelection().removeAllRanges());
  }
  await bulk.getByRole('button', {name:'Play motion'}).click();
  await bulk.getByRole('button', {name:'Pause motion'}).waitFor();
  const good=readFileSync(resolve(dir,'samples/peppol-valid.xml'),'utf8');
  const bad=readFileSync(resolve(dir,'samples/peppol-math-mismatch.xml'),'utf8');
  await bulk.locator('.hero h1').evaluate((zone,[good,bad])=>{
    const dt=new DataTransfer();
    for(let i=0;i<50;i++) dt.items.add(new File([i%2 ? good : bad], 'batch-'+i+'.xml', {type:'application/xml'}));
    zone.dispatchEvent(new DragEvent('dragover',{bubbles:true,cancelable:true,dataTransfer:dt}));
    if(!document.querySelector('#vm-drop-state').textContent.includes('50 files')) throw Error('No batch size on drag');
    zone.dispatchEvent(new DragEvent('drop',{bubbles:true,cancelable:true,dataTransfer:dt}));
  },[good,bad]);
  assert.equal(await bulk.locator('#vm-drop-state').textContent(),'');
  await bulk.locator('#pg-count').filter({hasText:'50 / 50'}).waitFor();
  assert.match(await bulk.innerText('#pg-breakdown'),/25$/);
  const still = await bulk.locator('#filaments').evaluate(async (canvas) => {
    const first = canvas.toDataURL();
    await new Promise(r => setTimeout(r,100));
    return canvas.toDataURL() === first;
  });
  assert.ok(still);
  await bulk.check('#pg-filter');
  assert.equal(await bulk.locator('#pg-files button').count(),25);
  await bulk.locator('#pg-files button').last().click();
  await bulk.locator('#pg-file-badge').filter({hasText:'batch-48.xml'}).waitFor();
  await bulk.locator('#pg-file-input').setInputFiles(Array.from({length:51},(_,i)=>({name:i+'.xml',mimeType:'text/xml',buffer:Buffer.from(good)})));
  await bulk.locator('#pg-alert').filter({hasText:'50'}).waitFor();
  assert.equal(await bulk.locator('#pg-files button').count(),25);
  await bulk.close();
  const retry = await browser.newPage();
  await retry.addInitScript(() => localStorage.setItem('valmatik-intro-seen', '1'));
  retry.setDefaultTimeout(7000);
  let attempts = 0;
  await retry.route('**/wasm/valmatik.wasm*', (route) => {
    attempts++;
    return attempts === 1 ? route.abort() : route.continue();
  });
  await retry.goto(url);
  if (await retry.locator('.film-chapters').count()) {
    const film = retry.locator('#valmatik-launch-video');
    assert.equal(await film.locator('track[kind=chapters]').count(), 1);
    await retry.locator('#vm-film-cover:visible').waitFor();
    assert.equal(await film.evaluate(video => video.inert), true);
    await retry.locator('.film-badges a[download]').focus();
    await retry.keyboard.press('Tab');
    assert.equal(await retry.evaluate(() => document.activeElement.id), 'vm-film-cover');
    await retry.locator('.film-chapters a[href="#film-45"]').click();
    await retry.waitForFunction(() => Math.abs(document.querySelector('#valmatik-launch-video').currentTime - 45.5) < 0.1);
    assert.equal(await film.evaluate(video => video.inert), false);
    await retry.goto(url + '/#film-37');
    await retry.reload();
    await retry.waitForFunction(() => Math.abs(document.querySelector('#valmatik-launch-video').currentTime - 37.5) < 0.1);
    await retry.goto(url);
  }
  assert.equal(await retry.locator('.cm-editor').count(), 0);
  await retry.locator('#pg-launch').click();
  await retry.waitForSelector('#pg-status[data-state=load_error]');
  await retry.locator('#pg-sample').selectOption('peppol-valid');
  await retry.waitForSelector('#pg-status[data-state=valid]');
  assert.equal(attempts, 2);
  let catalogAttempts = 0;
  await retry.route('**/rules.fr.json*', (route) => {
    catalogAttempts++;
    return catalogAttempts === 1 ? route.abort() : route.continue();
  });
  await retry.selectOption('#pg-sample', 'peppol-math-mismatch');
  await retry.waitForSelector('#pg-status[data-state=invalid]');
  for (const lang of ['fr', 'en', 'fr']) {
    await retry.click('#pg-language');
    const request = lang === 'fr' ? retry.waitForEvent(catalogAttempts ? 'requestfinished' : 'requestfailed', {
      predicate: (r) => r.url().includes('rules.fr.json'),
    }) : null;
    await retry.click('[data-lang=' + lang + ']');
    await request;
  }
  const french = JSON.parse(readFileSync('i18n/rules.fr.json', 'utf8'));
  await retry.getByText(french['BR-CO-10'].t, { exact: true }).first().waitFor();
  assert.equal(catalogAttempts, 2);
  await retry.close();

  const early = await browser.newPage();
  early.setDefaultTimeout(7000);
  let releaseManifest;
  const gate = new Promise((resolve) => { releaseManifest = resolve; });
  await early.route('**/packs/ui_manifest.json*', async (route) => {
    await gate;
    await route.continue();
  });
  const manifest = early.waitForRequest('**/packs/ui_manifest.json*');
  await early.goto(url + '/#playground', { waitUntil: 'domcontentloaded' });
  await manifest;
  await early.locator('#pg-root').evaluate((root, data) => {
    const dt = new DataTransfer();
    dt.items.add(new File([data], 'pending.xml', { type: 'application/xml' }));
    root.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: dt }));
  }, readFileSync(resolve(dir, 'samples/peppol-math-mismatch.xml'), 'utf8'));
  releaseManifest();
  await early.waitForSelector('#pg-status[data-state=invalid]');
  assert.equal(await early.inputValue('#pg-pack'), 'peppol-bis-3-0');
  assert.equal(await early.textContent('#pg-sample option:checked'), 'pending.xml');
  await early.close();

  await p.goto(url + '/#playground', { waitUntil: 'domcontentloaded' });
  await phase('invalid');
  assert.doesNotMatch(await txt('#pg-panel-diagnostics'), /PEPPOL-COMMON-R040/);
  await loc('.pg-repair-plan button').last().click();
  await phase('valid');
  await loc('#pg-reset').click();
  await phase('invalid');
  for (const [packId, sampleId] of [
    ['xray-demo', 'xray-br-co-10'],
    ['uae-pint-ae-2026-11', 'uae-pint-ae-invalid'],
    ['germany-xrechnung-ubl', 'germany-xrechnung-brde-errors'],
    ['germany-xrechnung-cii', 'germany-xrechnung-cii'],
    ['peppol-bis-3-1', 'peppol-31-math'],
    ['en16931-ubl', 'en16931-ubl-math'],
    ['en16931-cii', 'en16931-cii-sample'],
    ['preview', 'preview-invoice'],
    ['peppol-bis-3-0', 'peppol-math-mismatch'],
  ]) {
    await loc('#pg-pack').selectOption(packId);
    await loc('#pg-file-badge').filter({ hasText: sampleId + '.' }).waitFor();
    assert.equal(await loc('#pg-sample').inputValue(), sampleId);
    assert.equal(await loc('#pg-drift').isVisible(), false);
  }
  const customName = 'Invoice-1042.xml';
  await upload(customName, readFileSync(resolve(dir, 'samples/peppol-math-mismatch.xml')));
  await loc('#pg-file-badge').filter({ hasText: customName }).waitFor();
  assert.equal(await txt('#pg-sample option:checked'), customName);
  assert.equal(await txt('label[for=pg-sample]'), 'Source');
  await loc('#pg-pack').selectOption('uae-pint-ae-2026-11');
  await loc('#pg-drift button').waitFor();
  assert.equal(await txt('#pg-sample option:checked'), customName);
  await edit('<Invoice>unsaved draft</Invoice>');
  await p.waitForTimeout(450);
  let failedExamples = 0;
  await p.route('**/samples/preview-invoice.json', (route) =>
    ++failedExamples === 1 ? route.abort() : route.fulfill({ status: 503, body: '' }),
  );
  await loc('#pg-sample').selectOption('preview-invoice');
  await loc('#pg-alert button').waitFor();
  await loc('#pg-alert button').click();
  await loc('#pg-alert').filter({ hasText: '503' }).waitFor();
  assert.equal(await loc('#pg-pack').inputValue(), 'uae-pint-ae-2026-11');
  assert.equal(await txt('#pg-sample option:checked'), customName);
  assert.ok((await txt('.cm-content')).includes('unsaved draft'));
  await p.unroute('**/samples/preview-invoice.json');
  await loc('#pg-alert button').click();
  await loc('#pg-file-badge').filter({ hasText: 'preview-invoice.json' }).waitFor();
  await loc('#pg-sample').selectOption('peppol-math-mismatch');
  await phase('invalid');
  assert.equal(await txt('label[for=pg-sample]'), 'Sample');
  const modal = p.getByRole('dialog', { name: 'X-Ray' });
  await modal.waitFor();
  await p.keyboard.press('Escape');
  await modal.waitFor({ state: 'hidden' });
  await p.waitForFunction(() => document.activeElement.id === 'pg-launch');
  await loc('#pg-launch').click();
  const ui = JSON.parse(readFileSync('../crates/valmatik/src/xray_i18n.json', 'utf8'));
  for (const lang of ['tr', 'de', 'fr', 'pl', 'ar', 'en']) {
    const current = await loc('#pg-sample').inputValue();
    await loc('#pg-language').click();
    await loc('[data-lang=' + lang + ']').click();
    assert.equal(await loc('#pg-root').getAttribute('dir'), lang === 'ar' ? 'rtl' : 'ltr');
    assert.equal(await loc('html').getAttribute('lang'), 'en');
    assert.equal(await loc('#pg-close').getAttribute('aria-label'), ui.close[lang]);
    assert.equal(await txt('#pg-export-json'), ui.jsonReport[lang]);
    assert.equal(await loc('#pg-sample').inputValue(), current);
    for (const option of await loc('#pg-sample option').all()) {
      const key = await option.getAttribute('value');
      if (key) assert.equal(await option.textContent(), ui[key][lang]);
    }
  }
  assert.equal(await loc('#pg-language .pg-flag').count(), 1);
  await loc('#pg-close').click();
  assert.equal(await p.evaluate(() => document.activeElement.id), 'pg-launch');
  await loc('#pg-launch').click();
  await loc('#tab-diagnostics').press('ArrowRight');
  assert.equal(await p.evaluate(() => document.activeElement.id), 'tab-cells');
  await loc('.pg-fields-search').fill('BT-106');
  await loc('.pg-fields-meta input').check();
  await loc('.pg-fields-search').fill('');
  await loc('.pg-cell-row.is-missing').first().waitFor({ state: 'attached' });
  await loc('.pg-fields-meta input').uncheck();
  await loc('#tab-cells').press('ArrowLeft');
  console.log('start', await note(), await txt('#pg-status'), await txt('#pg-cell-count'));
  await p.waitForTimeout(350);
  await loc('#pg-root').screenshot({ path: '../target/workbench.png' });
  await audit('#pg-root');
  await loc('#pg-theme').click();
  await p.evaluate(() =>
    Promise.all(
      document
        .getAnimations()
        .filter((a) => a instanceof CSSTransition)
        .map((a) => a.finished.catch(() => {})),
    ),
  );
  await audit('#pg-root');
  await loc('#pg-theme').click();
  const pill = loc('.pg-main').filter({ hasText: 'BR-CO-16' });
  await pill.click();
  assert.match(await note(), /BR-CO-16.*82/);
  const selected = loc('.pg-diag-card.is-active');
  assert.match(await selected.textContent(), /BR-CO-16/);
  await p.waitForFunction(() => {
    const card = document.querySelector('.pg-diag-card.is-active');
    if (!card?.textContent.includes('BR-CO-16')) return false;
    const panel = card.closest('.pg-panel').getBoundingClientRect();
    const { top } = card.getBoundingClientRect();
    return top >= panel.top - 1 && top < panel.bottom;
  }, null, { timeout: 3000 }).catch(async (error) => {
    console.error(await selected.evaluate((card) => {
      const panel = card.closest('.pg-panel');
      return { scrollTop: panel.scrollTop, panel: panel.getBoundingClientRect().toJSON(),
        card: card.getBoundingClientRect().toJSON() };
    }));
    throw error;
  });
  await edit('<Invoice>');
  await phase('parse_error');
  assert.doesNotMatch(await note(), /BR-CO-16|82/);
  await edit('');
  await phase('empty');
  for (const k of ['diag', 'cell']) assert.equal(await txt('#pg-' + k + '-count'), '0');
  for (const k of ['json', 'sarif']) assert(await loc('#pg-export-' + k).isDisabled());
  await edit('<Invoice/>');
  await edit('   ');
  await p.waitForTimeout(350);
  await phase('empty');
  await upload('bad.bin', 'bad');
  await phase('load_error');
  assert.equal(await txt('#pg-file-badge'), '');
  await loc('#pg-sample').selectOption('peppol-math-mismatch');
  await phase('invalid');
  const rel = loc('button.pg-eq-card').first();
  await rel.click();
  const focus = await note();
  await pill.click();
  await loc('.pg-rule-id').filter({ hasText: 'BR-CO-10' }).click();
  await rel.press('Enter');
  assert.equal(await note(), focus);
  await loc('.pg-diag-card .pg-quick-fix').first().click();
  await phase('invalid');
  assert.doesNotMatch(await txt('#pg-panel-diagnostics'), /BR-CO-10/);
  assert(await loc('#pg-modified').isVisible());
  for (const type of ['json', 'sarif']) {
    await p.getByRole('button', { name: 'Export', exact: true }).click();
    const download = p.waitForEvent('download');
    await loc('#pg-export-' + type).click();
    const data = JSON.parse(readFileSync(await (await download).path(), 'utf8'));
    const ids =
      type === 'json' ? data.errors.fatal.map((x) => x.id) : data.runs[0].results.map((x) => x.ruleId);
    assert(ids.includes('BR-CO-16'));
    assert(!ids.includes('BR-CO-10'));
  }
  await loc('#pg-reset').click();
  await phase('invalid');
  assert.match(await txt('#pg-panel-diagnostics'), /BR-CO-10/);
  await loc('.pg-explanation .pg-quick-fix').first().click();
  await phase('invalid');
  assert.doesNotMatch(await txt('#pg-panel-diagnostics'), /BR-CO-10/);
  await loc('#pg-reset').click();
  await phase('invalid');
  await p.setViewportSize({ width: 390, height: 844 });
  await audit('#pg-root');
  await loc('#pg-theme').click();
  await p.waitForTimeout(350);
  await audit('#pg-root');
  await loc('.pg-eq-card.is-actual').click();
  await p.waitForTimeout(300);
  assert(await loc('#pg-back').isVisible());
  assert(
    await loc('.cm-vm-active-primary')
      .first()
      .evaluate((e) => {
        const r = e.getBoundingClientRect();
        return r.top > 0 && r.bottom < innerHeight;
      }),
  );
  assert(await p.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  await p.screenshot({ path: '../target/mobile.png' });
  await loc('#pg-back').click();
  await upload('cii.xml', readFileSync(resolve(dir, 'samples/en16931-cii-sample.xml')));
  await loc('#pg-drift button').click();
  await phase('valid');
  assert.equal(await loc('#pg-pack').inputValue(), 'en16931-cii');
  await loc('#pg-language').click();
  await loc('[data-lang=ar]').click();
  await phase('valid');
  await loc('#tab-diagnostics').press('ArrowLeft');
  assert((await loc('.pg-value').count()) > 4);
  assert.equal(await loc('#pg-root').getAttribute('dir'), 'rtl');
  assert(await p.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  await audit('#pg-root');
  const mobileField = loc('.pg-field-link:visible').first();
  const fieldLabel = await mobileField.innerText();
  await mobileField.click();
  await loc('#pg-back').click();
  assert.equal(await loc('#tab-cells').getAttribute('aria-selected'), 'true');
  assert.equal(await p.evaluate(() => document.activeElement.innerText), fieldLabel);
  await upload('bad.xml', '<a>');
  await phase('parse_error');
  assert(await loc('#pg-export-sarif').isDisabled());
  assert.equal(await txt('#pg-panel-json').then((x) => x.includes('BR-CO-10')), false);

  await p.setViewportSize({ width: 1440, height: 980 });
  await loc('#pg-language').click();
  await loc('[data-lang=en]').click();
  await loc('#pg-sample').selectOption('peppol-math-mismatch');
  await phase('invalid');
  await loc('button[data-mode=summary]').click();
  const field = loc('#pg-invoice .pg-cell-row').filter({ hasText: 'BT-106' }).locator('input');
  await field.click();
  await field.fill('100.00');
  await field.press('Enter');
  await phase('invalid');
  assert.doesNotMatch(await txt('#pg-panel-diagnostics'), /BR-CO-10/);
  const download = p.waitForEvent('download');
  await loc('#pg-save').click();
  const copy = readFileSync(await (await download).path(), 'utf8');
  assert(copy.includes('currencyID="EUR">100.00</cbc:LineExtensionAmount>'));
  await loc('#pg-invoice .pg-field-link').first().click();
  assert(await loc('#pg-panel-cells .pg-value').first().isVisible());
  await loc('button[data-mode=developer]').click();
  await loc('#pg-file-input').setInputFiles(
    Array.from({ length: 10 }, (_, i) =>
      resolve(
        dir,
        'samples/' +
          ['peppol-math-mismatch', 'peppol-valid', 'germany-xrechnung-brde-errors'][i % 3] +
          '.xml',
      ),
    ),
  );
  await loc('#pg-files button').nth(1).filter({ hasText: 'Checks passed' }).waitFor();
  await loc('#pg-files button').nth(9).filter({ hasText: 'Check failed' }).waitFor();
  await loc('#pg-files button').nth(1).click();
  assert.equal(await txt('#pg-sample option:checked'), 'peppol-valid.xml');
  await loc('#pg-filter').check();
  assert.equal(await loc('#pg-files button').filter({ hasText: 'peppol-valid' }).count(), 0);
  await loc('#pg-sample').selectOption('xray-br-co-10');
  await phase('invalid');
  await upload('invoice.vmt', readFileSync('../target/sample.vmt'));
  await phase('invalid');
  await loc('.pg-diag-card .pg-quick-fix').first().click();
  await phase('valid');
  const wireDownload = p.waitForEvent('download');
  await loc('#pg-save').click();
  const bytes = readFileSync(await (await wireDownload).path());
  assert.equal(bytes.subarray(0, 3).toString(), 'VMT');
  await upload('edited.vmt', bytes);
  await phase('valid');
  await upload('doc.json', '{"documentNumber":"INV123","payableAmount":150.00}');
  await loc('#pg-drift button').click();
  await phase('valid');
  await loc('#tab-cells').click();
  const amount = loc('.pg-cell-row').filter({ hasText: 'Amount due' }).locator('input');
  await amount.click();
  await amount.fill('80.00');
  await amount.press('Enter');
  await phase('valid');
  const jsonCopy = p.waitForEvent('download');
  await loc('#pg-save').click();
  assert.equal(JSON.parse(readFileSync(await (await jsonCopy).path(), 'utf8')).payableAmount, 80);
  await loc('#pg-pack').selectOption('peppol-bis-3-0');
  const nextProfile = readFileSync(resolve(dir, 'samples/peppol-math-mismatch.xml'), 'utf8').replace(
    'billing:3.0',
    'billing:3.1',
  );
  await upload('next.xml', nextProfile);
  await loc('#pg-drift button').filter({ hasText: '3.1' }).click();
  await phase('invalid');
  assert.equal(await loc('#pg-pack').inputValue(), 'peppol-bis-3-1');
  await upload(
    'poland.xml',
    '<Faktura><Podmiot1><DaneIdentyfikacyjne><NIP>1234567890</NIP></DaneIdentyfikacyjne></Podmiot1><Fa><P_2>ABC</P_2><P_15>200.00</P_15></Fa></Faktura>',
  );
  await loc('#pg-drift button').click();
  await phase('valid');
  assert.match(await txt('#pg-panel-cells'), /NIP/);
  await upload(
    'event.xml',
    '<ApplicationResponse><DocumentResponse><Response><ResponseCode>ACCEPTED</ResponseCode></Response><DocumentReference><ID>REF-45</ID></DocumentReference></DocumentResponse></ApplicationResponse>',
  );
  await phase('valid');
  assert.match(await txt('#pg-panel-cells'), /REF-45/);
  assert.match(await txt('.pg-timeline'), /ACCEPTED/);
  await upload(
    'qr.xml',
    '<Invoice><AdditionalDocumentReference><ID>QR</ID><Attachment><EmbeddedDocumentBinaryObject>AQRTSE9Q</EmbeddedDocumentBinaryObject></Attachment></AdditionalDocumentReference></Invoice>',
  );
  await loc('#pg-panel-security').filter({ hasText: 'SHOP' }).waitFor();

  // 2,000-line invoice X-Ray math proof scaling, suspect spotlight, VAT buckets & windowed explorer
  await loc('#pg-pack').selectOption('peppol-bis-3-0');
  {
    const base = readFileSync(resolve(dir, 'samples/peppol-math-mismatch.xml'), 'utf8');
    const firstLineIdx = base.indexOf('<cac:InvoiceLine>');
    const lastLineEnd = base.lastIndexOf('</cac:InvoiceLine>') + '</cac:InvoiceLine>'.length;
    const prefix = base
      .slice(0, firstLineIdx)
      .replace('<cbc:LineExtensionAmount currencyID="EUR">150.00</cbc:LineExtensionAmount>', '<cbc:LineExtensionAmount currencyID="EUR">20175.00</cbc:LineExtensionAmount>')
      .replace('<cbc:TaxExclusiveAmount currencyID="EUR">150.00</cbc:TaxExclusiveAmount>', '<cbc:TaxExclusiveAmount currencyID="EUR">20175.00</cbc:TaxExclusiveAmount>');
    const suffix = base.slice(lastLineEnd);
    const lines = [];
    for (let i = 1; i <= 2000; i++) {
      const qty = i === 1450 ? '2' : i === 400 ? '-1' : '1';
      const price = i === 1450 ? '25.00' : i === 1000 ? '50.00' : i === 400 ? '15.00' : '10.00';
      const net = i === 1450 ? '120.00' : i === 1000 ? '50.00' : i === 400 ? '-15.00' : '10.00';
      const pct = i % 2 === 0 ? (i % 4 === 0 ? '20.00' : '20') : '10.00';
      const name = i === 1450 ? 'Broken Bundle' : i === 1000 ? 'Delta Match Fee' : `Line Item ${i}`;
      lines.push(
        `<cac:InvoiceLine><cbc:ID>${i}</cbc:ID><cbc:InvoicedQuantity unitCode="C62">${qty}</cbc:InvoicedQuantity><cbc:LineExtensionAmount currencyID="EUR">${net}</cbc:LineExtensionAmount><cac:Item><cbc:Name>${name}</cbc:Name><cac:ClassifiedTaxCategory><cbc:ID>S</cbc:ID><cbc:Percent>${pct}</cbc:Percent><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:ClassifiedTaxCategory></cac:Item><cac:Price><cbc:PriceAmount currencyID="EUR">${price}</cbc:PriceAmount></cac:Price></cac:InvoiceLine>`,
      );
    }
    const bigXml = prefix + lines.join('\n') + suffix;
    await upload('big-2000-lines.xml', bigXml);
    await phase('invalid');
    assert.match(await note(), /PEPPOL-EN16931-R120/);
    await loc('.pg-rule-id').filter({ hasText: 'BR-CO-10' }).first().click();
    await loc('.pg-eq-card.is-summary').waitFor();
    assert.match(await txt('.pg-eq-card.is-summary'), /2,000/);
    assert.equal(await loc('.pg-eq-flow .pg-eq-card').count(), 3);
    assert((await loc('.pg-suspect-row').count()) >= 2);
    assert.equal(await loc('.pg-vat-chip').count(), 2);
    assert((await loc('#pg-panel-cells .pg-cell-row').count()) <= 300);
    await loc('.pg-suspect-row').first().focus();
    await p.keyboard.press('Enter');
    assert.match(await note(), /BT-131.*Line/);
    assert(await p.evaluate(() => document.activeElement?.classList.contains('pg-suspect-row')));
    await loc('.pg-eq-card.is-summary').focus();
    await p.keyboard.press('Enter');
    await loc('.pg-line-explorer').waitFor();
    assert(await p.evaluate(() => document.activeElement?.classList.contains('is-summary')));
    const ctrlId = await loc('.pg-eq-card.is-summary').getAttribute('aria-controls');
    assert.equal(await loc('.pg-line-explorer').getAttribute('id'), ctrlId);
    assert.equal(await loc('.pg-line-sort').getAttribute('aria-label'), ui.sortBy.en);
    assert.equal(await loc('.pg-line-row').count(), 50);
    assert.match(await txt('.pg-pager-range'), /1–50 \/ 2,000/);
    await loc('.pg-line-row').nth(2).focus();
    await p.keyboard.press('Enter');
    assert(await p.evaluate(() => document.activeElement?.classList.contains('pg-line-row')));
    await loc('.pg-pager-btn').last().click();
    assert.match(await txt('.pg-pager-range'), /51–100 \/ 2,000/);
    await loc('.pg-line-search').fill('Broken Bundle');
    assert.equal(await loc('.pg-line-row').count(), 1);
    assert.match(await txt('.pg-line-row'), /Broken Bundle/);
    await loc('.pg-line-search').fill('');
    await audit('#pg-root');
  }
  {
    // Reasoner Test 1: 3-way Math/VAT Contradiction (Lines 314.86 vs Taxable 340.00 vs Header 400.00)
    await loc('#pg-pack').selectOption('germany-xrechnung-ubl');
    const xrBase = readFileSync(resolve(dir, 'samples/germany-xrechnung-ubl-valid.xml'), 'utf8');
    const threeWay = xrBase
      .replace('<cbc:TaxAmount currencyID="EUR">22.04</cbc:TaxAmount>', '<cbc:TaxAmount currencyID="EUR">30.00</cbc:TaxAmount>')
      .replace('<cbc:TaxableAmount currencyID="EUR">314.86</cbc:TaxableAmount>', '<cbc:TaxableAmount currencyID="EUR">340.00</cbc:TaxableAmount>')
      .replace('<cbc:TaxAmount currencyID="EUR">22.04</cbc:TaxAmount>', '<cbc:TaxAmount currencyID="EUR">30.00</cbc:TaxAmount>')
      .replace('<cbc:LineExtensionAmount currencyID="EUR">314.86</cbc:LineExtensionAmount>', '<cbc:LineExtensionAmount currencyID="EUR">400.00</cbc:LineExtensionAmount>')
      .replace('<cbc:TaxExclusiveAmount currencyID="EUR">314.86</cbc:TaxExclusiveAmount>', '<cbc:TaxExclusiveAmount currencyID="EUR">400.00</cbc:TaxExclusiveAmount>')
      .replace('<cbc:TaxInclusiveAmount currencyID="EUR">336.9</cbc:TaxInclusiveAmount>', '<cbc:TaxInclusiveAmount currencyID="EUR">430.00</cbc:TaxInclusiveAmount>')
      .replace('<cbc:PayableAmount currencyID="EUR">336.9</cbc:PayableAmount>', '<cbc:PayableAmount currencyID="EUR">430.00</cbc:PayableAmount>');
    await upload('three-way-contradiction.xml', threeWay);
    await phase('invalid');
    await loc('.pg-conflict-box').first().waitFor();
    const conflictText = await txt('.pg-conflict-box');
    assert.match(conflictText, /314\.86/);
    assert.match(conflictText, /340\.00/);
    assert.match(conflictText, /400\.00/);
    assert.match(conflictText, /BR-CO-13/);
    await loc('.pg-repair-plan').first().waitFor();
    assert.match(await txt('.pg-plan-badge.is-clean'), /0 new errors/);
    assert(await loc('.pg-advisory-plan').first().isVisible());
    await audit('#pg-root');
    await loc('.pg-repair-apply').first().click();
    await phase('valid');

    // AUD-049 regression: 1-decimal XML values (336.9 in germany-xrechnung-ubl-valid.xml) apply cleanly!
    const oneDecimal = xrBase.replace(
      '<cbc:LineExtensionAmount currencyID="EUR">288.79</cbc:LineExtensionAmount>',
      '<cbc:LineExtensionAmount currencyID="EUR">300.00</cbc:LineExtensionAmount>',
    );
    await upload('one-decimal-repair.xml', oneDecimal);
    await phase('invalid');
    await loc('.pg-repair-apply').first().click();
    await phase('valid');

    // Reasoner Test 2: PaymentMeansCode = 59 (SEPA Direct Debit) -> Universal Field & XML Guide
    const sepa59 = xrBase.replace(
      /<cac:PaymentMeans>[\s\S]*?<\/cac:PaymentMeans>/,
      '<cac:PaymentMeans>\n        <cbc:PaymentMeansCode>59</cbc:PaymentMeansCode>\n    </cac:PaymentMeans>',
    );
    await upload('sepa-59-missing.xml', sepa59);
    await phase('invalid');
    await loc('.pg-bt-strip').first().waitFor();
    await loc('.pg-bt-guide').first().waitFor();
    assert.match(await txt('.pg-trigger-row'), /BT-81 = 59/);
    const bt90Pill = loc('.pg-bt-strip .pg-bt-pill').filter({ hasText: 'BT-90' }).first();
    await bt90Pill.click();
    assert.match(await txt('.pg-xml-snippet'), /schemeID="SEPA"/);
    assert.match(await txt('.pg-anchor-text'), /cac:Party/);
    await loc('.pg-anchor-jump').first().click();
    assert.match(await note(), /BT-90/);
    await audit('#pg-root');
    await loc('#pg-theme').click();
    await p.waitForTimeout(300);
    await audit('#pg-root');
    await loc('#pg-theme').click();
    await p.waitForTimeout(300);
    // Verify Invoice Fields tab inline info guide toggle
    await loc('#tab-cells').click();
    await loc('.pg-info-btn:visible').first().click();
    await loc('.pg-field-guide-slot .pg-bt-guide.is-compact').first().waitFor();
    await audit('#pg-root');
    await loc('#tab-diagnostics').click();
  }
  if (existsSync('../target/signed.xml')) {
    const xml = readFileSync('../target/signed.xml', 'utf8');
    await upload('signed.xml', xml);
    await panelText('security', 'Checks passed');
    await upload('changed.xml', xml.replace('100.00', '101.00'));
    await panelText('security', 'Check failed');
  }
  for (const [name, selector, expected] of [
    ['hybrid.pdf', '#pg-panel-pdf canvas', 'EN16931'],
    ['signed.p7m', '#pg-panel-security', 'X-Ray synthetic'],
  ]) {
    if (!existsSync('../target/' + name)) continue;
    await upload(name, readFileSync('../target/' + name));
    await loc(selector).first().waitFor();
    const section = name.endsWith('pdf') ? 'pdf' : 'security';
    await panelText(section, expected);
    if (name.endsWith('p7m')) assert.match(await txt('#pg-panel-security'), /Checks passed/);
    console.log(name, await txt('#pg-panel-' + section));
  }
  async function panelText(id, t) {
    await loc('#pg-panel-' + id)
      .filter({ hasText: t })
      .waitFor();
  }
  for (const name of ['inspection', 'standalone']) {
    await p.goto(pathToFileURL(resolve('../target/' + name + '.html')).href);
    await loc('#cards button').first().waitFor();
    await audit('body');
    const b = loc('#calc button').first();
    await b.click();
    const n = await txt('#pos');
    await loc('#cards button').first().press('Enter');
    await b.press('Enter');
    assert.equal(await txt('#pos'), n);
    await loc('#language').selectOption('tr');
    assert.match(await txt('#msg'), /Satır/);
  }
  console.log('browser checks complete');
  assert.deepEqual(errors, []);
} catch (e) {
  console.log(
    'state',
    await p.evaluate(() =>
      ['pg-status', 'pg-alert', 'pg-editor-focus-note', 'state', 'msg'].map(
        (id) => document.getElementById(id)?.textContent,
      ),
    ),
  );
  throw e;
} finally {
  await browser.close();
  server.close();
}
