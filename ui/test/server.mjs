// Вікно без програми: віддає dist разом із підставним ядром (mock.js). Windows не чіпає зовсім.
// node test/server.mjs, далі http://localhost:4173 (адреса з ?setup або ?remove показує встановлення)
import { createServer } from 'node:http';
import { readFileSync } from 'node:fs';
import { dirname, extname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const conf = JSON.parse(readFileSync(join(here, '../../app/tauri.conf.json'), 'utf8'));
const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.ttf': 'font/ttf', '.json': 'application/json' };
createServer((q, r) => {
  const p = normalize(new URL(q.url, 'http://x').pathname).replace(/^[\\/]+/, '') || 'index.html';
  try {
    const f = p === 'mock.js' || p === 'flow.js' ? join(here, p) : p === 'tweaks.json' ? join(here, '../../crates/core/data/tweaks.json') : join(here, '../dist', p);
    if (p.includes('..')) throw 0;
    let b = readFileSync(f);
    if (p === 'index.html') b = b.toString().replace('<script type="module" src="main.js">', '<script src="mock.js"></script>\n<script type="module" src="main.js">');
    // Та сама політика, що й у програмі: зайвий вбудований стиль чи сценарій буде видно тут
    r.writeHead(200, { 'content-type': types[extname(p)] ?? 'text/plain', 'cache-control': 'no-store', 'content-security-policy': conf.app.security.csp.replace("connect-src", "connect-src 'self'") });
    r.end(b);
  } catch {
    r.writeHead(404).end();
  }
}).listen(4173, '127.0.0.1');
