// Сторінки. Кожна малює себе сама; відповідь, що прийшла після переходу на іншу сторінку, відкидається.
import { ask, btn, busy, byId, call, check, el, errText, group, groupBy, icon, meter, need, note, picture, row, safe, segment, select, showBar, size, tile, toggle, when, yes, type Check } from './ui.js';
import { apply, catName, counts, drift, extra, forgetRows, runTool, S, setMany, showPlan, tweakRow, usePoint, type After, type Opts, type Tool, type Tweak } from './state.js';
import { movePage, startRestore } from './move.js';

let page = '';
let turn = 0;
export const nowPage = (): string => page;
interface Shell {
  key: string;
  body: HTMLElement;
  /** Чи ця сторінка ще на екрані */
  live(): boolean;
  acts(...b: HTMLElement[]): void;
  sub(t: string): void;
}
function shell(key: string, title: string, sub: string): Shell {
  const mine = ++turn;
  if (page !== key) byId('scroll').scrollTop = 0;
  page = key;
  forgetRows();
  byId('title').textContent = title;
  byId('sub').textContent = sub;
  byId('page-acts').replaceChildren();
  const body = byId('page');
  body.replaceChildren();
  return {
    key,
    body,
    live: () => mine === turn,
    acts: (...b) => mine === turn && byId('page-acts').replaceChildren(...b),
    sub: (t) => void (mine === turn && (byId('sub').textContent = t)),
  };
}
const wait = (s: Shell, t: string): void => s.body.replaceChildren(el('p', 'dim', t));

export const NAV: [string, string, string?][] = [
  ['home', 'Огляд', 'home'],
  ['', 'Налаштування'],
  ['privacy', 'Приватність', 'eye'],
  ['perf', 'Швидкодія', 'bolt'],
  ['net', 'Інтернет', 'net'],
  ['look', 'Вигляд', 'look'],
  ['system', 'Система', 'sys'],
  ['guard', 'Захист', 'shield'],
  ['services', 'Служби', 'svc'],
  ['', 'Лад'],
  ['clean', 'Очищення', 'clean'],
  ['apps', 'Програми', 'apps'],
  ['startup', 'Автозавантаження', 'start'],
  ['menu', 'Меню правої кнопки', 'menu'],
  ['', 'Компʼютер'],
  ['disks', 'Диски', 'disk'],
  ['tools', 'Інструменти', 'tools'],
  ['info', 'Відомості', 'info'],
  ['', ''],
  ['back', 'Мої зміни', 'undo'],
  ['move', 'Перенесення', 'move'],
];
export function open(key: string): void {
  (byId('find') as HTMLInputElement).value = '';
  if (page !== key) filter = 0;
  draw(key);
}
export function draw(key: string): void {
  const f: Record<string, () => unknown> = { home, clean: cleanPage, apps: appsPage, startup: startupPage, disks: disksPage, menu: menuPage, tools: toolsPage, info: infoPage, back: backPage, move: () => movePage(shell('move', 'Перенесення', 'Один файл, з якого після перевстановлення Windows усе стане таким, як зараз.')) };
  const r = (f[key] ?? (() => tweakPage(key)))();
  if (r instanceof Promise) {
    r.catch((e: unknown) => {
      if (page === key) byId('page').replaceChildren(note(`Не вийшло: ${errText(e)}`, 'red'), btn('Спробувати ще раз', 'ghost', () => draw(key)));
    });
  }
  mark();
}
export function mark(): void {
  for (const b of document.querySelectorAll<HTMLElement>('#nav button')) {
    const on = b.dataset['key'] === page;
    b.classList.toggle('on', on);
    if (on) {
      b.setAttribute('aria-current', 'page');
      b.scrollIntoView({ block: 'nearest' });
    }
    else b.removeAttribute('aria-current');
  }
}
export function updateCounts(): void {
  for (const b of document.querySelectorAll<HTMLElement>('#nav button')) {
    const c = S.tweaks.filter((t) => t.cat === b.dataset['key']);
    if (c.length) b.lastElementChild!.textContent = `${c.filter((t) => t.st === 'on').length} з ${c.length}`;
  }
  if (S.cats.some((c) => c[0] === page)) tweakHead(page);
}

// ---------- Огляд ----------
let tiles: Record<'cpu' | 'mem' | 'disk' | 'run', ReturnType<typeof tile>> | null = null;
export interface Live {
  cpu: number | null;
  mem_all: string;
  mem_used: string;
  disk_free: string;
  disk_all: string;
}
export function showLive(l: Live): void {
  if (page !== 'home' || !tiles) return;
  if (l.cpu !== null) tiles.cpu.value.textContent = `${l.cpu}%`;
  tiles.cpu.sub.textContent = extra.cpu;
  tiles.mem.value.textContent = l.mem_used;
  tiles.mem.sub.textContent = `зайнято з ${l.mem_all}`;
  tiles.disk.value.textContent = l.disk_free;
  tiles.disk.sub.textContent = `вільно з ${l.disk_all}`;
  if (extra.run >= 0) {
    tiles.run.value.textContent = String(extra.run);
    tiles.run.sub.textContent = 'стартує з Windows';
  }
}
function score(cat: string, cls: string): HTMLElement {
  const rec = S.tweaks.filter((t) => t.cat === cat && t.rec && !extra.skip.has(t.id));
  const on = rec.filter((t) => t.st === 'on').length;
  const bar = el('progress', cls);
  bar.max = Math.max(1, rec.length);
  bar.value = rec.length ? on : 1;
  bar.setAttribute('aria-label', catName(cat));
  const b = el('button', 'tile', el('div', 'score-head', el('strong', '', catName(cat)), el('span', 'dim', `${on} з ${rec.length}`)), bar, el('div', 'dim', on === rec.length ? 'Усе, що радимо, увімкнено' : `Можна поліпшити: ${rec.length - on}`));
  b.addEventListener('click', () => void safe(() => open(cat)));
  return b;
}
function home(): void {
  const s = shell('home', 'Огляд', 'Оберіть готовий набір або пройдіться сторінками ліворуч. Кожну зміну можна повернути.');
  const out: HTMLElement[] = [];
  const d = drift();
  if (d.length) {
    const names = d.slice(0, 3).map((t) => `«${t.name}»`).join(', ');
    out.push(note(`Windows скинула ваших налаштувань: ${d.length}. Так буває після великих оновлень. ${names}${d.length > 3 ? ' та інші' : ''}.`, 'gold', btn('Увімкнути знову', 'soft', () => showPlan('Те, що скинула Windows', 'Ви це вмикали, а зараз воно вимкнене.', drift()).then(home))));
  }
  if (S.found) {
    out.push(note(`Поруч із програмою є збереження: ${S.found}.`, 'gold', btn('Відновити', 'soft', () => { S.found = null; return startRestore('found'); })));
  } else if (S.opts.dirty >= 5) {
    out.push(note(`Незбережених змін: ${S.opts.dirty}. Збережіть усе в один файл, і після перевстановлення Windows не доведеться налаштовувати заново.`, '', btn('Зберегти', 'soft', () => open('move'))));
  }
  if (S.oldmenu.length) {
    out.push(note('У меню правої кнопки лишилися пункти від WinTweaker 1.5. Файл із хитрою назвою може виконати через них чужу команду. Заміна робить те саме, але безпечно.', 'gold', btn('Замінити', 'soft', async () => {
      await setMany(S.tweaks.filter((t) => S.oldmenu.includes(t.id)), true, 'Замінюю пункти меню');
      S.oldmenu = S.tweaks.filter((t) => S.oldmenu.includes(t.id) && t.st !== 'on').map((t) => t.id);
      if (page === 'home') home();
    })));
  }
  if (S.returned.length) {
    const names = S.returned.map((a) => `«${a.name}»`).join(', ');
    out.push(note(`Windows повернула прибрані вами застосунки: ${names}.`, 'gold', el('div', 'acts', btn('Лишити', 'ghost', async () => { await call('returned_keep'); S.returned = []; home(); }), btn('Прибрати знову', 'soft', async () => {
      const ids = new Set(S.returned.map((a) => a.id));
      const list = (await busy('Складаю список', () => storeApps(), { stop: false })).filter((a) => ids.has(a.id));
      if (list.length) await dropStore(list, true);
      S.returned = [];
      if (page === 'home') home();
    }))));
  }
  if (S.note) out.push(note(S.note, 'red'));
  if (S.dropped.length) out.push(note(`Частину записів про зміни пошкоджено, їх пропущено: ${S.dropped.join(', ')}.`, 'gold'));
  if (S.moved) out.push(note(`Теку даних WinTweakOptimizer створив не адміністратор, тож її вмісту не можна довіряти. Її відкладено сюди: ${S.moved}. Почато нову, записів про попередні зміни в ній немає.`, 'gold'));
  if (S.other) out.push(note('Права адміністратора дав інший обліковий запис. Налаштування все одно застосуються до вас, файли й теки теж ваші. Застосунки зі Store та кеш winget бачить лише той, хто дав права.', 'gold'));
  out.push(el('div', 'grid three', score('privacy', 'green'), score('perf', 'blue'), score('guard', 'yellow')));
  const kits = S.kits.map(([id, name, ic, desc]) => {
    const mine = S.tweaks.filter((t) => t.kits.includes(id));
    const left = mine.filter((t) => t.st !== 'on' && !extra.skip.has(t.id)).length;
    const b = el('button', 'tile kit', icon(ic, 24), el('strong', '', name), el('span', 'dim', desc), el('strong', left ? 'left' : 'left done', left ? `Змінити: ${left}` : 'Уже ввімкнено'));
    if (id === 'max') b.classList.add('hot');
    b.addEventListener('click', () => void safe(async () => {
      await showPlan(name, `${desc}\nЗніміть галочку з того, чого не хочете. Усе можна повернути на сторінці «Мої зміни».`, mine);
      if (page === 'home') home();
    }));
    return b;
  });
  out.push(el('section', 'group', el('h2', '', 'Готові набори'), el('p', 'note-line', 'Спершу покажемо список: у ньому можна зняти зайве.'), el('div', 'grid four', ...kits)));
  out.push(el('section', 'group', el('h2', '', 'Профіль'), el('div', 'panel', row({ name: S.opts.focus ? 'Зараз: гра' : 'Зараз: звичайний', desc: S.opts.focus ? 'Живлення на повну, сповіщення мовчать, запис гри у фоні вимкнено. «Звичайний» поверне рівно те, що змінилося.' : '«Гра» на час гри вмикає найвищу продуктивність і приглушує сповіщення. Діє одразу, без перезавантаження.' }, segment(['Звичайний', 'Гра'], S.opts.focus ? 1 : 0, async (i) => {
    if (Boolean(i) === S.opts.focus) return;
    const a = await busy(i ? 'Готую до гри' : 'Повертаю звичайний', () => call<After>('focus_set', { on: Boolean(i) }), { stop: false });
    apply(a);
    if (page === 'home') home();
    if (a.bad.length) await ask({ title: 'Змінилося не все', text: a.bad.map((b) => b[1]).join('\n'), buttons: ['Зрозуміло'] });
    showBar(i ? 'Профіль «Гра». Після гри поверніть «Звичайний».' : 'Профіль «Звичайний»: усе, як було.');
  })))));
  tiles = { cpu: tile('Процесор', '…', extra.cpu), mem: tile('Памʼять', '…', ''), disk: tile(`Диск ${S.drive}`, '…', '', () => open('clean')), run: tile('Автозавантаження', extra.run >= 0 ? String(extra.run) : '…', 'стартує з Windows', () => open('startup')) };
  out.push(el('section', 'group', el('h2', '', 'Компʼютер зараз'), el('div', 'grid four', tiles.cpu.box, tiles.mem.box, tiles.disk.box, tiles.run.box)));
  s.body.replaceChildren(...out);
  void call<{ live: Live }>('now').then((n) => showLive(n.live)).catch(() => {});
}

// ---------- Налаштування ----------
let filter = 0;
const passes = (t: Tweak): boolean => (filter === 1 ? t.rec : filter === 2 ? t.st !== 'off' : filter === 3 ? t.st !== 'on' : true);
function tweakHead(cat: string): void {
  const all = S.tweaks.filter((t) => t.cat === cat);
  byId('sub').textContent = `${S.cats.find((c) => c[0] === cat)?.[2] ?? ''} Увімкнено ${all.filter((t) => t.st === 'on').length} з ${all.length}.`;
  const rec = all.filter((t) => t.rec);
  const left = rec.filter((t) => t.st !== 'on' && !extra.skip.has(t.id)).length;
  byId('page-acts').replaceChildren(...(left ? [btn(`Увімкнути те, що радимо: ${left}`, 'main', () => showPlan(catName(cat), 'Те, що радимо майже всім: без утрати корисного.', rec))] : []));
}
const groups = (list: Tweak[], key: (t: Tweak) => string): HTMLElement[] => groupBy(list, key).map(([g, l]) => group(g, l.map(tweakRow)));
function tweakPage(cat: string): void {
  const s = shell(cat, catName(cat), '');
  tweakHead(cat);
  const list = S.tweaks.filter((t) => t.cat === cat && passes(t));
  s.body.append(segment(['Усі', 'Радимо', 'Увімкнені', 'Невімкнені'], filter, (i) => { filter = i; draw(cat); }));
  if (cat === 'net' && filter === 0) {
    const box = el('div', '', el('p', 'dim', 'Дивлюся DNS…'));
    s.body.append(group('Перевірити', S.tools.filter((t) => t.grp === 'net').map(toolRow)), box);
    s.body.append(note('Жодне з цих налаштувань не ховає вашої IP-адреси: сайти й провайдер її бачать. Справжню анонімність дають VPN або Tor. Те, що тут, прибирає зайві сліди, які лишає сама Windows.'));
    void dnsBox(box);
  }
  if (cat === 'look' && filter === 0) {
    const box = el('div');
    s.body.append(box);
    void choiceBox(box);
  }
  if (cat === 'system' && filter === 0) {
    const box = el('div');
    s.body.append(box);
    void pauseBox(box);
  }
  s.body.append(...(list.length ? groups(list, (t) => t.grp) : [el('p', 'dim', 'За цим фільтром нічого немає.')]));
}
interface Choice { id: string; name: string; desc: string; options: string[]; now: number }
async function choiceBox(box: HTMLElement): Promise<void> {
  try {
    const all = await call<Choice[]>('choices');
    if (!all.length) return;
    box.replaceChildren(group('Пуск і панель завдань: як вам зручно', all.map((c) => row({ name: c.name, desc: c.desc }, select(c.name, c.options, c.now, async (i) => {
      S.opts = await call<Opts>('choice_set', { id: c.id, n: i });
      need.explorer = true;
      showBar(`${c.name}: ${c.options[i]!.toLowerCase()}. Видно після перезапуску Провідника.`);
    })))));
  } catch (e) {
    box.replaceChildren(note(errText(e), 'gold'));
  }
}
const PAUSE = [0, 7, 14, 35, 90];
async function pauseBox(box: HTMLElement): Promise<void> {
  try {
    const till = await call<string>('pause_get');
    const desc = till ? `Діє до ${when(`${till} 00:00`).slice(0, 10)}. Потім Windows оновиться сама.` : 'Коли зараз не до них. Ціна: на цей час немає й виправлень безпеки, тож довгу паузу ставте лише за потреби.';
    const set = async (i: number): Promise<void> => {
      S.opts = await busy('Міняю паузу', () => call<Opts>('pause_set', { days: PAUSE[i] }), { delay: 400, stop: false });
      await pauseBox(box);
      showBar(i ? `Оновлення призупинено на ${PAUSE[i]} днів.` : 'Паузу знято: Windows оновлюється, як звичайно.');
    };
    box.replaceChildren(group('Пауза оновлень', [row({ name: till ? 'Оновлення призупинено' : 'Призупинити оновлення Windows', desc, tag: till ? ['має ціну', 'care'] : undefined }, ...(till ? [btn('Зняти паузу', 'soft', () => set(0))] : [segment(['7 днів', '14', '35', '90'], -1, (i) => set(i + 1))]))]));
  } catch (e) {
    box.replaceChildren(note(errText(e), 'gold'));
  }
}
interface DnsRows { kits: { id: string; name: string; desc: string }[]; cur: string; doh: boolean; any: boolean; own: string }
async function dnsBox(box: HTMLElement): Promise<void> {
  try {
    const r = await call<DnsRows>('dns_rows');
    if (!r.any) return box.replaceChildren(note('Мережі зараз немає, тож DNS не показано.'));
    const rows = r.kits.map((k) => {
      const now = k.id === r.cur;
      const plain = now && k.id !== 'auto' && S.win11 && !r.doh;
      const info = !now ? '' : k.id === 'auto' || !S.win11 ? 'зараз' : r.doh ? 'зараз, шифровано' : 'зараз, без шифрування';
      return row({ name: k.name, desc: k.desc, info, tint: plain ? 'care' : 'good' }, (!now || plain) && btn(plain ? 'Зашифрувати' : 'Вибрати', 'soft', () => setDns(k.id, k.name)));
    });
    if (r.own) rows.unshift(row({ name: 'Власні адреси', desc: r.own, info: r.doh ? 'зараз, шифровано' : 'зараз', tint: 'good' }));
    if (S.opts.dns) rows.push(row({ name: 'Як було до WinTweakOptimizer', desc: 'Адреси, що стояли перед першою зміною' }, btn('Повернути', 'soft', () => setDns('back', 'як було'))));
    box.replaceChildren(group('DNS: хто підказує адреси сайтів', rows, S.win11 ? 'Якщо вибрати набір нижче, запити підуть зашифровано: провайдер не прочитає в них назв сайтів. Діє для всіх підʼєднаних мереж. Із VPN чи домашнім блокувальником лишіть «Як дає мережа».' : 'Діє для всіх підʼєднаних мереж. Шифрування DNS є лише у Windows 11.'));
  } catch (e) {
    box.replaceChildren(note(`DNS прочитати не вдалося: ${errText(e)}`, 'gold'));
  }
}
async function setDns(id: string, name: string): Promise<void> {
  S.opts = await busy('Міняю DNS', () => call('dns_set', { id }), { stop: false });
  if (page === 'net' || page === 'back') draw(page);
  showBar(`DNS: ${name}. Якщо сайти не відкриваються, виберіть «Як дає мережа».`);
}

// ---------- Інструменти ----------
const toolRow = (t: Tool): HTMLElement => {
  const own: Record<string, () => Promise<void>> = { netcheck: netCheck, dnsrace: dnsRace, olddrv: oldDrivers, chkdsk: async () => open('disks'), wake: wakeUp };
  return row({ name: t.name, desc: t.desc }, btn(t.btn, 'soft', own[t.id] ?? (() => runTool(t))));
};
function toolsPage(): void {
  const s = shell('tools', 'Інструменти', 'Разові дії: полагодити, перевірити, зберегти.');
  s.body.append(...groupBy(S.tools.filter((t) => t.grp !== 'net'), (t) => t.grp).map(([g, l]) => group(g, l.map(toolRow))));
}
interface Wake { on: string[]; off: string[]; last: string; timers: string; busy: string }
async function wakeUp(): Promise<void> {
  const w = await busy('Питаю Windows', () => call<Wake>('wake_get'), { stop: false, delay: 200 });
  const sw = (name: string, on: boolean): HTMLElement => {
    let now = on;
    // Вікно вже відкрите, тож черги `safe` тут немає: помилку показуємо поруч
    const info = el('span', 'row-info risk');
    const b = el('button', 'switch', el('span', 'knob'));
    b.type = 'button';
    b.setAttribute('role', 'switch');
    b.setAttribute('aria-label', name);
    b.setAttribute('aria-checked', String(now));
    b.addEventListener('click', () => {
      b.disabled = true;
      call<Opts>('wake_set', { name, allow: !now }).then((o) => { S.opts = o; now = !now; b.setAttribute('aria-checked', String(now)); info.textContent = ''; }).catch((e: unknown) => { info.textContent = errText(e); }).finally(() => { b.disabled = false; });
    });
    return el('div', 'row', el('div', 'row-text', el('div', 'row-name', name)), info, b);
  };
  const rows = [...w.on.map((d) => sw(d, true)), ...w.off.map((d) => sw(d, false))];
  const raw = (title: string, t: string): HTMLElement => el('details', 'words', el('summary', 'btn ghost', icon('chev', 14), title), el('pre', '', t || 'Windows нічого не відповіла.'));
  await ask({ title: 'Що будить компʼютер', text: rows.length ? 'Увімкнений перемикач: пристрою дозволено будити ПК зі сну. Вимкніть зайве, найчастіше це миша або мережева карта. Клавіатуру краще лишити.' : 'Жодному пристрою не дозволено будити ПК.', buttons: ['Закрити'], rows: [...rows, raw('Що розбудило востаннє', w.last), raw('Таймери, які розбудять самі', w.timers), raw('Хто зараз не дає заснути', w.busy)] });
}
async function netCheck(): Promise<void> {
  const r = await busy('Перевіряю звʼязок', () => call<{ k: string; v: string; t: string }[]>('net_check'), { sub: 'Роутер, інтернет, DNS, проксі. Секунд десять.' });
  const bad = r.filter((x) => x.t === 'risk').map((x) => x.k);
  const say = bad.includes('До роутера')
    ? 'Слабке місце між вами й роутером: підійдіть ближче, спробуйте кабель або інший канал Wi-Fi.'
    : bad.includes('До інтернету')
      ? 'До роутера добре, далі погано: справа в роутері або провайдері, налаштування Windows тут не допоможуть.'
      : bad.length
        ? 'Є проблема, вона позначена нижче.'
        : r.some((x) => x.t === 'care')
          ? 'Працює, але є що поліпшити.'
          : 'Усе гаразд.';
  const word: Record<string, string> = { good: 'добре', care: 'посередньо', risk: 'погано' };
  await ask({ title: 'Звʼязок', text: say, buttons: ['Закрити'], rows: r.map((x) => row({ name: x.k, desc: x.v, info: word[x.t] ?? '', tint: x.t })) });
}
async function dnsRace(): Promise<void> {
  const r = await busy('Шукаю найшвидший DNS', () => call<{ id: string; name: string; ms: number | null; lost: number }[]>('dns_race'), { sub: 'По 15 запитів кожному.' });
  r.sort((a, b) => (a.ms ?? 9999) - (b.ms ?? 9999));
  const top = r.find((x) => x.ms !== null);
  if (!top) return void (await ask({ title: 'Жоден не відповів', text: 'Схоже, немає інтернету або мережа перехоплює DNS.', buttons: ['Закрити'] }));
  const rows = r.map((x) => row({ name: x.name, desc: x.lost ? `Без відповіді: ${x.lost} з 15` : '', info: x.ms === null ? 'не відповідає' : `${x.ms} мс`, tint: x.ms === null ? 'risk' : x === top ? 'good' : '' }));
  const same = top.id === 'auto';
  const a = await ask({ title: `Найшвидший: ${top.name}`, text: 'Різниця менша за 10 мс непомітна. Тоді зважайте на інше: Quad9 відсіює шкідливе, AdGuard прибирає рекламу.', buttons: same ? ['Закрити'] : [`Поставити ${top.name}`, 'Нічого не міняти'], rows });
  if (a.n === 0 && !same) await setDns(top.id, top.name);
}
async function oldDrivers(): Promise<void> {
  const r = await busy('Шукаю старі драйвери', () => call<{ id: string; name: string; desc: string; info: string }[]>('drivers_find'));
  if (!r.length) return void (await ask({ title: 'Старих драйверів немає', text: 'Для кожного пристрою лежить лише один драйвер.', buttons: ['Добре'] }));
  const rows: [string, Check][] = r.map((d) => [d.id, check(d, true)]);
  const a = await ask({ title: `Старі драйвери: ${r.length}`, text: 'Для кожного з них уже є новіший. Перед видаленням копія ляже в «Документи», у теку «Старі драйвери». Без копії драйвер не видаляється.', buttons: ['Видалити вибрані', 'Скасувати'], rows: rows.map((x) => x[1].row), danger: true });
  const ids = rows.filter((x) => x[1].box.checked).map((x) => x[0]);
  if (a.n !== 0 || !ids.length) return;
  const [ok, used, nocopy] = await busy('Прибираю старі драйвери', () => call<[number, number, number]>('drivers_drop', { ids }));
  showBar(`Прибрано драйверів: ${ok}.${used ? ` Працюють, тож лишилися: ${used}.` : ''}${nocopy ? ` Без копії не чіпали: ${nocopy}.` : ''}`);
}

// ---------- Очищення ----------
const bytes = new Map<string, number>();
const picked = new Map<string, boolean>();
async function cleanPage(): Promise<void> {
  const s = shell('clean', 'Очищення', 'Лише те, що Windows і програми створять знову. Документи й паролі лишаються.');
  const rows = new Map<string, Check>();
  const chosen = (): string[] => S.clean.filter((t) => picked.get(t.id) ?? t.on).map((t) => t.id);
  const head = (): void => {
    const sum = chosen().reduce((n, id) => n + (bytes.get(id) ?? 0), 0);
    const go = btn(sum ? `Очистити ${size(sum)}` : 'Очистити', 'main', run);
    go.disabled = !chosen().length;
    s.acts(btn('Перерахувати', 'ghost', () => void again()), go);
  };
  const show = (): void => {
    for (const [id, c] of rows) c.info.textContent = bytes.has(id) ? (bytes.get(id) ? size(bytes.get(id)!) : 'порожньо') : '…';
    head();
  };
  const measure = async (): Promise<void> => {
    bytes.clear();
    show();
    const r = await call<Record<string, [number, string]>>('clean_measure');
    for (const [id, v] of Object.entries(r)) bytes.set(id, v[0]);
    if (s.live()) show();
  };
  // Рахує осторонь: натискати далі можна й тоді, коли розміри ще невідомі
  const again = (): Promise<void> => measure().catch((e: unknown) => showBar(`Порахувати не вдалося: ${errText(e)}`));
  const run = async (): Promise<void> => {
    const ids = chosen();
    if (ids.includes('recycle') && !(await yes({ title: 'Очистити й Кошик?', text: 'Файли з Кошика зникнуть назавжди, на всіх дисках. Решту вибраного теж буде очищено.', buttons: ['Очистити', 'Скасувати'], danger: true }))) return;
    const r = await busy('Очищення', () => call<{ sum: string; bad: string[] }>('clean_run', { ids }));
    if (r.bad.length) await ask({ title: 'Очищено не все', text: r.bad.join('\n'), buttons: ['Зрозуміло'] });
    showBar(`Звільнено ${r.sum}.`);
    void again();
  };
  for (const [g, l] of groupBy(S.clean, (t) => t.grp)) {
    s.body.append(group(g, l.map((t) => {
      const c = check({ name: t.name, desc: t.desc, info: '…' }, picked.get(t.id) ?? t.on, () => { picked.set(t.id, c.box.checked); head(); });
      rows.set(t.id, c);
      return c.row;
    })));
  }
  const auto = el('section', 'group', el('h2', '', 'Очищати самостійно'), el('p', 'note-line', 'Тихо, без вікна, о 12:00. Лише тимчасові файли, які не потрібні вже понад добу.'));
  s.body.append(auto);
  const days = ['off', 'week', 'day'];
  const drawAuto = (now: string): void => {
    auto.querySelector('.segment')?.remove();
    auto.append(segment(['Ні', 'Щонеділі', 'Щодня'], days.indexOf(now), async (i) => {
      await busy('Міняю розклад', () => call('autoclean_set', { when: days[i] }), { delay: 400, stop: false });
      drawAuto(days[i]!);
      showBar(i ? 'Самостійне очищення ввімкнено, о 12:00.' : 'Самостійне очищення вимкнено.');
    }));
  };
  void call<string>('autoclean_get').then((w) => s.live() && drawAuto(w)).catch((e: unknown) => auto.append(note(errText(e), 'gold')));
  show();
  if (!bytes.size) await again();
}

// ---------- Програми ----------
interface AppItem { id: string; kind: string; name: string; info: string; junk: boolean; broken: boolean }
interface Feature { id: string; name: string; desc: string; hint: string; on: boolean; wait: boolean }
let appKind = 0;
let appList: AppItem[] | null = null;
let feats: Feature[] | null = null;
let query = '';
const catalog = new Set<string>();
async function appsPage(): Promise<void> {
  const s = shell('apps', 'Програми', 'Усе встановлене: звичайні програми й застосунки з Microsoft Store.');
  const seg = segment(['Усі', 'Звичайні', 'Зі Store', 'Встановити', 'Оновлення', 'Компоненти Windows'], appKind, (i) => { appKind = i; draw('apps'); });
  const top = el('div', 'apps-top', seg);
  const body = el('div', '', el('p', 'dim', appKind === 5 ? 'Опитую Windows…' : 'Складаю список…'));
  s.body.append(top, body);
  if (appKind === 3) return catalogPage(s, body);
  if (appKind === 4) return updatesPage(s, body);
  if (appKind === 5) return featuresPage(s, body);
  if (!appList) appList = await call<AppItem[]>('apps_list');
  if (!s.live()) return;
  const junk = appList.filter((a) => a.junk);
  s.acts(btn('Оновити список', 'ghost', () => { appList = null; draw('apps'); }), ...(junk.length ? [btn(`Прибрати зайве: ${junk.length}`, 'main', () => dropJunk(junk))] : []));
  const q = el('input', 'field');
  q.type = 'search';
  q.placeholder = 'Знайти програму';
  q.setAttribute('aria-label', 'Знайти програму');
  q.value = query;
  const list = (): void => {
    const w = query.trim().toLowerCase();
    const show = appList!.filter((a) => (appKind === 0 || (appKind === 1) === (a.kind === 'win32')) && (!w || `${a.name} ${a.info}`.toLowerCase().includes(w)));
    body.replaceChildren(show.length ? group('', show.map((a) => row({ name: a.name, desc: a.info, tag: a.broken ? ['деінсталятора немає', 'care'] : a.junk ? ['можна прибрати', ''] : a.kind === 'store' ? ['Store', ''] : undefined }, btn(a.broken ? 'Прибрати' : 'Видалити', 'soft', () => dropApp(a))))) : el('p', 'dim', 'Нічого не знайдено.'));
  };
  q.addEventListener('input', () => { query = q.value; list(); });
  top.append(q);
  list();
}
async function dropApp(a: AppItem): Promise<void> {
  if (a.kind === 'store') {
    if (await yes({ title: `Видалити «${a.name}»?`, text: 'Дані застосунку теж зникнуть. Встановити знову можна з Microsoft Store.', buttons: ['Видалити', 'Скасувати'], danger: true })) await dropStore([a], false);
    return;
  }
  if (a.broken) {
    if (!(await yes({ title: `Прибрати «${a.name}»?`, text: 'Самої програми чи її деінсталятора вже немає, лишився запис. Пошукаємо, що ще по ній лишилося, і покажемо перелік.', buttons: ['Шукати', 'Скасувати'] }))) return;
    await call('app_left', { id: a.id });
    return leftovers();
  }
  const cmd = await call<string>('app_command', { id: a.id });
  if (!(await yes({ title: `Видалити «${a.name}»?`, text: `Спершу відкриється власний деінсталятор програми. Коли він завершить, пошукаємо залишки: теки, записи в реєстрі, ярлики, служби й завдання.\n\nБуде запущено: ${cmd}`, buttons: ['Видалити', 'Скасувати'], danger: true }))) return;
  await busy('Запускаю деінсталятор', () => call('app_remove', { id: a.id }), { delay: 400, stop: false });
  if ((await ask({ title: 'Деінсталятор відкрито', text: `Пройдіть його кроки до кінця. Коли «${a.name}» зникне, натисніть «Шукати залишки».`, buttons: ['Шукати залишки', 'Не треба'] })).n === 0) await leftovers();
  else { appList = null; if (page === 'apps') draw('apps'); }
}
interface Left { kind: string; path: string; sure: boolean; data: boolean; size: string }
const LEFT: Record<string, string> = { folder: 'тека', key: 'реєстр', value: 'автозавантаження', link: 'ярлик', service: 'служба', task: 'завдання' };
async function leftovers(): Promise<void> {
  for (;;) {
    const r = await busy('Шукаю залишки', () => call<{ name: string; still: boolean; rows: Left[] }>('left_scan'));
    appList = null;
    if (r.still) {
      if ((await ask({ title: 'Програма ще встановлена', text: `Деінсталятор «${r.name}» ще працює або його скасували. Доки програма на місці, її файлів не чіпаємо.`, buttons: ['Перевірити ще раз', 'Закрити'] })).n === 0) continue;
      break;
    }
    if (page === 'apps') draw('apps');
    if (!r.rows.length) {
      showBar(`«${r.name}» видалено, залишків немає.`);
      break;
    }
    const rows = r.rows.map((l) => check({ name: l.path, info: [LEFT[l.kind] ?? l.kind, l.size].filter(Boolean).join(', '), tag: l.data ? ['налаштування й дані', l.sure ? '' : 'care'] : l.sure ? undefined : ['перевірте', 'care'] }, l.sure));
    const a = await ask({ title: `Залишки: ${r.name}`, text: 'Позначене належить цій програмі. Теки й ярлики підуть у Кошик, з реєстру, служб і завдань спершу буде копія. У теках «налаштування й дані» можуть бути ваші збереження, закладки чи паролі: якщо вони потрібні, зніміть галочку.', buttons: ['Прибрати позначене', 'Лишити'], rows: rows.map((c) => c.row), danger: true });
    const pick = rows.flatMap((c, i) => (c.box.checked ? [i] : []));
    if (a.n !== 0 || !pick.length) break;
    const d = await busy('Прибираю залишки', () => call<{ n: number; bad: string[]; copy: string }>('left_remove', { pick }));
    if (page === 'apps') draw('apps');
    await ask({ title: d.bad.length ? 'Прибрано не все' : 'Прибрано без сліду', text: `Прибрано: ${d.n}.${d.bad.length ? `\n\nНе вдалося:\n${d.bad.join('\n')}` : ''}${d.copy ? `\n\nКопія записів, якщо щось знадобиться: ${d.copy}` : ''}`, buttons: ['Добре'] });
    break;
  }
}
interface Pkg { id: string; name: string; version: string; next: string }
let updates: Pkg[] | null = null;
async function updatesPage(s: Shell, body: HTMLElement): Promise<void> {
  s.sub('Для чого зі встановленого є новіша версія. Завантажується з офіційних джерел через winget.');
  const seek = async (): Promise<void> => {
    updates = await busy('Шукаю оновлення програм', () => call<Pkg[]>('winget_upgrades'), { sub: 'До хвилини.' });
    if (page === 'apps') draw('apps');
  };
  if (!updates) {
    s.acts(btn('Шукати оновлення', 'main', seek));
    body.replaceChildren(el('p', 'dim', 'Натисніть «Шукати оновлення»: winget звірить версії всього встановленого.'));
    return;
  }
  const rows: [string, Check][] = updates.map((p) => [p.id, check({ name: p.name, desc: p.id, info: `${p.version} → ${p.next}` }, true, () => head())]);
  const chosen = (): string[] => rows.filter((r) => r[1].box.checked).map((r) => r[0]);
  const head = (): void => {
    const go = btn(chosen().length ? `Оновити: ${chosen().length}` : 'Оновити', 'main', async () => {
      await busy('Готую оновлення', () => call('install_apps', { ids: chosen() }));
      updates = null;
      draw('apps');
      showBar('Оновлення йде в окремому вікні. Закрийте програми, з якими працюєте.');
    });
    go.disabled = !chosen().length;
    s.acts(btn('Шукати знову', 'ghost', seek), go);
  };
  body.replaceChildren(rows.length ? group('', rows.map((r) => r[1].row)) : el('p', 'dim', 'Усе найновіше.'));
  head();
}
export async function dropStore(list: AppItem[], all: boolean): Promise<void> {
  const bad = await busy('Видаляю застосунки', () => call<[string, string][]>('store_remove', { ids: list.map((a) => a.id), all }));
  if (bad.length) await ask({ title: 'Видалено не все', text: bad.map((b) => `«${b[0]}»: ${b[1]}`).join('\n'), buttons: ['Зрозуміло'] });
  appList = null;
  if (page === 'apps') draw('apps');
  showBar(bad.length ? `Не видалилося застосунків: ${bad.length}.` : 'Застосунки видалено.');
}
async function dropJunk(junk: AppItem[]): Promise<void> {
  const rows: [AppItem, Check][] = junk.map((a) => [a, check({ name: a.name, desc: a.info }, true)]);
  const a = await ask({ title: 'Прибрати зайве', text: 'Те, що Windows ставить сама і чим мало хто користується. Зніміть галочку з потрібного: разом із застосунком зникають і його дані (нотатки в Journal, проєкти Clipchamp, досягнення в іграх). Сам застосунок можна повернути з Microsoft Store.', buttons: ['Видалити вибране', 'Скасувати'], rows: rows.map((r) => r[1].row), danger: true });
  const pick = rows.filter((r) => r[1].box.checked).map((r) => r[0]);
  if (a.n === 0 && pick.length) await dropStore(pick, true);
}
export async function storeApps(): Promise<AppItem[]> {
  return (await call<AppItem[]>('apps_list')).filter((a) => a.kind === 'store');
}
function catalogPage(s: Shell, body: HTMLElement): void {
  s.sub('Позначте потрібне: усе завантажиться з офіційних джерел через winget.');
  const head = (): void => {
    const go = btn(catalog.size ? `Встановити: ${catalog.size}` : 'Встановити', 'main', async () => {
      await busy('Готую встановлення', () => call('install_apps', { ids: [...catalog] }));
      catalog.clear();
      draw('apps');
      showBar('Встановлення йде в окремому вікні.');
    });
    go.disabled = !catalog.size;
    s.acts(go);
  };
  const found = el('div');
  const q = el('input', 'field');
  q.type = 'search';
  q.placeholder = 'Знайти будь-яку програму в каталозі winget';
  q.setAttribute('aria-label', 'Знайти програму в каталозі winget');
  const pickRow = (id: string, name: string, desc: string, info = ''): HTMLElement => {
    const c = check({ name, desc, info }, catalog.has(id), () => { if (c.box.checked) catalog.add(id); else catalog.delete(id); head(); });
    return c.row;
  };
  const seek = async (): Promise<void> => {
    const r = await busy('Шукаю в каталозі', () => call<Pkg[]>('winget_search', { q: q.value }));
    found.replaceChildren(r.length ? group(`Знайдено: ${r.length}`, r.map((p) => pickRow(p.id, p.name, p.id, p.version)), 'Звіряйте ідентифікатор: перша частина це видавець.') : el('p', 'dim', 'Нічого не знайдено. Спробуйте англійську назву.'));
  };
  q.addEventListener('keydown', (e) => { if (e.key === 'Enter' && q.value.trim()) void safe(seek); });
  const top = el('div', 'apps-top', q, btn('Шукати', 'soft', seek));
  body.replaceChildren(top, found, ...S.catalog.map(([g, l]) => group(g, l.map(([id, name, desc]) => {
    return pickRow(id, name, desc);
  }))));
  head();
}
async function featuresPage(s: Shell, body: HTMLElement): Promise<void> {
  s.sub('Частини самої Windows. Нових часто бракує, старі часто зайві.');
  s.acts(btn('Оновити', 'ghost', () => { feats = null; draw('apps'); }));
  if (!feats) feats = await call<Feature[]>('features');
  if (!s.live()) return;
  body.replaceChildren(group('', feats.map((f) => row({ name: f.name, desc: f.desc, tag: f.hint === 'off' && f.on ? ['краще вимкнути', 'care'] : undefined, info: f.wait ? 'після перезавантаження' : '' }, toggle(f.name, f.on, async () => {
    const boot = await busy(f.on ? `Вимикаю: ${f.name}` : `Вмикаю: ${f.name}`, () => call<boolean>('feature_set', { id: f.id, on: !f.on }), { stop: false });
    f.on = !f.on;
    if (boot) { need.reboot = true; f.wait = true; }
    if (page === 'apps') draw('apps');
    showBar(`${f.name}: ${f.on ? 'увімкнено' : 'вимкнено'}.`);
  })))));
}

// ---------- Автозавантаження ----------
interface Startup { id: string; name: string; cmd: string; place: string; task: string; store: boolean; on: boolean; file: string; about: string; who: string; gone: boolean }
let runFilter = 0;
async function startupPage(): Promise<void> {
  const s = shell('startup', 'Автозавантаження', 'Що стартує разом із Windows. Вимкнене не видаляється, увімкнути можна будь-коли.');
  s.acts(btn('Додати програму', 'ghost', async () => {
    const n = await call<string>('startup_add');
    if (!n) return;
    draw('startup');
    showBar(`«${n}» стартуватиме з Windows.`);
  }), btn('Оновити', 'ghost', () => draw('startup')));
  wait(s, 'Складаю список…');
  const all = (await call<Startup[]>('startup_list')).sort((a, b) => a.name.localeCompare(b.name, 'uk'));
  if (!s.live()) return;
  const live = tile('Стартує з Windows', '', 'що менше, то швидший вхід');
  const off = tile('Вимкнено', '', 'лишається встановленим');
  const gone = tile('Без файла', '', 'записи від видалених програм');
  const speed = el('div');
  const pics = new Map<string, HTMLElement>();
  const slowOf = new Map<string, HTMLElement>();
  const list = el('div');
  const count = (): void => {
    extra.run = all.filter((i) => i.on).length;
    live.value.textContent = String(extra.run);
    off.value.textContent = String(all.length - extra.run);
    gone.value.textContent = String(all.filter((i) => i.gone).length);
  };
  const one = (i: Startup): HTMLElement => {
    const sw = toggle(i.name, i.on, async () => {
      const on = !i.on;
      await busy('Міняю автозавантаження', () => call('startup_set', { id: i.id, on }), { delay: 400, stop: false });
      i.on = on;
      sw.setAttribute('aria-checked', String(on));
      count();
      showBar(`${i.name}: ${on ? 'стартує з Windows' : 'більше не стартує з Windows'}.`, () => sw.isConnected ? flip(sw) : undefined);
    });
    const about = i.about && i.about !== i.name ? i.about : '';
    const r = row({ name: i.name, desc: [about, i.who || (i.gone || i.store ? '' : 'видавця не вказано')].filter(Boolean).join(' · '), tag: i.gone ? ['файла немає', 'care'] : undefined, info: i.place }, sw);
    r.firstElementChild!.append(el('div', 'row-path', i.cmd));
    const pic = pics.get(i.id) ?? el('span', 'pic', icon(i.store ? 'apps' : i.task ? 'svc' : 'start', 20));
    pics.set(i.id, pic);
    r.prepend(pic);
    const late = slowOf.get(i.id) ?? el('span', 'row-info care');
    slowOf.set(i.id, late);
    sw.before(late);
    if (i.file && !i.gone && !i.store) sw.before(btn('Файл', 'ghost', () => call('startup_show', { id: i.id }), 'Показати файл у Провіднику'));
    return r;
  };
  const show = (): void => {
    const l = all.filter((i) => (runFilter === 1 ? i.on : runFilter === 2 ? !i.on : runFilter === 3 ? i.gone : true));
    const part = (title: string, note: string, f: (i: Startup) => boolean): HTMLElement | null => {
      const x = l.filter(f);
      return x.length ? group(title, x.map(one), note) : null;
    };
    const g = [
      part('Програми', '', (i) => !i.task && !i.store),
      part('Застосунки зі Store', '', (i) => i.store),
      part('Завдання Планувальника', 'Часто це оновлювачі. Якщо не впевнені, що це, лишіть увімкненим.', (i) => Boolean(i.task)),
    ].filter((x) => x !== null);
    list.replaceChildren(...(g.length ? g : [el('p', 'dim', all.length ? 'За цим фільтром нічого немає.' : 'Нічого не запускається саме.')]));
  };
  count();
  const seg = (): HTMLElement => segment(['Усі', 'Увімкнені', 'Вимкнені', 'Без файла'], runFilter, (i) => { runFilter = i; bar.replaceChildren(seg()); show(); });
  const bar = el('div', '', seg());
  s.body.replaceChildren(el('div', 'grid three', live.box, off.box, gone.box), bar, speed, list);
  show();
  // Значки й час запуску підтягуються потім: перелік видно одразу
  void call<Record<string, string>>('startup_icons').then((m) => { for (const [id, b] of Object.entries(m)) { const c = picture(b); if (c) pics.get(id)?.replaceChildren(c); } }).catch(() => {});
  void call<{ boots: [string, number][]; slow: [string, string, number][] }>('boot_times').then((b) => {
    if (!s.live()) return;
    const sec = (ms: number): string => `${(ms / 1000).toFixed(1).replace('.', ',')} с`;
    for (const i of all) {
      const f = i.file.split('\\').pop()!.toLowerCase();
      const x = f && b.slow.find((y) => y[0] === f);
      if (x) slowOf.get(i.id)!.textContent = `гальмує вхід: ${sec(x[2])}`;
    }
    if (!b.boots.length && !b.slow.length) return;
    const rows = [...b.boots.slice(0, 5).map((x) => el('div', 'kv', el('span', 'dim', when(x[0])), el('span', '', `запуск тривав ${sec(x[1])}`))), ...b.slow.slice(0, 10).map((x) => el('div', 'kv', el('span', 'dim', x[1] || x[0]), el('span', '', `у середньому ${sec(x[2])}, ${x[0]}`)))];
    speed.replaceChildren(el('details', 'group', el('summary', 'btn ghost', icon('chev', 14), b.boots.length ? `Останній повільний запуск Windows: ${sec(b.boots[0]![1])}` : 'Що затримувало запуск'), el('div', 'panel', ...rows), el('p', 'note-line', 'За два місяці. Windows записує лише запуски, повільніші за звичайні.')));
  }).catch(() => {});
}
// ---------- Меню правої кнопки ----------
interface MenuItem { id: string; place: string; name: string; what: string; who: string; on: boolean; bad: boolean; shift: boolean }
let menuFilter = 0;
async function menuPage(): Promise<void> {
  const s = shell('menu', 'Меню правої кнопки', 'Усі пункти, які додали Windows і програми. Вимкнений лишається на місці, увімкнути можна будь-коли.');
  s.acts(btn('Оновити', 'ghost', () => draw('menu')));
  wait(s, 'Складаю список…');
  const all = await call<MenuItem[]>('menu_list');
  if (!s.live()) return;
  const list = el('div');
  const own = (i: MenuItem): boolean => !i.bad && (/microsoft/i.test(i.who) || (!i.who && /\\windows\\|system32|^$/i.test(i.what)));
  const one = (i: MenuItem): HTMLElement => {
    const sw = toggle(i.name, i.on, async () => {
      const on = !i.on;
      S.opts = await busy('Міняю меню', () => call<Opts>('menu_set', { id: i.id, on }), { delay: 400, stop: false });
      i.on = on;
      sw.setAttribute('aria-checked', String(on));
      need.explorer = true;
      showBar(`${i.name}: ${on ? 'є в меню' : 'прибрано з меню'}. Видно після перезапуску Провідника.`, () => sw.isConnected ? flip(sw) : undefined);
    });
    const r = row({ name: i.name, desc: i.who || (own(i) ? 'Windows' : 'видавця не вказано'), tag: i.bad ? ['псує права на теки', 'risk'] : i.shift ? ['лише з Shift', ''] : undefined }, sw);
    if (i.what) r.firstElementChild!.append(el('div', 'row-path', i.what));
    return r;
  };
  const show = (): void => {
    const l = all.filter((i) => (menuFilter === 1 ? !own(i) : menuFilter === 2 ? !i.on : true));
    const bad = all.filter((i) => i.bad && i.on);
    list.replaceChildren(
      ...(bad.length ? [note(`Небезпечних пунктів: ${bad.length}. Вони віддають права на все, що є в теці, і можуть зайти за посилання аж у системні теки. Їх лишив інший твікер або стара версія WinTweaker. Безпечна заміна: «Стати власником» на сторінці «Вигляд».`, 'red')] : []),
      ...(l.length ? groupBy(l, (i) => i.place).map(([g, x]) => group(g, x.map(one))) : [el('p', 'dim', 'За цим фільтром нічого немає.')]),
    );
  };
  const bar = el('div');
  const seg = (): HTMLElement => segment([`Усі: ${all.length}`, `Від програм: ${all.filter((i) => !own(i)).length}`, 'Вимкнені'], menuFilter, (i) => { menuFilter = i; bar.replaceChildren(seg()); show(); });
  bar.append(seg());
  s.body.replaceChildren(bar, list);
  show();
}
/** Скасування з нижньої смуги: та сама дія, що й перемикач, коли смуга вже відпустила чергу */
const flip = (sw: HTMLElement): void => void setTimeout(() => sw.click());

// ---------- Диски й відомості ----------
interface Volume { id: string; label: string; fs: string; size: number; free: number; size_t: string; free_t: string; kind: string; usb: boolean; system: boolean; dirty: boolean; can_check: boolean; can_optimize: boolean; checked: string; optimized: string }
interface Report { id: string; mark: string; text: string; words: string; fix: boolean }
interface Disk { name: string; kind: string; bus: string; size_t: string; serial: string; firmware: string; temp: number; hours: number | null; life: number | null; mark: string; why: string[]; starts: number | null; written_t: string; attrs: { id: number; cur: number; worst: number; raw: number }[] }
const SMART: Record<number, string> = {
  1: 'Помилки читання', 3: 'Час розкручування', 4: 'Запуски двигуна', 5: 'Перепризначені сектори', 7: 'Помилки позиціювання', 9: 'Години роботи', 10: 'Повторні розкручування', 12: 'Увімкнення',
  171: 'Помилки запису SSD', 172: 'Помилки стирання SSD', 173: 'Знос блоків', 174: 'Раптові вимкнення', 177: 'Вирівнювання зносу', 179: 'Використані резервні блоки', 180: 'Вільні резервні блоки',
  183: 'Помилки каналу', 184: 'Помилки IOEDC', 187: 'Непоправні помилки', 188: 'Команди без відповіді', 190: 'Температура повітря', 192: 'Аварійні паркування', 193: 'Паркування головок', 194: 'Температура', 195: 'Корекція ECC',
  196: 'Спроби перепризначення', 197: 'Нестабільні сектори', 198: 'Непоправні сектори', 199: 'Помилки кабелю (CRC)', 202: 'Знос ресурсу', 231: 'Залишок ресурсу', 232: 'Залишок резерву', 233: 'Знос NAND',
  241: 'Записано (LBA)', 242: 'Прочитано (LBA)', 246: 'Записано (сектори)',
};
let disks: Disk[] | null = null;
const volName = (v: Volume): string => `${v.label || (v.system ? 'Windows' : v.usb ? 'Знімний диск' : 'Локальний диск')} (${v.id}:)`;
async function disksPage(): Promise<void> {
  const s = shell('disks', 'Диски', 'Місце, перевірка на помилки, оптимізація й здоровʼя накопичувачів.');
  const vols = el('div', '', el('p', 'dim', 'Дивлюся диски…'));
  const smart = el('div', '', el('h2', 'part', 'Здоровʼя накопичувачів'), el('p', 'dim', 'Опитую S.M.A.R.T.…'));
  const sys = group('Файли самої Windows', S.tools.filter((t) => t.id === 'sfc' || t.id === 'dism').map(toolRow), 'Якщо Windows поводиться дивно: спершу перевірка, потім, якщо не допомогло, відновлення образу.');
  s.body.append(vols, sys, smart);
  await volumesBox(s, vols);
  await smartBox(s, smart);
}
async function volumesBox(s: Shell, box: HTMLElement): Promise<void> {
  const { list, plan } = await call<{ list: Volume[]; plan: boolean | null }>('volumes');
  if (!s.live()) return;
  const again = (): void => void (page === 'disks' && draw('disks'));
  const run = async (what: 'check' | 'optimize', v: Volume[]): Promise<void> => {
    const word = what === 'check' ? 'Перевіряю диски' : 'Оптимізую диски';
    const hint = what === 'check' ? 'Файли не змінюються, працювати можна далі.' : 'Працювати можна далі. HDD може тривати кілька годин.';
    const r = await busy(word, () => call<Report[]>('volumes_run', { what, ids: v.map((x) => x.id) }), { sub: hint });
    again();
    await reports(r, v, what);
  };
  s.acts(
    btn('Оновити', 'ghost', () => { disks = null; draw('disks'); }),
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
      el('div', 'volume-acts', chk, opt));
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
async function smartBox(s: Shell, box: HTMLElement): Promise<void> {
  const head = el('h2', 'part', 'Здоровʼя накопичувачів');
  try {
    if (!disks) disks = await call<Disk[]>('disks');
  } catch (e) {
    if (s.live()) box.replaceChildren(head, note(`S.M.A.R.T. прочитати не вдалося: ${errText(e)}`, 'gold', btn('Спробувати ще раз', 'soft', () => smartBox(s, box))));
    return;
  }
  if (!s.live()) return;
  const none = 'немає даних';
  box.replaceChildren(head, ...(disks.length ? disks.map((d) => {
    const [word, tint] = d.mark === 'good' ? ['справний', 'good'] : d.mark === 'warn' ? ['потребує уваги', 'care'] : ['може відмовити', 'risk'];
    const line = [d.kind, d.bus, d.size_t, d.serial && `№ ${d.serial}`, d.firmware && `прошивка ${d.firmware}`].filter(Boolean).join(' · ');
    const x = el('section', 'group disk', el('h2', '', d.name, el('span', `mark ${tint}`, word)), el('p', 'note-line', line));
    if (d.mark !== 'good') {
      const why = d.why ?? [];
      // Сама лише температура не привід рятувати дані
      const hot = d.mark !== 'bad' && why.length > 0 && why.every((w) => w.startsWith('нагрівся'));
      x.append(note(`${hot ? 'Диску потрібне краще охолодження: перевірте вентилятори й пил.' : 'Скопіюйте важливе на інший диск.'}${why.length ? ` ${why.join('; ')}.` : ''}`, d.mark === 'bad' ? 'red' : 'gold'));
    }
    const life = d.life === null ? '' : d.life >= 50 ? 'запас великий' : d.life >= 10 ? 'поступово зношується' : 'час міняти';
    x.append(el('div', 'grid four',
      tile('Температура', d.temp ? `${d.temp} °C` : none, !d.temp ? 'датчик не відповідає' : d.temp <= 50 ? 'у нормі' : d.temp <= 60 ? 'теплуватий' : 'гарячий').box,
      tile('Залишок ресурсу', d.life !== null ? `${d.life}%` : d.kind === 'HDD' ? 'без межі' : none, d.life !== null ? life : d.kind === 'HDD' ? 'HDD не має ліміту запису' : 'диск його не повідомляє').box,
      tile('Працював', d.hours !== null ? `${d.hours.toLocaleString('uk')} год` : none, d.hours ? `разом ${Math.round(d.hours / 24)} діб` : 'лічильника немає').box,
      tile(d.written_t ? 'Записано' : 'Увімкнень', d.written_t || (d.starts ? d.starts.toLocaleString('uk') : none), d.written_t ? (d.starts ? `увімкнень: ${d.starts}` : 'за весь час') : d.starts ? 'за весь час' : 'лічильника немає').box));
    if (d.attrs?.length) {
      const hex = (n: number): string => n.toString(16).toUpperCase().padStart(2, '0');
      x.append(el('details', '', el('summary', 'btn ghost', icon('chev', 14), 'Усі параметри S.M.A.R.T.'), el('div', 'panel', ...d.attrs.map((a) => el('div', 'kv', el('span', 'dim', `${hex(a.id)}  ${SMART[a.id] ?? `Параметр ${a.id}`}`), el('span', '', `${a.raw}   (зараз ${a.cur}, найгірше ${a.worst})`))))));
    }
    return x;
  }) : [el('p', 'dim', 'Windows не повернула жодного диска.')]));
}
interface Fact { g: string; k: string; v: string }
let facts: Fact[] | null = null;
async function infoPage(): Promise<void> {
  const s = shell('info', 'Відомості', 'Що всередині компʼютера.');
  if (!facts) {
    wait(s, 'Збираю відомості…');
    facts = await call<Fact[]>('info');
  }
  if (!s.live()) return;
  const all = groupBy(facts, (f) => f.g);
  s.acts(btn('Оновити', 'ghost', () => { facts = null; draw('info'); }), btn('Копіювати все', 'soft', async () => {
    await navigator.clipboard.writeText(all.map(([g, l]) => [g, ...l.map((f) => `  ${f.k}: ${f.v}`)].join('\r\n')).join('\r\n'));
    showBar('Скопійовано.');
  }));
  const mine = S.signed && group('WinTweakOptimizer', [row({ name: `Версія ${S.version}${S.portable ? ', портативна' : ''}`, desc: 'Сама оновлень не шукає. Виберіть інсталятор нової версії, і програма перевірить підпис автора.' }, btn('Оновити з файла', 'soft', renew))]);
  s.body.replaceChildren(...(mine ? [mine] : []), ...all.map(([g, l]) => group(g, l.map((f) => el('div', 'kv', el('span', 'dim', f.k), el('span', '', f.v))))));
}
async function renew(): Promise<void> {
  const n = await call<{ version: string; notes: string[] } | null>('update_pick');
  if (!n) return;
  const news = n.notes.length ? `\n\nЩо нового:\n${n.notes.map((t) => `• ${t}`).join('\n')}` : '';
  if (!(await yes({ title: `Оновити до ${n.version}?`, text: `Підпис автора правильний. Налаштування й записи про зміни лишаться.${S.portable ? '' : ' Це вікно закриється, далі відкриється інсталятор.'}${news}`, buttons: ['Оновити', 'Не зараз'] }))) return;
  await busy('Готую оновлення', () => call('update_run'), { stop: false });
  if (S.portable) await ask({ title: 'Оновлено', text: 'Закрийте WinTweakOptimizer і відкрийте знову: запуститься нова версія.', buttons: ['Добре'] });
}

// ---------- Мої зміни ----------
function backPage(): void {
  const s = shell('back', 'Мої зміни', 'Що ви змінили через WinTweakOptimizer. «Повернути» ставить саме те значення, яке було до зміни.');
  const list = S.tweaks.filter((t) => S.used[t.id]).sort((a, b) => S.used[b.id]![0].localeCompare(S.used[a.id]![0]));
  if (list.length || S.opts.restore || S.opts.dns || S.opts.extra.length) {
    s.acts(btn('Повернути все', 'bad', async () => {
      const more = [S.opts.restore && 'відновлення з файла', S.opts.dns && 'DNS', ...S.opts.extra.map((x) => x[1].toLowerCase())].filter(Boolean).join(', ');
      if (!(await yes({ title: 'Повернути все?', text: `Налаштувань: ${list.length}${more ? `, а також ${more}` : ''}. Кожне стане таким, як було до першої зміни. Те, що ви міняли без WinTweakOptimizer, лишиться.`, buttons: ['Повернути все', 'Скасувати'], danger: true }))) return;
      const a = await busy('Повертаю, як було', () => call<After>('revert_all'), { stop: false });
      for (const t of list) if (t.restart) need[t.restart] = true;
      apply(a);
      if (page === 'back') backPage();
      if (a.bad.length) await ask({ title: 'Повернулося не все', text: a.bad.map((b) => b[1]).join('\n'), buttons: ['Зрозуміло'] });
      showBar(a.bad.length ? `Не повернулося: ${a.bad.length}. Записи про них лишилися.` : 'Усе повернуто.');
    }));
  }
  if (list.length) {
    s.body.append(group(`Змінено: ${list.length}`, list.map((t) => row({ name: t.name, desc: `${catName(t.cat)}, змінено ${when(S.used[t.id]![0])}` }, btn('Повернути', 'soft', async () => {
      await setMany([t], false, 'Повертаю, як було');
      if (page === 'back') backPage();
    })))));
  } else s.body.append(note('Тут зʼявиться кожна ваша зміна. Поки що їх немає. Те, що ввімкнула версія 1.5, видно на сторінках налаштувань і вимикається перемикачем.'));
  if (S.unknown.length) s.body.append(note(`Записи, яких ця версія не розпізнає: ${S.unknown.join(', ')}. Ймовірно, їх зробила новіша версія WinTweakOptimizer: повертайте нею.`, 'gold'));
  const r = S.opts.restore;
  if (r) {
    s.body.append(group('', [row({ name: 'Відновлення з файла', desc: `Вигляд, живлення й автозавантаження стануть такими, як були ${when(r.t)}. Записаних значень: ${r.n}. Драйвери, Wi-Fi і програми лишаться.` }, btn('Скасувати відновлення', 'soft', async () => {
      if (!(await yes({ title: 'Скасувати відновлення з файла?', text: 'Вигляд, живлення, автозавантаження і змінні середовища стануть такими, як були до нього. Те, що ви відтоді змінили там самі, теж повернеться назад.', buttons: ['Скасувати відновлення', 'Лишити'], danger: true }))) return;
      apply(await busy('Скасовую відновлення', () => call<After>('undo_restore'), { stop: false }));
      need.reboot = true;
      if (page === 'back') backPage();
      showBar('Відновлення скасовано. Подіє повністю після перезавантаження.');
    }))]));
  }
  if (S.opts.dns) s.body.append(group('', [row({ name: 'DNS', desc: 'Адреси й шифрування стануть такими, як були до першої зміни.' }, btn('Повернути', 'soft', () => setDns('back', 'як було')))]));
  if (S.opts.extra.length) {
    s.body.append(group('Інше', S.opts.extra.map(([key, name]) => row({ name, desc: 'Стане таким, як було до першої зміни.' }, btn('Повернути', 'soft', async () => {
      S.opts = await busy('Повертаю, як було', () => call<Opts>('extra_undo', { key }), { delay: 400, stop: false });
      if (key.startsWith('menu') || key.startsWith('choice')) need.explorer = true;
      if (page === 'back') backPage();
      showBar(`Повернуто: ${name}.`);
    })))));
  }
  const past = el('details', 'group', el('summary', 'btn ghost', icon('chev', 14), 'Історія: що робила програма'), el('div', 'panel', el('p', 'dim', 'Читаю…')));
  past.addEventListener('toggle', () => {
    if (past.open) void call<[string, string, boolean][]>('history').then((h) => past.lastElementChild!.replaceChildren(...(h.length ? h.map((x) => el('div', 'kv', el('span', 'dim', when(x[0])), el('span', x[2] ? 'care' : '', x[1]))) : [el('p', 'dim', 'Поки що порожньо.')]))).catch((e: unknown) => past.lastElementChild!.replaceChildren(note(errText(e), 'gold')));
  });
  const point = toggle('Точка відновлення перед набором змін', S.opts.point, async () => {
    await call('point_opt', { on: !S.opts.point });
    S.opts.point = !S.opts.point;
    point.setAttribute('aria-checked', String(S.opts.point));
  });
  s.body.append(
    past,
    group('Запас надійності', [row({ name: 'Точка відновлення перед набором змін', desc: 'Знімок Windows на крайній випадок. Для окремих перемикачів її не робимо: попереднє значення й так записано.' }, point)]),
    group('Копії та журнал', [
      row({ name: 'Створити точку відновлення зараз', desc: 'Перед великими змінами або встановленням драйверів.' }, btn('Створити', 'soft', async () => { if (await usePoint('ручна точка', true)) showBar('Точку відновлення створено.'); })),
      row({ name: 'Відновлення системи', desc: 'Вікно Windows, де повертаються до точки.' }, btn('Відкрити', 'soft', () => call('system', { what: 'rstrui' }))),
      row({ name: 'Журнал', desc: 'Усе, що робила програма, і помилки.' }, btn('Відкрити', 'soft', () => call('system', { what: 'log' }))),
    ]),
  );
}

// ---------- Пошук ----------
const plain = (t: string): string => t.replace(/[’'`]/g, 'ʼ').toLowerCase();
export function find(q: string): void {
  const words = plain(q).split(/\s+/).filter(Boolean);
  const hit = (t: string): boolean => words.every((w) => plain(t).includes(w));
  const t = S.tweaks.filter((x) => hit(`${x.name} ${x.desc} ${x.grp} ${catName(x.cat)} ${x.id}`));
  const a = S.tools.filter((x) => hit(`${x.name} ${x.desc}`));
  // Люди шукають справу, а не назву сторінки
  const more: Record<string, string> = { startup: 'автозапуск автостарт запуск з Windows', disks: 'дефрагментація оптимізація TRIM chkdsk помилки SSD HDD SMART здоровʼя томи', menu: 'контекстне меню правий клік пункти розширення', apps: 'видалити програму залишки хвости оновлення програм winget', clean: 'сміття тимчасові файли місце', back: 'повернути скасувати журнал', move: 'зберегти відновити перевстановлення резервна копія' };
  const p = NAV.filter((n) => n[0] && hit(`${n[1]} ${more[n[0]] ?? ''}`));
  const s = shell('find', 'Пошук', `Знайдено: ${t.length + a.length + p.length}`);
  if (p.length) s.body.append(group('Сторінки', p.map((n) => row({ name: n[1] }, btn('Відкрити', 'soft', () => open(n[0]))))));
  s.body.append(...groups(t, (x) => `${catName(x.cat)}: ${x.grp}`));
  if (a.length) s.body.append(group('Інструменти', a.map(toolRow)));
  if (!t.length && !a.length && !p.length) s.body.append(el('p', 'dim', 'Нічого не знайдено. Спробуйте коротше слово, наприклад «реклам» чи «диск».'));
  mark();
}
export { counts };
export type { Shell, AppItem };
