import { createServer } from 'node:http';
import { existsSync, readFileSync } from 'node:fs';
import { resolve, sep, extname } from 'node:path';
import { fileURLToPath } from 'node:url';
export function previewServer(dir) {
  const config = existsSync(resolve(dir, 'netlify.toml')) ? resolve(dir, 'netlify.toml') : resolve(dir, '../netlify.toml');
  const csp = readFileSync(config, 'utf8').match(
    /Content-Security-Policy = "([^"]+)"/,
  )[1];
  const server = createServer((req, res) => {
    try {
      const path = new URL(req.url, 'http://localhost').pathname;
      if (
        !['GET', 'HEAD'].includes(req.method) ||
        !/^\/(?:index\.html|favicon\.ico|apple-touch-icon\.png|(?:assets|samples|packs|wasm)\/[\w.\/-]+)?$/.test(path)
      )
        throw Error();
      const file = resolve(dir, '.' + path);

      if (!file.startsWith(dir + sep) && file !== dir) throw Error();
      const target = file === dir ? resolve(dir, 'index.html') : file;
      const body = readFileSync(target);
      res.writeHead(200, {
        'Content-Type':
          {
            '.html': 'text/html;charset=utf-8',
            '.js': 'text/javascript',
            '.mjs': 'text/javascript',
            '.css': 'text/css',
            '.wasm': 'application/wasm',
            '.svg': 'image/svg+xml',
            '.woff2': 'font/woff2',
            '.png': 'image/png',
            '.webp': 'image/webp',
            '.vtt': 'text/vtt',
            '.jpg': 'image/jpeg',
            '.json': 'application/json',
            '.mp4': 'video/mp4',
          }[extname(target)] || 'application/octet-stream',
        'Content-Security-Policy': csp,
      });
      res.end(body);
    } catch {
      res.writeHead(404);
      res.end();
    }
  });

  return server;
}
if (resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const dir = resolve(process.env.SITE_DIR || '../../valmatik-site');
  const server = previewServer(dir);
  server.listen(Number(process.env.PORT || 5178), '127.0.0.1', () =>
    console.log('http://127.0.0.1:' + server.address().port + '/#playground'),
  );
}
