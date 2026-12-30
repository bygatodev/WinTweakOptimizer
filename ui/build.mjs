// Збирає вікно в dist: static як є, src через TypeScript. Запуск: node build.mjs
import { spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const dist = join(here, 'dist');
mkdirSync(dist, { recursive: true });
for (const f of readdirSync(dist)) rmSync(join(dist, f), { recursive: true });
cpSync(join(here, 'static'), dist, { recursive: true });
// Словник спільний із ядром. Сам файл en.ts у git не тримаємо
writeFileSync(join(here, 'src', 'en.ts'), `export const D: Record<string, string> = ${JSON.stringify(JSON.parse(readFileSync(join(here, '../crates/core/data/en.json'), 'utf8')))};\n`);
const r = spawnSync(process.execPath, [join(here, 'node_modules', 'typescript', 'bin', 'tsc'), '-p', here], { stdio: 'inherit' });
process.exit(r.status ?? 1);
