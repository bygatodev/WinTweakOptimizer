// Диски: томи, здоровʼя накопичувачів, поверхня. Перевірка поверхні йде у фоні, тож решта вікна лишається живою.
import { ask, btn, busy, call, check, CANCELLED, el, errText, group, icon, meter, note, raw, row, segment, select, showBar, size, tile, toggle, when, yes, type Check } from './ui.js';
import { S } from './state.js';
import { draw, nowPage, shell, toolRow, type Shell } from './pages.js';
import { chart, legend, ring } from './chart.js';

// ---------- Диски й відомості ----------
interface Volume { id: string; label: string; fs: string; size: number; free: number; size_t: string; free_t: string; kind: string; usb: boolean; system: boolean; dirty: boolean; can_check: boolean; can_optimize: boolean; checked: string; optimized: string; disk?: number | null }
interface Report { id: string; mark: string; text: string; words: string; fix: boolean }
interface Reason { mark: string; what: string; act: string }
interface Day { t: string; s: number; c?: number; b: number; w: number }
export interface Disk {
  n: number; key?: string; name: string; kind: string; bus: string; size: number; size_t: string; serial: string; firmware: string;
  temp: number; hours: number | null; life: number | null; mark: string; why: Reason[]; starts: number | null; written_t: string; read_t: string;
  score?: number; cuts?: number; errors?: number; moved?: number; pending?: number; lost?: number; spare?: number;
  /** Чому цей диск не можна писати */
  locked?: string | null;
  removable?: boolean; past?: Day[]; attrs: { id: number; cur: number; worst: number; limit?: number; raw: number }[];
}
const SMART: Record<number, string> = {
  1: 'Помилки читання', 3: 'Час розкручування', 4: 'Запуски двигуна', 5: 'Перепризначені сектори', 7: 'Помилки позиціювання', 9: 'Години роботи', 10: 'Повторні розкручування', 12: 'Увімкнення',
  171: 'Помилки запису SSD', 172: 'Помилки стирання SSD', 173: 'Знос блоків', 174: 'Раптові вимкнення', 177: 'Вирівнювання зносу', 179: 'Використані резервні блоки', 180: 'Вільні резервні блоки',
  183: 'Помилки каналу', 184: 'Помилки IOEDC', 187: 'Непоправні помилки', 188: 'Команди без відповіді', 190: 'Температура повітря', 192: 'Аварійні паркування', 193: 'Паркування головок', 194: 'Температура', 195: 'Корекція ECC',
  196: 'Спроби перепризначення', 197: 'Нестабільні сектори', 198: 'Непоправні сектори', 199: 'Помилки кабелю (CRC)', 202: 'Знос ресурсу', 231: 'Залишок ресурсу', 232: 'Залишок резерву', 233: 'Знос NAND',
  241: 'Записано (LBA)', 242: 'Прочитано (LBA)', 246: 'Записано (сектори)',
};
let disks: Disk[] | null = null;
let tab = 0;
export async function disksPage(): Promise<void> {
  const s = shell('disks', 'Диски', ['Місце, перевірка на помилки й оптимізація.', 'Чи не збирається диск відмовити і що з цим робити.', 'Перевірка кожного сектора, лікування нечитних і повне стирання.'][tab]!);
  const box = el('div');
  s.body.append(segment(['Томи', 'Здоровʼя', 'Поверхня'], tab, (i) => { tab = i; return draw('disks'); }), box);
  if (tab === 0) {
    box.append(el('p', 'dim', 'Дивлюся диски…'));
    s.body.append(group('Файли самої Windows', S.tools.filter((t) => t.id === 'sfc' || t.id === 'dism').map(toolRow), 'Якщо Windows поводиться дивно: спершу перевірка, потім, якщо не допомогло, відновлення образу.'));
    return volumesBox(s, box);
  }
  s.acts(btn('Оновити', 'ghost', () => { disks = null; return draw('disks'); }));
  if (!disks) box.append(el('p', 'dim', 'Опитую диски…'));
  try {
    disks ??= await call<Disk[]>('disks');
  } catch (e) {
    if (s.live()) box.replaceChildren(note(`Диски прочитати не вдалося: ${errText(e)}`, 'gold', btn('Спробувати ще раз', 'soft', () => draw('disks'))));
    return;
  }
  if (!s.live()) return;
  if (!disks.length) return box.replaceChildren(el('p', 'dim', 'Windows не повернула жодного диска.'));
  if (tab === 1) box.replaceChildren(...disks.map(health));
  else surfaceBox(s, box, disks);
}
/** Перехід одразу на потрібну вкладку */
export function openDisks(i: number): void {
  tab = i;
  draw('disks');
}
const volName = (v: Volume): string => `${v.label || (v.system ? 'Windows' : v.usb ? 'Знімний диск' : 'Локальний диск')} (${v.id}:)`;
async function volumesBox(s: Shell, box: HTMLElement): Promise<void> {
  const { list, plan } = await call<{ list: Volume[]; plan: boolean | null }>('volumes');
  if (!s.live()) return;
  const again = (): void => void (nowPage() === 'disks' && draw('disks'));
  const run = async (what: 'check' | 'optimize', v: Volume[]): Promise<void> => {
    const word = what === 'check' ? 'Перевіряю диски' : 'Оптимізую диски';
    const hint = what === 'check' ? 'Файли не змінюються, працювати можна далі.' : 'Працювати можна далі. HDD може тривати кілька годин.';
    const r = await busy(word, () => call<Report[]>('volumes_run', { what, ids: v.map((x) => x.id) }), { sub: hint });
    again();
    await reports(r, v, what);
  };
  s.acts(
    btn('Оновити', 'ghost', () => draw('disks')),
    ...(list.some((v) => v.can_optimize) ? [btn('Оптимізувати всі', 'main', async () => {
      const rows: [Volume, Check][] = list.filter((v) => v.can_optimize).map((v) => [v, check({ name: volName(v), desc: how(v), info: v.optimized ? when(v.optimized) : '' }, true)]);
      const a = await ask({ title: 'Оптимізувати диски', text: 'Кожен диск отримає те, що йому підходить. Файли лишаються на місці.', buttons: ['Оптимізувати', 'Скасувати'], rows: rows.map((r) => r[1].row) });
      const pick = rows.filter((r) => r[1].box.checked).map((r) => r[0]);
      if (a.n === 0 && pick.length) await run('optimize', pick);
    })] : []),
  );
  const card = (v: Volume): HTMLElement => {
    const used = v.size ? 1 - v.free / v.size : 0;
    const tight = used > 0.9;
    const facts = [v.system && 'диск Windows', v.kind || 'тип невідомий', v.fs, v.usb && 'USB'].filter(Boolean).join(' · ');
    const opt = btn('Оптимізувати', 'soft', () => run('optimize', [v]), how(v));
    opt.disabled = !v.can_optimize;
    const chk = v.dirty ? btn('Виправити', 'bad', () => fixVolume(v)) : btn('Перевірити', 'soft', () => run('check', [v]));
    chk.disabled = !v.can_check;
    const last = (t: string, w: string): HTMLElement => el('span', '', `${t}: ${w ? when(w) : 'ще не робили тут'}`);
    return el('div', 'tile volume',
      el('div', 'score-head', el('strong', '', volName(v)), el('span', `mark ${v.dirty ? 'risk' : tight ? 'care' : 'dim'}`, v.dirty ? 'є помилки' : tight ? 'мало місця' : `зайнято ${Math.round(used * 100)}%`)),
      meter(used, `Зайнято на диску ${v.id}`, v.dirty ? 'risk' : tight ? 'care' : 'blue'),
      el('div', 'dim', `Вільно ${v.free_t} з ${v.size_t}`),
      el('div', 'dim', facts),
      el('div', 'dim volume-last', last('Перевірка', v.checked), last('Оптимізація', v.optimized)),
      !v.can_optimize && !v.dirty ? el('div', 'dim', `${v.fs} Windows не оптимізує, і для SSD чи флешки це не шкодить. Потрібен TRIM: лише NTFS, тобто після форматування.`) : null,
      el('div', 'volume-acts', chk, opt),
      moreActs(v, again));
  };
  const out: HTMLElement[] = [el('div', 'grid volumes', ...list.map(card))];
  if (plan !== null) {
    let on = plan;
    const sw = toggle('Щотижнева оптимізація', on, async () => {
      await busy('Міняю розклад', () => call('volumes_plan', { on: !on }), { delay: 400, stop: false });
      on = !on;
      sw.setAttribute('aria-checked', String(on));
      showBar(`Щотижнева оптимізація: ${on ? 'увімкнено' : 'вимкнено'}.`);
    });
    out.push(group('', [row({ name: 'Windows оптимізує диски сама, щотижня', desc: 'Краще лишити ввімкненим: тоді вручну майже нічого не треба.', tag: on ? undefined : ['краще ввімкнути', 'care'] }, sw)]));
  }
  box.replaceChildren(...(list.length ? out : [el('p', 'dim', 'Жодного диска з літерою немає.')]));
}
const how = (v: Volume): string => (v.dirty ? 'Спершу виправте помилки' : !v.can_optimize ? `Файлову систему ${v.fs} не оптимізують` : v.kind === 'SSD' ? 'TRIM: SSD дізнається, які блоки вільні. Секунди, без зносу.' : v.kind === 'HDD' ? 'Дефрагментація: файли лежатимуть підряд. Від хвилин до годин.' : 'Windows сама вибере спосіб для цього диска.');
/** Рідкі дії сховано, щоб картка лишалася короткою. Відкрита лишається відкритою й після оновлення */
let opened = '';
function moreActs(v: Volume, again: () => void): HTMLElement {
  const act = (what: string, name = ''): Promise<void> => call('volume_act', { id: v.id, what, name });
  const jump = async (to: number): Promise<void> => {
    disks ??= await busy('Опитую диски…', () => call<Disk[]>('disks'), { delay: 300, stop: false });
    chosen = disks.find((d) => d.n === v.disk)?.key ?? '';
    openDisks(to);
  };
  const d = el('details', 'volume-more', el('summary', 'btn ghost', icon('chev', 14), 'Ще'), el('div', 'volume-acts',
    btn('Виміряти швидкість', 'soft', () => speedTest(v), 'Читання й запис, до хвилини'),
    btn('Що займає місце', 'soft', () => whatTakes(v), 'Найбільші теки й файли в корені диска'),
    btn('Здоровʼя', 'soft', () => jump(1), 'Стан накопичувача, на якому лежить цей том'),
    btn('Поверхня', 'soft', () => jump(2), 'Пошук нечитних місць'),
    btn('Відкрити', 'soft', () => act('open'), 'У Провіднику'),
    btn('Перейменувати', 'soft', async () => {
      const a = await ask({ title: `Назва диска ${v.id}:`, text: v.fs === 'NTFS' ? 'До 32 знаків. Файли не змінюються.' : 'До 11 знаків. Файли не змінюються.', buttons: ['Зберегти', 'Скасувати'], input: v.label });
      if (a.n !== 0 || a.pass.trim() === v.label) return;
      await act('rename', a.pass);
      again();
      showBar('Диск перейменовано.');
    }),
    v.usb && !v.system ? btn('Безпечно витягти', 'soft', async () => {
      await busy('Дописую й відʼєдную', () => act('eject'), { stop: false });
      disks = null;
      again();
      showBar('Диск можна відʼєднати від компʼютера.');
    }) : null,
    v.system ? null : btn('Форматувати…', 'bad', async () => {
      if (!(await yes({ title: `Форматувати диск ${v.id}:?`, text: `${volName(v)}, зайнято ${size(v.size - v.free)}.\n\nФорматування стирає все на диску. Відкриється вікно самої Windows: там вибирають файлову систему, і почнеться воно лише після вашого «Почати».`, buttons: ['Відкрити вікно', 'Скасувати'], danger: true }))) return;
      await busy('Відкрито вікно Windows', () => act('format'), { stop: false, sub: 'Закрийте його, коли закінчите.' });
      again();
    })));
  d.open = opened === v.id;
  d.addEventListener('toggle', () => { opened = d.open ? v.id : opened === v.id ? '' : opened; });
  return d;
}
async function speedTest(v: Volume): Promise<void> {
  const r = await busy(`Міряю швидкість диска ${v.id}:`, () => call<{ read: number; write: number; read4: number; write4: number }>('volume_speed', { id: v.id }), { sub: 'Тимчасовий файл зникне сам.' });
  const best = Math.max(r.read, r.write, 1);
  const line = (name: string, n: number, desc: string): HTMLElement => el('div', 'row speed', el('div', 'row-text', el('div', 'row-name', name), el('div', 'row-desc', desc), meter(n / best, name, 'blue')), el('strong', '', `${size(n)}/с`));
  // Межі грубі: лише щоб зрозуміти, чи це схоже на норму
  const mb = r.read / 1048576;
  const word = v.kind === 'SSD' && v.usb ? (mb > 300 ? 'Для диска через USB це добре.' : mb > 60 ? 'Повільнувато для SSD: перевірте кабель і чи порт USB 3.' : 'Схоже на порт USB 2: переставте в інший.') : v.kind === 'SSD' ? (mb > 400 ? 'Для SSD це добре.' : 'Повільно для SSD: можливо, диск заповнений або зайнятий.') : v.kind === 'HDD' ? (mb > 80 ? 'Для HDD це добре.' : 'Повільно для HDD: перевірте здоровʼя й поверхню.') : '';
  await ask({ title: `Швидкість диска ${v.id}:`, text: word, buttons: ['Зрозуміло'], rows: [line('Читання', r.read, 'великі файли'), line('Запис', r.write, 'великі файли'), line('Читання врозкид', r.read4, 'шматки по 4 КБ: запуск програм'), line('Запис урозкид', r.write4, 'шматки по 4 КБ: робота програм')] });
}
async function whatTakes(v: Volume): Promise<void> {
  const r = await busy(`Рахую, що на диску ${v.id}:`, () => call<[string, string, number][]>('volume_space', { id: v.id }));
  await ask({ title: `Що займає місце на ${v.id}:`, text: r.length ? '' : 'Диск порожній.', buttons: ['Закрити'], rows: r.map(([p, n, part]) => el('div', 'row speed', el('div', 'row-text', raw(p, 'row-name'), meter(part, p, 'blue')), el('strong', '', n))) });
}
async function fixVolume(v: Volume): Promise<void> {
  const text = v.system
    ? 'Відкриється вікно Windows. Диск із самою Windows зайнятий, тож вона може запропонувати зробити це під час перезавантаження: відповісте там само.\n\nСпершу скопіюйте найважливіше на інший диск.'
    : 'Відкриється вікно Windows. На час виправлення диск стане недоступним: закрийте з нього всі файли.\n\nСпершу скопіюйте найважливіше на інший диск.';
  if (!(await yes({ title: `Виправити диск ${v.id}:?`, text, buttons: ['Виправити', 'Скасувати'], danger: true }))) return;
  await call('volume_fix', { id: v.id });
  showBar('Виправлення йде в окремому вікні. Коли завершиться, натисніть «Оновити».');
}
async function reports(r: Report[], v: Volume[], what: 'check' | 'optimize'): Promise<void> {
  const name = (id: string): string => { const x = v.find((y) => y.id === id); return x ? volName(x) : id; };
  const good = r.every((x) => x.mark === 'good');
  if (good && what === 'optimize') return showBar(`${r.map((x) => `${x.id}: ${x.text}`).join('. ')}.${r.length < v.length ? ' Решту скасовано.' : ''}`);
  const word: Record<string, string> = { good: 'добре', care: 'увага', risk: 'погано' };
  const rows = r.map((x) => {
    const e = row({ name: name(x.id), desc: x.text, info: word[x.mark] ?? '', tint: x.mark });
    if (!x.words) return e;
    return el('div', '', e, el('details', 'words', el('summary', 'btn ghost', icon('chev', 14), 'Що сказала Windows'), el('pre', '', x.words)));
  });
  const bad = v.find((x) => r.some((y) => y.id === x.id && y.fix));
  const a = await ask({ title: good ? 'Диски справні' : 'Є на що зважити', text: r.length < v.length ? 'Решту скасовано.' : '', buttons: bad ? [`Виправити ${bad.id}:`, 'Закрити'] : ['Закрити'], rows });
  if (bad && a.n === 0) await fixVolume(bad);
}

// ---------- Здоровʼя ----------
const NONE = 'немає даних';
const num = (n: number): string => n.toLocaleString('uk');
function days(hours: number): string {
  const d = Math.round(hours / 24);
  return d < 60 ? `разом ${d} діб` : d < 730 ? `разом ${Math.round(d / 30.4)} міс.` : `разом ${(d / 365).toFixed(1).replace('.', ',')} р.`;
}
/** Скільки ще вистачить ресурсу, якщо писати так само, як досі */
function forecast(d: Disk): string {
  const p = d.past ?? [];
  const a = p[0];
  const b = p.at(-1);
  if (d.life === null || !d.hours) return '';
  if (a && b && b.w > a.w) {
    const gap = (Date.parse(b.t) - Date.parse(a.t)) / 864e5;
    if (gap >= 7) return `за добу пише ${size((b.w - a.w) / gap)}`;
  }
  const worn = 100 - d.life;
  const left = worn > 0 ? (d.hours * d.life) / worn / 8766 : 99;
  return left > 20 ? 'вистачить на роки' : `за такого темпу ще років: ${left.toFixed(1).replace('.', ',')}`;
}
function health(d: Disk): HTMLElement {
  const word = d.mark === 'good' ? 'Справний' : d.mark === 'care' ? 'Потребує уваги' : 'Може відмовити';
  const line = [d.kind, d.bus, d.size_t, d.serial && `№ ${d.serial}`, d.firmware && `прошивка ${d.firmware}`].filter(Boolean).join(' · ');
  const score = d.score ?? null;
  const x = el('section', 'group disk', el('div', 'panel hero', ring(score, d.mark, `Здоровʼя диска ${d.name}: ${score ?? NONE}`), el('div', 'row-text', el('h2', '', d.name), el('p', 'dim', line), el('p', `verdict ${d.mark}`, score === null ? `${word}, але сам диск подробиць не дає` : word)), btn('Перевірити поверхню', 'soft', () => { chosen = d.key ?? ''; openDisks(2); })));
  if (d.why.length) x.append(el('div', 'panel', ...d.why.map((w) => el('div', 'row fact', el('span', `spot ${w.mark}`), el('div', 'row-text', el('div', 'row-name', w.what), el('div', 'row-desc', w.act))))));
  const hot = d.kind === 'SSD' ? [60, 70] : [45, 55];
  const ssd = d.kind === 'SSD' || d.life !== null;
  const bad = (d.moved ?? 0) + (d.pending ?? 0) + (d.lost ?? 0) + (d.errors ?? 0);
  const known = d.moved !== undefined || d.pending !== undefined || d.errors !== undefined;
  const box = [
    tile('Температура', d.temp ? `${d.temp} °C` : NONE, !d.temp ? 'датчик не відповідає' : d.temp < hot[0]! ? 'у нормі' : d.temp < hot[1]! ? 'теплуватий' : 'гарячий').box,
    ssd ? tile('Залишок ресурсу', d.life !== null ? `${d.life}%` : NONE, d.life !== null ? forecast(d) : 'диск його не повідомляє').box : tile('Погані сектори', known ? num(bad) : NONE, known ? (bad ? 'замінені, ненадійні й нечитні' : 'жодного') : 'диск їх не повідомляє').box,
    tile('Працював', d.hours !== null ? `${num(d.hours)} год` : NONE, d.hours ? days(d.hours) : 'лічильника немає').box,
    tile(d.written_t ? 'Записано' : 'Увімкнень', d.written_t || (d.starts ? num(d.starts) : NONE), d.written_t ? (d.read_t ? `прочитано ${d.read_t}` : 'за весь час') : d.starts ? 'за весь час' : 'лічильника немає').box,
  ];
  x.append(el('div', 'grid four', ...box));
  const more: [string, string][] = [];
  const put = (k: string, v: number | null | undefined): void => void (v !== null && v !== undefined && more.push([k, num(v)]));
  put('Увімкнень', d.starts);
  put('Раптових вимкнень', d.cuts);
  if (d.spare !== undefined) more.push(['Запасних блоків', `${d.spare}%`]);
  put('Невиправних помилок', d.errors);
  put('Замінених секторів', d.moved);
  put('Ненадійних секторів', d.pending);
  put('Нечитних секторів', d.lost);
  const kv = (k: string, v: string): HTMLElement => el('div', 'kv', el('span', 'dim', k), el('span', '', v));
  const past = d.past ?? [];
  if (past.length > 1) {
    const a = past[0]!;
    const b = past.at(-1)!;
    const worse = b.b - a.b;
    x.append(el('details', 'more', el('summary', 'btn ghost', icon('chev', 14), 'Як змінювався'), el('div', 'panel pad',
      el('div', 'score-head', el('span', 'dim', `${when(`${a.t} 00:00`).split(' о ')[0]} - ${when(`${b.t} 00:00`).split(' о ')[0]}`), el('span', 'legends', legend('green', 'Здоровʼя'), legend('gold', 'Температура'))),
      chart('Здоровʼя й температура за час спостереження', [{ tint: 'green', data: past.map((p) => p.s) }, { tint: 'gold', data: past.map((p) => p.c ?? null) }], { max: 100, cls: 'tall' }),
      el('p', 'dim', worse > 0 ? `Поганих секторів побільшало на ${num(worse)}. Якщо росте далі, диск час міняти.` : 'Поганих секторів не побільшало.'))));
  }
  if (more.length || d.attrs?.length) {
    const hex = (n: number): string => n.toString(16).toUpperCase().padStart(2, '0');
    x.append(el('details', 'more', el('summary', 'btn ghost', icon('chev', 14), 'Усі показники'), el('div', 'panel', ...more.map(([k, v]) => kv(k, v)), ...(d.attrs ?? []).map((a) => kv(`${hex(a.id)}  ${SMART[a.id] ?? `Параметр ${a.id}`}`, `${a.raw}   (зараз ${a.cur}, найгірше ${a.worst}${a.limit ? `, межа ${a.limit}` : ''})`)))));
  }
  return x;
}

// ---------- Поверхня ----------
interface SurfaceMap { key: string; mode: string; size: number; pos: number; cells: number[]; slow: number; bad: number; speed: number; line: number[]; left: number; done: boolean; on: boolean }
let chosen = '';
/** Дія з поверхнею, що триває: scan або erase */
let running: { key: string; stop: boolean; lost?: boolean } | null = null;
async function surfaceStop(): Promise<void> {
  if (!running) return;
  running.stop = true;
  await call('surface_stop');
  for (let i = 0; i < 100 && running; i++) await new Promise((r) => setTimeout(r, 100));
}
const clock = (s: number): string => (s <= 0 ? '…' : s < 60 ? `${s} с` : s < 3600 ? `${Math.round(s / 60)} хв` : `${Math.floor(s / 3600)} год ${Math.round((s % 3600) / 60)} хв`);
function surfaceBox(s: Shell, box: HTMLElement, list: Disk[]): void {
  const able = list.filter((d) => d.key);
  if (!able.length) return box.replaceChildren(note('Прочитати диски напряму не вдалося: перевіряти поверхню немає на чому.', 'gold'));
  const d = able.find((x) => x.key === (running?.key || chosen)) ?? able[0]!;
  chosen = d.key!;
  const again = (): void => void (nowPage() === 'disks' && tab === 2 && draw('disks'));
  const pick = select('Диск', able.map((x) => `${x.name}, ${x.size_t}`), able.indexOf(d), (i) => { chosen = able[i]!.key!; setTimeout(again); });
  pick.disabled = running !== null;
  const cells = el('div', 'map');
  const dots = Array.from({ length: 600 }, () => el('i'));
  cells.append(...dots);
  cells.setAttribute('role', 'img');
  cells.setAttribute('aria-label', 'Карта поверхні');
  const speed = tile('Швидкість', '…', '');
  const left = tile('Лишилося', '…', '');
  const slow = tile('Повільних місць', '0', 'читаються, але довго');
  const bad = tile('Нечитних секторів', '0', 'дані в них недоступні');
  const bar = meter(0, 'Скільки пройдено', 'blue');
  const line = el('div', 'line-box');
  const words = el('div', 'score-head', el('strong', '', ''), el('span', 'dim', ''));
  const board = el('div', '', el('div', 'panel pad', words, bar, cells, el('div', 'legends', legend('good', 'добре'), legend('care', 'повільно'), legend('gold', 'дуже повільно'), legend('risk', 'не читається')), line), el('div', 'grid four gap', speed.box, left.box, slow.box, bad.box));
  const acts = el('div', 'acts wrap');
  const after = el('div');
  const show = (m: SurfaceMap): void => {
    const mine = m.key === d.key && m.cells.length > 0;
    board.hidden = !mine;
    if (!mine) return;
    m.cells.forEach((v, i) => { const c = `c${v}`; if (dots[i]!.className !== c) dots[i]!.className = c; });
    const part = m.size ? m.pos / m.size : 0;
    bar.value = m.done ? 1 : part;
    const erase = m.mode === 'erase';
    words.firstElementChild!.textContent = m.done ? (erase ? 'Стерто' : 'Перевірено') : running ? (erase ? 'Стираю' : 'Перевіряю') : 'Зупинено';
    words.lastElementChild!.textContent = `${size(m.pos)} з ${size(m.size)}, ${Math.floor((m.done ? 1 : part) * 100)}%`;
    speed.value.textContent = m.speed ? `${size(m.speed)}/с` : '…';
    speed.sub.textContent = m.line.length > 1 ? `найменша ${Math.min(...m.line)} МБ/с` : '';
    left.value.textContent = m.done ? '0' : running ? clock(m.left) : '…';
    left.sub.textContent = m.done ? 'завершено' : '';
    slow.value.textContent = num(m.slow);
    bad.value.textContent = num(m.bad);
    line.replaceChildren(...(m.line.length > 2 ? [chart('Швидкість по ходу', [{ tint: 'blue', data: m.line }])] : []));
    after.replaceChildren(...((m.done || m.bad > 0) && !running && !erase ? [verdict(d, m, again)] : []));
  };
  const poll = async (): Promise<void> => {
    if (!s.live()) return;
    try {
      const m = await call<SurfaceMap>('surface_map');
      // Вікно перезавантажили посеред роботи: підхоплюємо її
      if (m.on && !running) {
        running = { key: m.key, stop: false, lost: true };
        return again();
      }
      if (!m.on && running?.lost) {
        running = null;
        return again();
      }
      show(m);
    } catch {
      // Наступна спроба за мить
    }
    if (running) setTimeout(() => void poll(), 700);
  };
  const start = (cmd: string, args: Record<string, unknown>, done: (r: unknown) => unknown): void => {
    const me = (running = { key: d.key!, stop: false });
    call<unknown>(cmd, { n: d.n, key: d.key, ...args }).then(
      (r) => { running = null; again(); return done(r); },
      async (e: unknown) => {
        running = null;
        again();
        if (me.stop || errText(e) === CANCELLED) showBar('Зупинено.');
        else await ask({ title: 'Не вийшло', text: errText(e), buttons: ['Зрозуміло'] });
      },
    );
    again();
  };
  if (running) acts.append(btn('Зупинити', 'ghost', () => surfaceStop()));
  else {
    acts.append(
      btn('Швидка перевірка', 'main', () => start('surface_scan', { quick: true }, () => showBar('Швидку перевірку завершено.')), '4000 проб по всьому диску, кілька хвилин'),
      btn('Повна перевірка', 'soft', () => start('surface_scan', { quick: false }, () => showBar('Повну перевірку завершено.')), 'Кожен сектор. Великий HDD може тривати годинами'),
    );
  }
  const danger = d.locked
    ? note(`Стерти чи лікувати цей диск не можна: ${d.locked}.`)
    : group('Стерти диск повністю', [row({ name: 'Записати нулі на весь диск', desc: 'Те саме, що робить HDD Low Level Format Tool: зникають усі розділи й файли, повернути їх не можна. Допомагає перед продажем або коли диск не форматується.' }, running ? null : btn('Стерти…', 'bad', () => eraseDisk(d, start)))]);
  box.replaceChildren(el('div', 'panel under', el('div', 'row scan', pick, el('div', 'row-text', el('div', 'row-desc', 'Перевірка лише читає: файли не змінюються, працювати можна далі.')), acts)), board, after, danger);
  board.hidden = true;
  void poll();
}
function verdict(d: Disk, m: SurfaceMap, again: () => void): HTMLElement {
  if (!m.bad) return note(m.slow ? `Нечитних секторів немає. Повільних місць: ${num(m.slow)}. Поодинокі не страшні, але якщо їх багато або стає більше, диск зношується.` : 'Поверхня чиста: усе читається з нормальною швидкістю.', m.slow > 50 ? 'gold' : 'green');
  const files = btn('Які файли постраждали', 'ghost', async () => {
    const list = await busy('Шукаю файли', () => call<string[]>('surface_victims', { n: d.n, key: d.key }), { stop: false });
    await ask({ title: list.length ? `Пошкоджені файли: ${list.length}` : 'Файлів у цих місцях не знайдено', text: list.length ? '' : 'Сектори лежать на вільному місці, або файлова система цього диска не каже, чиї вони.', buttons: ['Закрити'], rows: list.slice(0, 200).map((f) => row({ name: f, own: true })) });
  });
  if (d.locked) return note(`Нечитних секторів: ${num(m.bad)}. Спершу скопіюйте важливе. Цей диск зайнятий (${d.locked}), тож лікує його сама Windows під час перезавантаження: вкладка «Томи», «Виправити» або «Перевірити».`, 'red', files);
  return note(`Нечитних секторів: ${num(m.bad)}. Спершу скопіюйте з диска все важливе, потім можна спробувати лікувати.`, 'red', el('div', 'acts', files, btn('Полікувати…', 'bad', async () => {
    const w = await sure(d, 'Полікувати сектори?', `Нечитних секторів: ${num(m.bad)}. Кожен спробуємо прочитати ще вісім разів. Якщо вийде, дані збережуться, якщо ні, сектор буде заповнено нулями, і диск замінить його запасним.\n\nФайл, що лежав у такому секторі, лишиться пошкодженим. На час лікування диск відʼєднається.`, 'Полікувати');
    if (!w) return;
    const r = await busy('Лікую сектори', () => call<{ saved: number; fixed: number; dead: number }>('surface_heal', { n: d.n, key: d.key, word: w }));
    disks = null;
    again();
    await ask({ title: r.dead ? 'Полікувалося не все' : 'Сектори полікувано', text: `Дані врятовано: ${r.saved}\nПрацює знову, але дані втрачено: ${r.fixed}\nНе піддалося: ${r.dead}${r.dead ? '\n\nЗапасні сектори, схоже, закінчилися. Цей диск треба міняти.' : '\n\nПеревірте поверхню ще раз за кілька днів: якщо зʼявляться нові, диск час міняти.'}`, buttons: ['Зрозуміло'] });
  })));
}
/** Підтвердження, яке не натиснеш випадково: треба ввести назву диска */
async function sure(d: Disk, title: string, text: string, yesText: string): Promise<string> {
  const a = await ask({ title, text: `${d.name}, ${d.size_t}\n\n${text}\n\nЩоб підтвердити, введіть назву диска:`, buttons: [yesText, 'Скасувати'], danger: true, word: d.name });
  return a.n === 0 ? a.pass : '';
}
async function eraseDisk(d: Disk, start: (cmd: string, args: Record<string, unknown>, done: (r: unknown) => unknown) => void): Promise<void> {
  const vols = (await call<{ list: (Volume & { disk?: number })[] }>('volumes')).list.filter((v) => v.disk === d.n);
  const on = vols.length ? `На диску зараз: ${vols.map((v) => `${volName(v)}, зайнято ${size(v.size - v.free)}`).join('; ')}.` : 'Томів із літерами на диску немає.';
  const a = await ask({ title: 'Як стерти?', text: `${d.name}, ${d.size_t}\n${on}\n\nПовне: нулі на кожен сектор, відновити нічого не вийде. ${d.kind === 'HDD' ? 'Від кількох годин.' : 'Для SSD це ще й один повний цикл зносу.'}\n\nШвидке: лише початок і кінець диска. Секунди, але файли ще можна відновити.`, buttons: ['Повне', 'Швидке', 'Скасувати'], danger: true });
  if (a.n !== 0 && a.n !== 1) return;
  const quick = a.n === 1;
  const w = await sure(d, quick ? 'Стерти швидко?' : 'Стерти повністю?', `${on} Усе це зникне, і повернути його програма не зможе.`, 'Стерти');
  if (!w) return;
  start('surface_erase', { quick, word: w }, async (r) => {
    const e = r as { failed: number; clean: boolean };
    disks = null;
    await ask({ title: e.failed ? 'Стерто не все' : 'Диск стерто', text: e.failed ? `Не прийняли запис секторів: ${num(e.failed)}. Диск несправний, його краще замінити.` : `${e.clean ? 'Вибіркова перевірка: скрізь нулі.' : 'Перевірка знайшла місця, де нулів немає: диск відповідає не те, що записано.'}\n\nЩоб користуватися диском далі, створіть на ньому том у «Керуванні дисками» Windows.`, buttons: ['Зрозуміло'] });
  });
}
