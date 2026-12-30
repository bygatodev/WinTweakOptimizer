// Відомості: коротко, а під кнопкою все, що знає про себе залізо.
import { ask, btn, busy, call, el, group, groupBy, icon, row, segment, showBar, size, tile, toggle, yes } from './ui.js';
import { lang, tr } from './tr.js';
import { S, type Opts } from './state.js';
import { draw, nowPage, shell, wait, type Shell } from './pages.js';
import { chart } from './chart.js';

interface Fact { g: string; k: string; v: string }
interface Part { id: string; name: string; rows: { k: string; v: string; own: boolean }[] }
interface Battery { name: string; now: number; full: number; volts: number; watts: number | null; temp: number | null; left: number | null; plugged: boolean; charging: boolean; health: number | null; charge: number | null }
interface Card { name: string; temp: number | null; watts: number | null; limit: number | null; load: number | null; mhz: number | null; fan: number | null; used: number | null; all: number | null }
let facts: Fact[] | null = null;
let parts: Part[] | null = null;
let full = false;
let secret = false;
const HEAD: [string, string, string][] = [
  ['pc', 'Компʼютер', 'info'], ['board', 'Материнська плата', 'sys'], ['bios', 'BIOS', 'sys'], ['cpu', 'Процесор', 'bolt'], ['ram', 'Памʼять', 'svc'], ['stick', 'Памʼять', 'svc'], ['gpu', 'Відеокарта', 'game'],
  ['screen', 'Дисплей', 'look'], ['disk', 'Диск', 'disk'], ['battery', 'Акумулятор', 'start'], ['net', 'Мережа', 'net'], ['safe', 'Захист', 'shield'], ['devices', 'Пристрої', 'apps'], ['broken', 'Пристрої з помилками', 'tools'],
];
const headOf = (id: string): string => HEAD.find((h) => h[0] === id)?.[1] ?? '';
export async function infoPage(): Promise<void> {
  const s = shell('info', 'Відомості', full ? 'Усе, що повідомляють прошивка, пристрої й Windows.' : 'Що всередині компʼютера.');
  if (full) return fullPage(s);
  if (!facts) {
    wait(s, 'Збираю відомості…');
    facts = await call<Fact[]>('info');
  }
  if (!s.live()) return;
  const all = groupBy(facts, (f) => f.g);
  s.acts(btn('Оновити', 'ghost', () => { facts = null; return draw('info'); }), btn('Повна інформація', 'main', () => { full = true; return draw('info'); }));
  const mine = S.signed && group('WinTweakOptimizer', [...updateRows(), langRow()]);
  s.body.replaceChildren(...(mine ? [mine] : [group('WinTweakOptimizer', [langRow()])]), ...all.map(([g, l]) => group(g, l.map((f) => kv(f.k, f.v)))));
}
const kv = (k: string, v: string, own = false): HTMLElement => {
  const e = el('div', 'kv', el('span', 'dim', k), el('span', own && !secret ? 'hidden-value' : '', own && !secret ? 'сховано' : v));
  e.dataset['find'] = `${k} ${v}`.toLowerCase();
  return e;
};
function langRow(): HTMLElement {
  const all = ['auto', 'uk', 'en'];
  const pick = segment(['Як у Windows', 'Українська', 'English'], all.indexOf(S.lang), async (i) => {
    await call('lang_set', { lang: all[i] });
    location.reload();
  });
  // Свою мову має впізнати й той, хто випадково ввімкнув чужу
  (pick.children[1] as HTMLElement).translate = false;
  return row({ name: 'Мова програми', desc: 'Українська для Windows українською та російською, для решти англійська. Тут можна вибрати самому.' }, pick);
}
function toText(list: Part[], own: boolean): string {
  return list.map((p) => [[headOf(p.id), p.name].filter(Boolean).map(tr).join(': '), ...p.rows.filter((r) => own || !r.own).map((r) => `  ${tr(r.k)}: ${tr(r.v)}`)].join('\r\n')).join('\r\n\r\n');
}
async function fullPage(s: Shell): Promise<void> {
  if (!parts) {
    wait(s, 'Опитую пристрої…');
    parts = await call<Part[]>('hw_all');
  }
  if (!s.live()) return;
  const list = parts;
  s.acts(
    btn('Назад', 'ghost', () => { full = false; void call('hw_close'); return draw('info'); }),
    btn('Копіювати', 'soft', async () => { await navigator.clipboard.writeText(toText(list, secret)); showBar(secret ? 'Скопійовано разом із серійними номерами.' : 'Скопійовано без серійних номерів.'); }),
    btn('Зберегти у файл', 'soft', async () => { const f = await call<string>('text_save', { name: 'WinTweakOptimizer hardware', text: toText(list, secret) }); if (f) showBar(`Збережено: ${f}`); }),
  );
  const q = el('input', 'field');
  q.type = 'search';
  q.placeholder = tr('Знайти у відомостях');
  q.setAttribute('aria-label', tr('Знайти у відомостях'));
  q.maxLength = 100;
  const eye = btn(secret ? 'Сховати серійні номери' : 'Показати серійні номери', 'ghost', () => { secret = !secret; return draw('info'); });
  const live = el('div', 'grid four');
  const box = el('div');
  const none = el('p', 'dim', 'Нічого не знайдено.');
  none.hidden = true;
  const cards = list.map((p) => {
    const e = el('section', 'group', el('h2', 'part-head', icon(HEAD.find((h) => h[0] === p.id)?.[2] ?? 'info', 16), el('span', '', headOf(p.id)), p.name ? el('span', 'dim', p.name) : null), el('div', 'panel', ...p.rows.map((r) => kv(r.k, r.v, r.own))));
    e.dataset['find'] = `${tr(headOf(p.id))} ${p.name}`.toLowerCase();
    return e;
  });
  q.addEventListener('input', () => {
    const t = q.value.trim().toLowerCase();
    let any = false;
    for (const c of cards) {
      const whole = !t || c.dataset['find']!.includes(t);
      let some = false;
      for (const r of c.querySelectorAll<HTMLElement>('.kv')) {
        r.hidden = !whole && !r.dataset['find']!.includes(t) && !(r.textContent ?? '').toLowerCase().includes(t);
        some ||= !r.hidden;
      }
      c.hidden = !whole && !some;
      any ||= !c.hidden;
    }
    none.hidden = any;
  });
  box.append(...cards, none);
  s.body.replaceChildren(live, el('div', 'apps-top', q, eye), box);
  await watch(s, live);
}
const dot = (n: number, d = 1): string => n.toFixed(d).replace('.', ',');
/** Живі показники, доки сторінка на екрані. Пішли з неї: відеокарту відпускаємо, щоб могла заснути */
async function watch(s: Shell, box: HTMLElement): Promise<void> {
  const watts: number[] = [];
  const temps: number[] = [];
  const row4 = (title: string, value: string, sub: string, data: number[], tint: string, max: number): HTMLElement => {
    const t = tile(title, value, sub);
    if (data.length > 1) t.box.append(chart(title, [{ tint, data }], { n: 40, max: Math.max(max, ...data) }));
    return t.box;
  };
  const step = async (): Promise<void> => {
    if (!s.live() || !full) {
      if (nowPage() !== 'info') void call('hw_close');
      return;
    }
    if (!document.hidden) {
      try {
        const l = await call<{ batteries: Battery[]; cards: Card[] }>('hw_live');
        if (!s.live()) return void step();
        const out: HTMLElement[] = [];
        for (const b of l.batteries) {
          const w = b.watts === null ? null : Math.abs(b.watts);
          if (w !== null) watts.push(w);
          if (watts.length > 40) watts.shift();
          const state = b.charging ? 'заряджається' : b.watts !== null && b.watts < 0 ? 'від акумулятора' : b.plugged ? 'від мережі' : 'від акумулятора';
          out.push(row4(b.charging ? 'Заряджання' : 'Споживання', w !== null ? `${dot(w)} Вт` : 'від мережі', w !== null ? state : 'Windows рахує його лише від акумулятора', watts, 'gold', 20));
          out.push(tile('Заряд', b.charge !== null ? `${b.charge}%` : '…', b.left ? `вистачить на ${Math.floor(b.left / 60)} год ${b.left % 60} хв` : state).box);
          if (b.health !== null) out.push(tile('Стан акумулятора', `${b.health}%`, b.health >= 80 ? 'у нормі' : b.health >= 60 ? 'помітно зношений' : 'час міняти').box);
        }
        for (const c of l.cards) {
          if (c.temp !== null) temps.push(c.temp);
          if (temps.length > 40) temps.shift();
          const more = [c.load !== null && `${c.load}%`, c.watts !== null && `${dot(c.watts)} Вт`, c.mhz !== null && `${c.mhz} МГц`].filter(Boolean).join(' · ');
          out.push(row4(l.cards.length > 1 ? c.name : 'Відеокарта', c.temp !== null ? `${c.temp} °C` : 'спить', more || c.name, l.cards.length > 1 ? [] : temps, 'green', 90));
          if (c.used !== null && c.all) out.push(tile('Відеопамʼять', size(c.used), `зайнято з ${size(c.all)}`).box);
        }
        box.replaceChildren(...out);
        box.hidden = !out.length;
      } catch {
        box.hidden = true;
        return;
      }
    }
    setTimeout(() => void step(), 2000);
  };
  await step();
}
export interface News { version: string; notes: string[] }
/** Нова версія, про яку вже відомо: її показує й «Огляд» */
export let fresh: News | null = null;
export async function lookForUpdate(asked: boolean): Promise<News | null> {
  fresh = await call<News | null>('update_check', { asked });
  return fresh;
}
function updateRows(): HTMLElement[] {
  const v = `Версія ${S.version}${S.portable ? ', портативна' : ''}`;
  const main = fresh
    ? row({ name: v, desc: `Є новіша: ${fresh.version}.` }, btn(`Оновити до ${fresh.version}`, 'main', () => renew(fresh)))
    : row({ name: v, desc: 'Нові версії виходять на GitHub. Встановиться лише та, що має підпис автора.' }, btn('Перевірити оновлення', 'soft', async () => {
      const n = await busy('Питаю GitHub', () => lookForUpdate(true), { delay: 300, stop: false });
      if (nowPage() === 'info') draw('info');
      if (n) await renew(n);
      else showBar('У вас найновіша версія.');
    }));
  let on = S.opts.updates;
  const sw = toggle('Перевіряти раз на день', on, async () => {
    S.opts = await call<Opts>('update_auto', { on: !on });
    on = S.opts.updates;
    sw.setAttribute('aria-checked', String(on));
  });
  return [
    main,
    row({ name: 'Перевіряти раз на день', desc: 'Це єдине звернення програми до інтернету без вашого натискання: вона лише питає GitHub про номер версії й нічого про вас не надсилає.' }, sw),
    row({ name: 'Оновити з файла', desc: 'Якщо інсталятор і файл .sig уже завантажено, наприклад для ПК без інтернету.' }, btn('Вибрати файл', 'soft', () => renew(null))),
  ];
}
/** Без `known` людина вибирає файл сама */
export async function renew(known: News | null): Promise<void> {
  const n = known ?? (await call<News | null>('update_pick'));
  if (!n) return;
  // Рядок може мати дві мови: «українською | in English»
  const notes = n.notes.map((t) => t.split(' | ')[lang() === 'en' ? 1 : 0] ?? t.split(' | ')[0]!);
  const news = notes.length ? `\n\nЩо нового:\n${notes.map((t) => `• ${t}`).join('\n')}` : '';
  if (!(await yes({ title: `Оновити до ${n.version}?`, text: `Підпис автора правильний. Налаштування й записи про зміни лишаться.${S.portable ? '' : ' Це вікно закриється, далі відкриється інсталятор.'}${news}`, buttons: [`Оновити до ${n.version}`, 'Не зараз'] }))) return;
  if (known) await busy('Завантажую оновлення', () => call('update_get'));
  await busy('Готую оновлення', () => call('update_run'), { stop: false });
  if (S.portable) await ask({ title: 'Оновлено', text: 'Закрийте WinTweakOptimizer і відкрийте знову: запуститься нова версія.', buttons: ['Добре'] });
}
