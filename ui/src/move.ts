// Перенесення: зберегти все в один файл і повернути на чистій Windows.
import { ask, btn, busy, call, check, errText, group, need, note, row, showBar, yes, type Check } from './ui.js';
import { apply, extra, S, showPlan, usePoint, type After, type Opts } from './state.js';
import { dropStore, draw, nowPage, open, storeApps, type Shell } from './pages.js';

interface EnvRow { name: string; desc: string; secret: boolean }
const want = new Map<string, boolean>();

export function movePage(s: Shell): void {
  s.acts(btn('Відновити з файла', 'ghost', () => startRestore('pick')), btn('Зберегти у файл', 'main', save));
  if (S.opts.savedAt) s.body.append(note(`Останнє збереження: ${S.opts.savedAt}, ${S.opts.savedTo ?? ''}.${S.opts.dirty ? ` Відтоді змін: ${S.opts.dirty}.` : ' Відтоді нічого не змінилося.'}`));
  const how: [string, string][] = [
    [`Збережіть файл не на диск ${S.drive}`, 'Перевстановлення його зітре. Підійде інший диск, флешка або NAS.'],
    ['Покладіть поруч портативну версію', 'Тоді на новій Windows нічого не треба шукати: WinTweakOptimizer сам побачить збереження й запропонує відновити.'],
    ['На новій Windows спершу встановіть оновлення', 'Разом із ними прийдуть драйвери й winget, без якого програми не завантажаться.'],
    ['Відновіть', 'Програма покаже, що є у файлі. Зніміть зайве, решту вона зробить сама й попросить перезавантажити ПК.'],
  ];
  s.body.append(
    group('Що зберегти', S.parts.map(([id, name, desc, on]) => {
      const c = check({ name, desc }, want.get(id) ?? on, () => want.set(id, c.box.checked));
      return c.row;
    })),
    group('Як це працює', how.map((h, i) => row({ name: `${i + 1}. ${h[0]}`, desc: h[1] }))),
  );
}
/** Вибір змінних середовища: номери вибраних або null, якщо відмовилися */
async function pickEnv(rows: EnvRow[], title: string, text: string, buttons: string[], on: (r: EnvRow) => boolean): Promise<number[] | null> {
  const all: Check[] = rows.map((r) => check({ name: r.name, desc: r.desc, tag: r.secret ? ['схоже на ключ', 'care'] : undefined }, on(r)));
  if (!(await yes({ title, text, buttons, rows: all.map((c) => c.row) }))) return null;
  return all.flatMap((c, i) => (c.box.checked ? [i] : []));
}
async function save(): Promise<void> {
  let parts = S.parts.filter((p) => want.get(p[0]) ?? p[3]).map((p) => p[0]);
  if (!parts.length) throw 'Позначте, що зберегти.';
  const to = await call<{ sys: boolean; env: EnvRow[] } | null>('save_pick');
  if (!to) return;
  if (to.sys && !(await yes({ title: 'Це диск із Windows', text: 'Якщо перевстановите Windows, файл зникне разом із нею. Можна зберегти тут, а потім скопіювати на інший диск.', buttons: ['Усе одно зберегти', 'Скасувати'] }))) return;
  let pass = '';
  if (parts.includes('wifi')) {
    const a = await ask({ title: 'Пароль для мереж Wi-Fi', text: 'Не менше 8 знаків. Без нього паролі Wi-Fi з файла не дістати, і відновити його не можна.', buttons: ['Далі', 'Скасувати'], password: true });
    if (a.n !== 0) return;
    if ([...a.pass].length < 8) throw 'Пароль закороткий: треба щонайменше 8 знаків.';
    const b = await ask({ title: 'Ще раз той самий пароль', buttons: ['Зберегти', 'Скасувати'], password: true });
    if (b.n !== 0) return;
    if (a.pass !== b.pass) throw 'Паролі різні. Нічого не збережено.';
    pass = a.pass;
  }
  let env: number[] = [];
  if (parts.includes('env')) {
    if (!to.env.length) parts = parts.filter((p) => p !== 'env');
    else {
      const e = await pickEnv(to.env, 'Змінні середовища', 'У файлі вони лежатимуть відкритим текстом. Те, що схоже на ключ чи пароль, не позначено.', ['Далі', 'Скасувати'], (r) => !r.secret);
      if (!e) return;
      env = e;
    }
  }
  interface Saved { file: string; size: string; tweaks: number | null; winget: number | null; programs: number | null; wifi: number | null; drivers: number | null; warn: string[]; opts: Opts }
  const r = await busy('Зберігаю', () => call<Saved>('save_run', { parts, pass, env }));
  pass = '';
  S.opts = r.opts;
  const say = [`Файл: ${r.file}, ${r.size}`];
  if (r.tweaks) say.push(`Налаштувань: ${r.tweaks}`);
  if (parts.includes('apps')) say.push(`Програм завантажаться самі: ${r.winget ?? 0} з ${r.programs ?? 0}. Повний перелік теж у файлі.`);
  if (r.wifi) say.push(`Мереж Wi-Fi: ${r.wifi}`);
  if (r.drivers) say.push(`Драйверів: ${r.drivers}`);
  if (nowPage() === 'move') draw('move');
  await ask({ title: 'Збережено', text: [...say, ...r.warn].join('\n'), buttons: ['Добре'] });
}

interface Opened {
  pc: string;
  os: string;
  created: string;
  other: boolean;
  parts: string[];
  n: Record<string, number>;
  tweaks: string[];
  dnsIp: string;
  dnsKit: string;
  start: string[];
  samePc: boolean;
  env: EnvRow[];
  junk: string[];
  programs: number;
}
export async function startRestore(from: 'pick' | 'found' | 'asked'): Promise<void> {
  const d = await call<Opened | null>('open_save', { from });
  if (!d) return;
  const rows: [string, Check][] = [];
  for (const [id, name, text] of S.parts) {
    const n = d.n[id] ?? 0;
    if (!d.parts.includes(id) || !n) continue;
    let desc = text;
    let tag: [string, string] | undefined;
    let on = id !== 'pins' && id !== 'env';
    let info = id === 'pins' || id === 'dns' ? '' : String(n);
    // Що саме зміниться, а не лише скільки: файл міг скласти хтось інший
    if (id === 'dns') {
      if (d.dnsKit) desc = `${d.dnsKit}: ${d.dnsIp || 'адреси дає мережа'}`;
      else {
        on = false;
        tag = ['невідомий DNS', 'risk'];
        desc = `Адреси: ${d.dnsIp}. Хто керує DNS, той може підмінити сайти. Позначайте, лише якщо це ваш сервер.`;
      }
    }
    if (id === 'start') desc = `Вимкнеться: ${d.start.slice(0, 15).join(', ')}${d.start.length > 15 ? ` та ще ${d.start.length - 15}` : ''}.`;
    if (id === 'env') desc = 'Спершу покажемо список. Беріть лише те, що впізнаєте: такі змінні впливають на запуск програм.';
    if (id === 'pins') desc = 'Лише з власного збереження: ярлик може запускати не те, що на ньому написано.';
    if (id === 'drivers' && !d.samePc) {
      on = false;
      tag = ['з іншого ПК', 'care'];
    }
    rows.push([id, check({ name, desc, tag, info }, on)]);
  }
  if (!rows.length) throw 'У файлі немає нічого, що можна відновити.';
  const from_ = [d.pc, d.os, d.created && `збережено ${d.created}`].filter(Boolean).join(', ');
  const text = `${from_ ? `${from_}. ` : ''}${d.other ? 'Там була інша Windows, тож частину вигляду панелі завдань і Пуску буде пропущено. ' : ''}\nБеріть лише власне збереження. Зніміть галочку з того, чого не треба.`;
  if (!(await yes({ title: 'Відновити', text, buttons: ['Далі', 'Скасувати'], rows: rows.map((r) => r[1].row) }))) return;
  const pick = new Set(rows.filter((r) => r[1].box.checked).map((r) => r[0]));
  let pass = '';
  if (pick.has('wifi')) {
    const a = await ask({ title: 'Пароль для мереж Wi-Fi', text: 'Той, який ви придумали під час збереження.', buttons: ['Далі', 'Пропустити Wi-Fi'], password: true });
    if (a.n === 0) pass = a.pass;
    else pick.delete('wifi');
  }
  let env: number[] = [];
  if (pick.has('env')) {
    env = (d.env.length ? await pickEnv(d.env, 'Змінні середовища з файла', 'Позначте лише те, що впізнаєте. Нічого не позначено навмисно.', ['Далі', 'Пропустити'], () => false) : null) ?? [];
    if (!env.length) pick.delete('env');
  }
  if (!pick.size || !(await usePoint('відновлення з файла'))) return;
  const ok: string[] = [];
  const bad: string[] = [];
  const notes: string[] = [];
  if (pick.has('tweaks')) {
    const list = S.tweaks.filter((t) => d.tweaks.includes(t.id));
    const miss = d.n['tweaks']! - list.length;
    const on = (): number => list.filter((t) => t.st === 'on').length;
    const was = on();
    if (was < list.length) await showPlan('Налаштування WinTweakOptimizer', `Те, що було ввімкнено, а тут іще ні.${miss > 0 ? ` Ще ${miss} не стосуються цього ПК.` : ''} Позначене «знижує захист» увімкніть самі, якщо воно вам потрібне.`, list, false);
    ok.push(`налаштування (${on()} з ${list.length}${on() === was ? ', нових не вмикали' : ''})`);
  }
  const parts = [...pick].filter((p) => !['tweaks', 'junk', 'apps'].includes(p));
  if (parts.length) {
    const r = await busy('Відновлюю', () => call<{ ok: string[]; bad: string[]; notes: string[]; after: After }>('restore_run', { parts, pass, env, byTweaks: pick.has('tweaks') }));
    pass = '';
    ok.push(...r.ok);
    bad.push(...r.bad);
    notes.push(...r.notes);
    apply(r.after);
  }
  if (pick.has('junk')) {
    const have = (await busy('Дивлюся, які застосунки є', storeApps, { stop: false })).filter((a) => d.junk.includes(a.id));
    if (have.length) {
      const all = have.map((a) => check({ name: a.name, desc: a.info }, true));
      const go = await yes({ title: 'Прибрати зайві застосунки', text: 'Минулого разу ви їх видалили.', buttons: ['Видалити вибрані', 'Лишити'], rows: all.map((c) => c.row), danger: true });
      const drop = have.filter((_, i) => all[i]!.box.checked);
      if (go && drop.length) {
        await dropStore(drop, true);
        ok.push('зайві застосунки');
      }
    }
  }
  if (pick.has('apps')) {
    try {
      const r = await busy('Програми', () => call<{ need: string[]; listed: boolean }>('restore_apps'));
      if (r.need.length) {
        const all = r.need.map((id) => check({ name: id }, true));
        const go = await yes({ title: `Встановити програми: ${r.need.length}`, text: 'Завантажаться найновіші версії, в окремому вікні. Зніміть галочку з непотрібного.', buttons: ['Встановити вибрані', 'Не зараз'], rows: all.map((c) => c.row) });
        const ids = r.need.filter((_, i) => all[i]!.box.checked);
        if (go && ids.length) {
          await busy('Готую встановлення', () => call('install_apps', { ids }));
          ok.push('програми (встановлюються)');
        }
      }
      if (r.listed) notes.push('Повний перелік колишніх програм лежить на столі: «Програми зі збереження.txt». Чого не встановилося само, візьміть звідти.');
    } catch (e) {
      bad.push(`програми: ${errText(e)}`);
    }
  }
  need.reboot = true;
  extra.run = -1;
  open('home');
  await ask({
    title: bad.length ? 'Відновлено не все' : 'Відновлено',
    text: [`Готово: ${ok.join(', ') || 'нічого'}.`, bad.length ? `Не вийшло:\n${bad.join('\n')}` : '', notes.join('\n'), 'Не сподобалося? «Мої зміни», «Скасувати відновлення». Перезавантажте ПК, коли програми встановляться.'].filter(Boolean).join('\n\n'),
    buttons: ['Добре'],
  });
  showBar('Відновлення завершено. Подіє повністю після перезавантаження.');
}
