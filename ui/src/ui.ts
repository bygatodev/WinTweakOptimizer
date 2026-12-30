// Цеглинки вікна. Увесь текст іде через textContent: чужа назва програми чи рядок із файла розміткою не стане.
type Kid = Node | string | null | undefined | false;
interface Bridge {
  core: { invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> };
  event: { listen<T>(name: string, fn: (e: { payload: T }) => void): Promise<() => void> };
  window: { getCurrentWindow(): { minimize(): Promise<void>; toggleMaximize(): Promise<void>; close(): Promise<void> } };
}
export const tauri = (window as unknown as { __TAURI__: Bridge }).__TAURI__;
export const call = <T>(cmd: string, args?: Record<string, unknown>): Promise<T> => tauri.core.invoke<T>(cmd, args);
export const CANCELLED = 'Скасовано';

export function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls = '', ...kids: Kid[]): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  for (const k of kids) if (k) e.append(k);
  return e;
}
export const byId = (id: string): HTMLElement => document.getElementById(id)!;

const ICONS: Record<string, string> = {
  home: 'M3,11 L12,4 L21,11 M5.5,9.5 V20 H18.5 V9.5 M10,20 V14 H14 V20',
  eye: 'M2,12 C5,6.5 9,5 12,5 C15,5 19,6.5 22,12 C19,17.5 15,19 12,19 C9,19 5,17.5 2,12 M12,9 A3,3 0 1 1 11.99,9 M4,20 L20,4',
  bolt: 'M13,2.5 L5,13.5 H11 L10,21.5 L19,10 H12.5 Z',
  look: 'M3,4 H21 V20 H3 Z M3,16 L8,11 L13,16 L16,13 L21,18 M15,8 H17',
  sys: 'M3,7 H12 M18,7 H21 M12,4 H18 V10 H12 Z M3,17 H6 M12,17 H21 M6,14 H12 V20 H6 Z',
  shield: 'M12,3 L19.5,6 V12 C19.5,16 16.5,19 12,21 C7.5,19 4.5,16 4.5,12 V6 Z',
  svc: 'M4,4 H20 V10 H4 Z M4,14 H20 V20 H4 Z M7.5,7 H8.5 M7.5,17 H8.5',
  clean: 'M4,7 H20 M9,7 V4 H15 V7 M6,7 L7,20.5 H17 L18,7 M10,11 V17 M14,11 V17',
  apps: 'M4,4 H10 V10 H4 Z M14,4 H20 V10 H14 Z M4,14 H10 V20 H4 Z M14,14 H20 V20 H14 Z',
  start: 'M12,3 V12 M6.5,6.5 A8,8 0 1 0 17.5,6.5',
  disk: 'M3,14 L6,5 H18 L21,14 V19.5 H3 Z M3,14 H21 M16.5,17 H17.5',
  tools: 'M14.5,6.5 A4.5,4.5 0 0 1 20,12 L17,9.5 M20,12 A4.5,4.5 0 0 1 13.5,13.5 L6.5,20.5 L3.5,17.5 L10.5,10.5 A4.5,4.5 0 0 1 14.5,4 V7 L17,9.5',
  menu: 'M5,3.5 H19 V20.5 H5 Z M8.5,8 H15.5 M8.5,12 H15.5 M8.5,16 H12.5',
  chev: 'M9,6 L15,12 L9,18',
  net: 'M12,3 A9,9 0 1 1 11.99,3 M3,12 H21 M12,3 C8,7 8,17 12,21 M12,3 C16,7 16,17 12,21',
  move: 'M4,14 V20 H20 V14 M12,3 V15 M7.5,10.5 L12,15 L16.5,10.5',
  info: 'M3,4 H21 V16 H3 Z M12,16 V20 M7,20 H17',
  undo: 'M8,4 L3.5,8.5 L8,13 M3.5,8.5 H14 A6,6 0 0 1 14,20.5 H8',
  check: 'M5,12.4 L10,17.4 L19.5,7',
  game: 'M7,8 H17 C20,8 21.5,12 21.5,17 C20,19.5 17.5,18 16,15.5 H8 C6.5,18 4,19.5 2.5,17 C2.5,12 4,8 7,8 M8,10 V13.5 M6.2,11.7 H9.8 M15.5,11.7 H16.5',
  find: 'M10.5,4 A6.5,6.5 0 1 1 10.49,4 M15.5,15.5 L20.5,20.5',
  min: 'M6,12 H18',
  max: 'M6,6 H18 V18 H6 Z',
  close: 'M6,6 L18,18 M18,6 L6,18',
};
export function icon(name: string, size = 18): SVGSVGElement {
  const ns = 'http://www.w3.org/2000/svg';
  const s = document.createElementNS(ns, 'svg');
  s.setAttribute('viewBox', '0 0 24 24');
  s.setAttribute('width', String(size));
  s.setAttribute('height', String(size));
  s.setAttribute('aria-hidden', 'true');
  s.classList.add('icon');
  const p = document.createElementNS(ns, 'path');
  p.setAttribute('d', ICONS[name] ?? '');
  s.append(p);
  return s;
}

// ---------- Одна дія за раз ----------
let working = false;
export const isWorking = (): boolean => working;
/** Обгортка для кожного натискання: друга дія не почнеться, доки триває перша, а помилку буде видно */
export async function safe(fn: () => unknown): Promise<void> {
  if (working) return;
  working = true;
  try {
    await fn();
  } catch (e) {
    const t = errText(e);
    if (t !== CANCELLED) await ask({ title: 'Не вийшло', text: t, buttons: ['Зрозуміло'] });
    else showBar('Скасовано.');
  } finally {
    working = false;
  }
}
export const errText = (e: unknown): string => (typeof e === 'string' ? e : e instanceof Error ? e.message : String(e));

export type Kind = 'main' | 'ghost' | 'soft' | 'bad';
export function btn(text: string, kind: Kind, fn: () => unknown, tip = ''): HTMLButtonElement {
  const b = el('button', `btn ${kind}`, text);
  b.type = 'button';
  if (tip) b.title = tip;
  b.addEventListener('click', () => void safe(fn));
  return b;
}
export interface Row {
  name: string;
  desc?: string;
  tag?: [string, string];
  info?: string;
  tint?: string;
  tip?: string;
  /** Назва чужа: не перекладати */
  own?: boolean;
}
/** Чужий текст: назва програми, шлях, відповідь Windows */
export function raw(t: string, cls = ''): HTMLElement {
  const e = el('span', cls, t);
  e.translate = false;
  return e;
}
const rowText = (r: Row): HTMLElement =>
  el('div', 'row-text', el('div', 'row-name', r.own ? raw(r.name) : el('span', '', r.name), r.tag && el('span', `tag ${r.tag[1]}`, r.tag[0])), r.desc ? el('div', 'row-desc', r.desc) : null);
export function row(r: Row, ...right: Kid[]): HTMLElement {
  const e = el('div', 'row', rowText(r), r.info ? el('span', `row-info ${r.tint ?? ''}`, r.info) : null, ...right);
  if (r.tip) e.title = r.tip;
  return e;
}
export interface Check {
  row: HTMLElement;
  box: HTMLInputElement;
  info: HTMLElement;
}
export function check(r: Row, on: boolean, change?: () => void): Check {
  const box = el('input', 'box');
  box.type = 'checkbox';
  box.checked = on;
  if (change) box.addEventListener('change', change);
  const info = el('span', `row-info ${r.tint ?? ''}`, r.info ?? '');
  return { row: el('label', 'row pick', box, rowText(r), info), box, info };
}
export function toggle(label: string, on: boolean, fn: () => unknown): HTMLButtonElement {
  const b = el('button', 'switch', el('span', 'knob'));
  b.type = 'button';
  b.setAttribute('role', 'switch');
  b.setAttribute('aria-checked', String(on));
  b.setAttribute('aria-label', label);
  b.addEventListener('click', () => void safe(fn));
  return b;
}
export function group(title: string, rows: Kid[], note = ''): HTMLElement {
  return el('section', 'group', title ? el('h2', '', title) : null, note ? el('p', 'note-line', note) : null, el('div', 'panel', ...rows));
}
export function note(text: string, kind = '', act?: HTMLElement): HTMLElement {
  return el('div', `note ${kind}`, el('span', '', text), act);
}
/** Смужка заповнення з підписом для читача екрана */
export function meter(part: number, label: string, cls = ''): HTMLProgressElement {
  const b = el('progress', cls);
  b.max = 1;
  b.value = Math.min(Math.max(part, 0), 1);
  b.setAttribute('aria-label', label);
  return b;
}
export function segment(names: string[], now: number, fn: (i: number) => unknown): HTMLElement {
  const s = el('div', 'segment');
  s.setAttribute('role', 'group');
  names.forEach((n, i) => {
    const b = el('button', i === now ? 'on' : '', n);
    b.type = 'button';
    b.setAttribute('aria-pressed', String(i === now));
    b.addEventListener('click', () => void safe(() => fn(i)));
    s.append(b);
  });
  return s;
}
/** Список, що розгортається: коли варіантів багато, а місця мало */
export function select(label: string, names: string[], now: number, fn: (i: number) => unknown): HTMLSelectElement {
  const s = el('select', 'select');
  s.setAttribute('aria-label', label);
  if (now < 0) s.append(new Option('своє значення', '-1'));
  names.forEach((n, i) => s.append(new Option(n, String(i))));
  s.value = String(now);
  s.addEventListener('change', () => {
    const to = Number(s.value);
    // Показуємо нове лише тоді, коли Windows його прийняла
    s.value = String(now);
    void safe(async () => {
      await fn(to);
      now = to;
      s.value = String(to);
    });
  });
  return s;
}
/** Значок програми: 32×32, RGBA */
export function picture(b64: string): HTMLCanvasElement | null {
  const c = el('canvas', 'pic');
  c.width = c.height = 32;
  const raw = Uint8ClampedArray.from(atob(b64), (x) => x.charCodeAt(0));
  if (raw.length !== 4096) return null;
  c.getContext('2d')?.putImageData(new ImageData(raw, 32, 32), 0, 0);
  return c;
}
export function tile(title: string, value: string, sub: string, fn?: () => unknown): { box: HTMLElement; value: HTMLElement; sub: HTMLElement } {
  const v = el('div', 'tile-value', value);
  const s = el('div', 'dim', sub);
  const box = el(fn ? 'button' : 'div', 'tile', el('div', 'dim', title), v, s);
  if (fn) box.addEventListener('click', () => void safe(fn));
  return { box, value: v, sub: s };
}
/** Група за полем, порядок як у переліку */
export function groupBy<T>(list: T[], key: (x: T) => string): [string, T[]][] {
  const m = new Map<string, T[]>();
  for (const x of list) {
    const k = key(x);
    const a = m.get(k);
    if (a) a.push(x);
    else m.set(k, [x]);
  }
  return [...m];
}
export function size(n: number): string {
  const u = ['Б', 'КБ', 'МБ', 'ГБ', 'ТБ'];
  let i = 0;
  while (n >= 1024 && i < 4) {
    n /= 1024;
    i++;
  }
  return `${i <= 1 ? Math.round(n) : n.toFixed(1).replace('.', ',')} ${u[i]}`;
}
/** 2026-12-29 10:18 → 29.12.2026 о 10:18 */
export function when(t: string): string {
  const m = /^(\d{4})-(\d\d)-(\d\d)[ T](\d\d:\d\d)/.exec(t);
  return m ? `${m[3]}.${m[2]}.${m[1]} о ${m[4]}` : t;
}

// ---------- Діалоги ----------
export interface Ask {
  title: string;
  text?: string;
  /** Перша кнопка головна */
  buttons: string[];
  rows?: HTMLElement[];
  danger?: boolean;
  password?: boolean;
  /** Слово, яке треба ввести, щоб перша кнопка ожила */
  word?: string;
  /** Звичайне поле з початковим значенням */
  input?: string;
}
export interface Answer {
  /** Номер кнопки, -1 якщо закрито */
  n: number;
  pass: string;
}
export function ask(a: Ask): Promise<Answer> {
  return new Promise((done) => {
    const d = el('dialog', a.rows?.length ? 'dlg wide' : 'dlg');
    const title = el('h1', '', a.title);
    title.id = 'dlg-title';
    d.setAttribute('aria-labelledby', 'dlg-title');
    const pass = el('input', 'field');
    pass.type = a.word || a.input !== undefined ? 'text' : 'password';
    pass.spellcheck = false;
    // На малому екрані текст над полем може прокрутитися: що вводити, видно й тут
    if (a.word) pass.placeholder = a.word;
    pass.maxLength = 200;
    pass.autocomplete = 'off';
    pass.setAttribute('aria-label', a.word || a.input !== undefined ? 'Назва диска' : 'Пароль');
    const end = (n: number): void => {
      const r = { n, pass: pass.value };
      pass.value = '';
      d.close();
      d.remove();
      done(r);
    };
    const acts = el('div', 'dlg-acts');
    a.buttons.forEach((t, i) => {
      const b = el('button', `btn ${i ? 'ghost' : a.danger ? 'bad' : 'main'}`, t);
      b.type = 'button';
      b.addEventListener('click', () => end(i));
      if (a.word && i === 0) {
        b.disabled = true;
        pass.addEventListener('input', () => { b.disabled = pass.value.trim().toLowerCase() !== a.word!.trim().toLowerCase(); });
      }
      acts.prepend(b);
    });
    d.append(title);
    if (a.text) d.append(el('p', 'dlg-text', a.text));
    if (a.rows?.length) d.append(el('div', 'panel dlg-rows', ...a.rows));
    if (a.input !== undefined) pass.value = a.input;
    const typed = a.password || a.word || a.input !== undefined;
    if (typed) d.append(pass);
    d.append(acts);
    d.addEventListener('cancel', (e) => {
      e.preventDefault();
      end(-1);
    });
    pass.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && !a.word) end(0);
    });
    document.body.append(d);
    d.showModal();
    // Небезпечне не можна підтвердити випадковим Enter
    if (typed) { pass.focus(); pass.select(); }
    else ((a.danger ? acts.firstElementChild : acts.lastElementChild) as HTMLElement | null)?.focus();
  });
}
export const yes = async (a: Ask): Promise<boolean> => (await ask(a)).n === 0;

// ---------- Поступ ----------
let onStep: ((text: string, part: number) => void) | null = null;
export async function listenSteps(): Promise<void> {
  await tauri.event.listen<{ text: string; part: number }>('step', (e) => onStep?.(e.payload.text, e.payload.part));
}
/** Смуга зʼявляється, лише якщо дія справді триває: перемикач на пів секунди вікна не блимає */
export async function busy<T>(title: string, fn: () => Promise<T>, o: { delay?: number; stop?: boolean; sub?: string } = {}): Promise<T> {
  const d = el('dialog', 'dlg busy');
  const sub = el('p', 'dlg-text', o.sub ?? '');
  const bar = el('progress');
  bar.max = 1;
  bar.setAttribute('aria-label', title);
  d.append(el('h1', '', title), sub, bar);
  if (o.stop !== false) {
    const b = el('button', 'btn ghost', 'Скасувати');
    b.type = 'button';
    b.addEventListener('click', () => {
      b.disabled = true;
      b.textContent = 'Скасовую…';
      void call('stop');
    });
    d.append(el('div', 'dlg-acts', b));
  }
  d.addEventListener('cancel', (e) => e.preventDefault());
  const was = onStep;
  onStep = (t, p) => {
    sub.textContent = t;
    if (p > 0) bar.value = Math.min(p, 1);
  };
  document.body.append(d);
  const back = document.activeElement as HTMLElement | null;
  const timer = setTimeout(() => d.showModal(), o.delay ?? 0);
  try {
    return await fn();
  } finally {
    clearTimeout(timer);
    onStep = was;
    if (d.open) d.close();
    d.remove();
    back?.focus({ preventScroll: true });
  }
}

// ---------- Нижня смуга ----------
export const need = { explorer: false, reboot: false };
let fade = 0;
export function showBar(text: string, undo?: () => unknown): void {
  clearTimeout(fade);
  // Просте повідомлення зникає саме, а те, що просить дії, лишається
  if (!undo && !need.explorer && !need.reboot) fade = window.setTimeout(() => (byId('bar').hidden = true), 10000);
  const b = byId('bar');
  const acts = el('div', 'acts');
  if (undo) acts.append(btn('Скасувати', 'ghost', undo));
  if (need.explorer && !need.reboot) {
    acts.append(
      btn('Перезапустити Провідник', 'main', async () => {
        await busy('Перезапускаю Провідник', () => call('system', { what: 'explorer' }), { stop: false });
        need.explorer = false;
        showBar('Провідник перезапущено.');
      }, 'Щоб зміни стало видно'),
    );
  }
  if (need.reboot) {
    acts.append(
      btn('Перезавантажити ПК', 'main', async () => {
        if (await yes({ title: 'Перезавантажити зараз?', text: 'Збережіть відкриті документи. Компʼютер перезавантажиться одразу.', buttons: ['Перезавантажити', 'Не зараз'] })) await call('system', { what: 'reboot' });
      }, 'Щоб зміни подіяли'),
    );
  }
  const hide = el('button', 'btn ghost', 'Сховати');
  hide.type = 'button';
  hide.addEventListener('click', () => (b.hidden = true));
  acts.append(hide);
  b.replaceChildren(el('span', '', text), acts);
  b.hidden = false;
}
