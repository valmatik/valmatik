// Keep the landing controls available without loading the inspector or its worker.
import './contact.js';
import './filaments.js';

const $ = (id) => document.getElementById('pg-' + id);

function initCopyButtons() {
  document.querySelectorAll('.copy-btn').forEach((btn) => {
    btn.addEventListener('click', () => {
      const text = btn.getAttribute('data-copy');
      if (!text || !navigator.clipboard) return;
      navigator.clipboard.writeText(text).then(() => {
        const prev = btn.textContent;
        btn.textContent = 'Copied';
        setTimeout(() => {
          btn.textContent = prev;
        }, 1600);
      });
    });
  });
}

function initThemeController(onThemeChange) {
  const html = document.documentElement;
  const toggleBtn = document.getElementById('theme-toggle');
  const toggleLabel = document.getElementById('theme-toggle-label');
  const sunIcon = document.getElementById('theme-icon-sun');
  const moonIcon = document.getElementById('theme-icon-moon');
  const benchChart = document.getElementById('bench-chart-img');

  function currentTheme() {
    return html.getAttribute('data-theme') === 'light' ? 'light' : 'dark';
  }

  function applyTheme(mode, persist) {
    const isDark = mode !== 'light';
    html.setAttribute('data-theme', isDark ? 'dark' : 'light');
    document.querySelector('meta[name="color-scheme"]')?.setAttribute('content', isDark ? 'dark' : 'light');
    $('theme').setAttribute('aria-pressed', String(isDark));
    const logo = document.querySelector('img#brand-logo');
    if (logo) logo.src = isDark ? '/assets/logo-dark.svg' : '/assets/logo-light.svg';
    if (benchChart) {
      const target = isDark
        ? benchChart.getAttribute('data-dark-src') || '/assets/saxon-benchmark-dark.svg?v=1.1.0'
        : benchChart.getAttribute('data-light-src') || '/assets/saxon-benchmark-light.svg?v=1.1.0';
      benchChart.src = target;
    }
    if (toggleBtn) {
      toggleBtn.setAttribute('aria-pressed', isDark ? 'true' : 'false');
      toggleBtn.setAttribute('aria-label', isDark ? 'Switch to light theme' : 'Switch to dark theme');
    }
    if (toggleLabel) {
      toggleLabel.textContent = isDark ? 'Light' : 'Dark';
    }
    if (sunIcon && moonIcon) {
      sunIcon.toggleAttribute('hidden', !isDark);
      moonIcon.toggleAttribute('hidden', isDark);
    }
    if (persist) {
      try {
        localStorage.setItem('valmatik-theme', isDark ? 'dark' : 'light');
      } catch (_e) {
        // Ignore storage restrictions
      }
    }
    if (typeof onThemeChange === 'function') {
      onThemeChange(isDark ? 'dark' : 'light');
    }
  }

  applyTheme(currentTheme(), false);

  $('theme').onclick = () => applyTheme(currentTheme() === 'dark' ? 'light' : 'dark', true);
  if (toggleBtn) {
    toggleBtn.addEventListener('click', () => {
      applyTheme(currentTheme() === 'dark' ? 'light' : 'dark', true);
    });
  }

  return currentTheme;
}

let inspector;
let directLaunch = false;
initCopyButtons();
initThemeController((mode) => inspector?.updateTheme(mode));

async function openInspector(fromHash = false) {
  const dialog = $('root');
  if (dialog.open) return;
  directLaunch = fromHash;
  dialog.showModal();
  if (!inspector) {
    dialog.setAttribute('aria-busy', 'true');
    try {
      inspector = await import('./playground.js');
    } catch {
      $('alert').textContent = 'X-Ray could not load. Check your connection and reload the page.';
      $('alert').hidden = false;
      return;
    } finally {
      dialog.removeAttribute('aria-busy');
    }
  }
  if (dialog.open) inspector.showInspector();
}

$('launch').onclick = () => openInspector();
const zone = $('drop');
const picker = $('landing-files');
async function inspectLocal(files, entries = []) {
  if (!files.length) return;
  await openInspector();
  if ($('root').open) inspector?.requestOpen(files, [], entries);
}
zone.onclick = () => picker.click();
picker.onchange = () => {
  const files = [...picker.files];
  picker.value = '';
  inspectLocal(files);
};
const landing = zone.closest('.hero');
const message = document.getElementById('vm-drop-state');
function clearDrag(host) {
  host.classList.remove('vm-dragging');
  if (host === landing) message.textContent = '';
}
for (const host of [landing, $('root')]) {
  host.addEventListener('dragover', (e) => {
    if (!e.dataTransfer.types.includes('Files')) return;
    e.preventDefault();
    host.classList.add('vm-dragging');
    if (host === landing) {
      const count = [...e.dataTransfer.items].filter(item => item.kind === 'file').length;
      const label = count > 50 ? 'Choose up to 50 files' :
        count > 0 ? 'Release to check ' + count + (count === 1 ? ' file' : ' files') : 'Release to check your files';
      if (message.textContent !== label) message.textContent = label;
      e.dataTransfer.dropEffect = 'copy';
    }
  }, true);
  host.addEventListener('dragleave', e => {
    if (!host.contains(e.relatedTarget)) clearDrag(host);
  });
  host.addEventListener('drop', e => {
    clearDrag(host);
    if (host !== landing || !e.dataTransfer.files.length) return;
    e.preventDefault();
    const entries = [...e.dataTransfer.items].map(i=>i.webkitGetAsEntry?.()).filter(Boolean);
    inspectLocal([...e.dataTransfer.files], entries);
  }, true);
}
function revealSection() {
  const target = document.getElementById(location.hash.slice(1));
  if (target?.matches('details.vm-fold')) target.open = true;
}
window.addEventListener('hashchange',revealSection);
revealSection();
for (const link of document.querySelectorAll('a[href="#playground"]')) {
  link.addEventListener('click', (event) => {
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    openInspector();
  });
}
$('root').addEventListener('close', () => {
  if (directLaunch && document.activeElement === document.body) $('launch').focus();
  if (location.hash === '#playground') window.history.replaceState(window.history.state, '', location.pathname + location.search);
});
window.addEventListener('hashchange', () => {
  if (location.hash === '#playground') openInspector(true);
});
if (location.hash === '#playground') openInspector(true);

// Chapter links can be bookmarked. Seeking preserves the viewer's playback choice.
const film = document.getElementById('valmatik-launch-video');
if (film) {
  const cover = document.getElementById('vm-film-cover');
  const revealFilm = () => {
    if (cover && !cover.hidden) cover.hidden = true;
  };
  if (cover) {
    cover.addEventListener('click', () => {
      revealFilm();
      film.play().catch(() => {});
      film.focus({ preventScroll: true });
    });
    film.addEventListener('play', revealFilm, { once: true });
  }
  const chapters = [...document.querySelectorAll('.film-chapters a[data-seconds]')];
  function seekChapter() {
    const link = chapters.find((item) => item.hash === location.hash);
    if (!link) return;
    revealFilm();
    const seek = () => {
      if (location.hash === link.hash) film.currentTime = Number(link.dataset.seconds);
    };
    if (film.readyState === 0) {
      film.addEventListener('loadedmetadata', seek, { once: true });
      film.preload = 'metadata';
      film.loading = 'eager';
      film.load();
    } else {
      seek();
    }
    film.scrollIntoView({ block: 'center' });
    film.focus({ preventScroll: true });
  }
  for (const link of chapters) {
    link.addEventListener('click', (event) => {
      if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
      if (location.hash === link.hash) {
        event.preventDefault();
        seekChapter();
      }
    });
  }
  window.addEventListener('hashchange', seekChapter);
  seekChapter();
}
