// Підставне ядро: відповідає так само, як app/src/cmd.rs, але все тримає в памʼяті сторінки.
(() => {
  const calls = (window.__calls = []);
  const fail = (window.__fail = {}); // назва команди → текст помилки
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  let step = () => {};
  let stopped = false;
  let tweaks;
  const used = {};
  const opts = { point: true, dirty: 0, savedAt: null, savedTo: null, dns: false, restore: null, extra: [], focus: false, updates: true };
  const undo = (k, n) => { if (!opts.extra.some((x) => x[0] === k)) opts.extra.push([k, n]); return { ...opts, extra: [...opts.extra] }; };
  const mode = location.search.includes('setup') ? 'install' : location.search.includes('remove') ? 'remove' : 'app';
  const steps = async (n, name) => {
    stopped = false;
    for (let i = 0; i < n; i++) {
      step({ payload: { text: `${name} ${i + 1}`, part: i / n } });
      await sleep(60);
      if (stopped) throw 'Скасовано';
    }
  };
  const after = (ids, bad = []) => ({ st: Object.fromEntries(tweaks.filter((t) => ids.includes(t.id)).map((t) => [t.id, t.st])), used: { ...used }, bad, opts: { ...opts } });
  const env = [{ name: 'MY_VAR', desc: 'C:\\Моє', secret: false }, { name: 'API_KEY', desc: 'значення приховано, знаків: 32', secret: true }, { name: 'Path', desc: 'C:\\Tools', secret: false }];
  const parts = [['tweaks', 'Налаштування WinTweakOptimizer', 'Усе, що зараз увімкнено на сторінках налаштувань, хоч би хто його вмикав.', true], ['person', 'Вигляд і звички Windows', 'Миша, клавіатура, Провідник.', true], ['apps', 'Список програм', 'Після перевстановлення програми завантажаться самі через winget. Чого там немає, буде в окремому переліку. Налаштування самих програм не зберігаються.', true], ['junk', 'Видалені застосунки Windows', 'Те зайве, що ви вже прибрали, прибереться знову.', true], ['start', 'Вимкнене автозавантаження', 'Програми, яким ви заборонили стартувати з Windows.', true], ['dns', 'DNS', 'Вибрані вручну адреси та шифрування.', true], ['env', 'Змінні середовища й Path', 'Лежать у файлі відкритим текстом, а в них бувають ключі доступу. Перед збереженням покажемо список.', false], ['wifi', 'Мережі Wi-Fi', 'Зашифровано паролем, який ви зараз придумаєте.', false], ['drivers', 'Драйвери', 'Усі сторонні драйвери. Файл збільшиться на сотні мегабайтів чи більше.', false], ['pins', 'Закріплене в Пуску й на панелі', 'Повернеться, якщо версія Windows схожа, а програми вже встановлено. Може повернутися не повністю.', false]];
  const apps = [['a1', 'win32', '7-Zip 24.08 (x64)', 'Igor Pavlov', false], ['a2', 'win32', '<img src=x onerror=alert(1)>', 'Чужа назва з розміткою', false], ['Clipchamp.Clipchamp', 'store', 'Clipchamp', '1.2.3.0', true], ['Microsoft.WindowsCalculator', 'store', 'Калькулятор', '11.2', false]].map(([id, kind, name, info, junk]) => ({ id, kind, name, info, junk, broken: id === 'a2' }));
  const S = (id, name, cmd, place, on, x = {}) => ({ id, name, cmd, place, task: '', store: false, on, file: '', about: '', who: '', gone: false, ...x });
  const start = [
    S('s1', 'Steam', '"C:\\Program Files (x86)\\Steam\\steam.exe" -silent', 'лише для вас', true, { about: 'Steam Client Bootstrapper', who: 'Valve Corporation' }),
    S('s2', 'OneDrive', '"C:\\Program Files\\Microsoft OneDrive\\OneDrive.exe" /background', 'лише для вас', false, { about: 'Microsoft OneDrive', who: 'Microsoft Corporation' }),
    S('s4', 'Дуже довга назва програми, яку хтось колись поставив і забув прибрати', 'C:\\Program Files\\Дуже довга тека\\Ще довша тека з пробілами\\launcher-with-a-very-long-name-that-never-ends.exe --minimized --tray', 'для всіх, 32 біти', true, { gone: true }),
    S('s5', 'SpotifyMusic', 'SpotifyAB.SpotifyMusic_zpdnekdrzrea0', 'застосунок зі Store', true, { store: true, who: 'Microsoft Store' }),
    S('s3', 'Оновлювач', 'C:\\Tools\\upd.exe', 'Планувальник', true, { task: '\\Upd' }),
  ];
  const V = (id, label, fs, size, free, kind, x = {}) => ({ id, label, fs, size, free, size_t: `${Math.round(size / 1e9)} ГБ`, free_t: `${Math.round(free / 1e9)} ГБ`, kind, usb: false, system: false, dirty: false, can_check: fs !== 'ReFS', can_optimize: fs !== 'exFAT', checked: '', optimized: '', disk: 'CDE'.indexOf(id), ...x });
  const vols = [V('C', '', 'NTFS', 476e9, 210e9, 'SSD', { system: true, checked: '2026-12-20 10:15' }), V('D', 'Архів', 'NTFS', 4000e9, 200e9, 'HDD', { optimized: '2026-12-01 09:00' }), V('E', 'KINGSTON', 'exFAT', 64e9, 60e9, '', { usb: true, dirty: true })];
  let plan = true;
  const choices = [{ id: 'taskpos', name: 'Де стоїть панель завдань', desc: 'Знизу, згори чи збоку.', options: ['Знизу', 'Згори', 'Ліворуч', 'Праворуч'], now: 0 }, { id: 'startall', name: 'Усі програми в Пуску', desc: 'Як показувати повний перелік.', options: ['За категоріями', 'Сіткою', 'Списком'], now: -1 }];
  const menu = [{ id: 'm1', place: 'Файли', name: '7-Zip', what: 'C:\\Program Files\\7-Zip\\7-zip.dll', who: 'Igor Pavlov', on: true, bad: false }, { id: 'm2', place: 'Теки', name: 'Стати власником', what: 'cmd.exe /c takeown /f "%1" /r /d y && icacls "%1" /grant *S-1-5-32-544:F /t', who: 'Microsoft Corporation', on: true, bad: true }, { id: 'm3', place: 'Теки', name: 'Надати доступ до', what: 'C:\\Windows\\System32\\ntshrui.dll', who: 'Microsoft Corporation', on: false, bad: false }, { id: 'm4', place: 'Файли', name: '«Копіювати як шлях»', was: 'Copy as Path Menu', about: 'Копіює повний шлях до файла в лапках.', what: 'C:\\WINDOWS\\system32\\shell32.dll', who: 'Microsoft Corporation', on: true, bad: false }];
  const r = (k, v, own = false) => ({ k, v, own });
  const map = { key: '', mode: '', size: 0, pos: 0, cells: [], slow: 0, bad: 0, speed: 0, line: [], left: 0, done: false };
  const lang = new URLSearchParams(location.search).get('lang') ?? localStorage.getItem('lang') ?? 'auto';
  let seed = 7;
  const wave = (n) => { seed = (seed * 1103515245 + 12345) % 2147483648; return (seed / 2147483648) * n; };
  const api = {
    setup_info: () => ({ mode, version: '3.1', lang: lang === 'en' ? 'en' : 'uk', was: location.search.includes('was') ? '2.2' : '', desk: false }),
    async start() {
      const raw = await (await fetch('tweaks.json')).json();
      tweaks = raw.filter((t) => !t.old && !t.only_present && t.os !== '10').map((t, i) => ({ id: t.id, cat: t.cat, grp: t.grp, name: t.name, desc: t.desc, level: t.level ?? 'safe', rec: !!t.rec, restart: t.restart ?? '', keep: t.keep ?? '', st: i % 4 === 0 ? 'on' : i % 17 === 0 ? 'part' : 'off', kits: t.rec ? ['calm', 'max'] : t.cat === 'privacy' ? ['quiet', 'max'] : [] }));
      used[tweaks[1].id] = ['2026-12-20 09:05', true];
      const g = (id, grp, name, desc, btn, ask = null, long = false) => ({ id, grp, name, desc, btn, ask, long });
      return {
        version: '3.1', lang, portable: false, signed: true, moved: '', other: false, note: '', dropped: [], os: 'Windows 11 25H2', build: '26200.10251', win11: true, tweaks: tweaks.map((t) => ({ ...t })), used: { ...used }, found: location.search.includes('found') ? 'мій.wtsave' : null, returned: location.search.includes('back') ? [{ id: 'Clipchamp.Clipchamp', name: 'Clipchamp' }] : [], oldmenu: location.search.includes('back') ? ['c_takeown'] : [], unknown: [],
        cats: [['privacy', 'Приватність', 'Що Windows і програми знають про вас і кому це надсилають.'], ['perf', 'Швидкодія', 'Щоб компʼютер витрачав сили на ваші справи, а не на власні.'], ['net', 'Інтернет', 'Приватність, швидкість і стабільність мережі.'], ['look', 'Вигляд', 'Провідник, панель завдань, меню правої кнопки й вікна.'], ['system', 'Система', 'Оновлення, введення, звук і завантаження.'], ['guard', 'Захист', 'Угорі посилення захисту, внизу послаблення: туди лише свідомо.'], ['services', 'Служби', 'Перемикач вимикає службу зовсім. Показано лише ті, що є на цьому ПК.']],
        kits: [['calm', 'Спокійний', 'check', 'Без стеження, реклами й дрібних гальм. Нічого корисного не зникає.'], ['quiet', 'Без стеження', 'eye', 'Уся приватність, зокрема місце, хмара й дозволи застосунків.'], ['game', 'Для ігор', 'game', 'Процесор, відеокарта й мережа працюють на гру. Служби Xbox лишаються.'], ['max', 'Максимум', 'bolt', 'Усе для швидкості й приватності, навіть якщо це має ціну. Перегляньте список.']],
        tools: [g('sfc', 'Полагодити Windows', 'Перевірити системні файли', 'SFC знаходить і замінює пошкоджені файли Windows. До 15 хвилин.', 'Перевірити', null, true), g('dism', 'Полагодити Windows', 'Відновити образ Windows', 'DISM. Запускайте, якщо попередня перевірка не допомогла, потім повторіть її. До 20 хвилин, потрібен інтернет.', 'Відновити', null, true), g('chkdsk', 'Диск і драйвери', 'Перевірити й оптимізувати диски', 'Помилки файлової системи, TRIM для SSD, дефрагментація для HDD.', 'Відкрити'), g('space', 'Диск і драйвери', 'Що займає місце', 'Найбільші теки на системному диску.', 'Порахувати', null, true), g('olddrv', 'Диск і драйвери', 'Прибрати старі драйвери', 'Знаходить драйвери, для яких уже є новіші. Ті, що працюють, Windows видалити не дасть.', 'Знайти'), g('onedrive', 'Антивірус і програми', 'Видалити OneDrive', 'Файли в теці OneDrive на диску лишаться, але більше не синхронізуватимуться.', 'Видалити', ['Видалити OneDrive?', 'Спершу переконайтеся, що потрібні файли є на диску.', true], true), g('wake', 'Полагодити Windows', 'Що будить компʼютер', 'Коли ПК прокидається сам: остання причина, таймери й пристрої, яким це можна заборонити.', 'Подивитися'), g('netcheck', 'net', 'Перевірити звʼязок', 'Показує, де саме гальмує: Wi-Fi, провайдер чи DNS. Заодно помітить чужий проксі.', 'Перевірити'), g('dnsrace', 'net', 'Знайти найшвидший DNS', 'Міряє відповідь кожного з вашої мережі.', 'Поміряти'), g('netreset', 'net', 'Скинути мережу', 'Winsock і TCP/IP стають як після встановлення. Вручну вписані адреси зникнуть, потрібне перезавантаження.', 'Скинути', ['Скинути мережу?', 'Адреси доведеться вписати знову.', true], true)],
        parts, clean: [['usertemp', 'Система', 'Тимчасові файли програм', 'Те, що не міняли понад добу. Свіже й зайняте лишається.', true], ['wer', 'Система', 'Звіти про збої', 'Архів і черга звітів про помилки.', true], ['recycle', 'Лише за потреби', 'Кошик', 'Файли з Кошика зникнуть назавжди, на всіх дисках.', false]].map(([id, grp, name, desc, on]) => ({ id, grp, name, desc, on })),
        catalog: [['Щоб працювало інше', [['Microsoft.VCRedist.2015+.x64', 'Visual C++', 'Потрібне більшості ігор'], ['Microsoft.DotNet.DesktopRuntime.10', '.NET 10', 'Для нових програм']]]], drive: 'C:', opts: { ...opts },
      };
    },
    hardware: () => ({ cpu: 'Intel Core i5-13450HX', skip: [], run: 10 }),
    now: () => ({ live: { cpu: 5 + Math.round(wave(30)), mem: 34 + Math.round(wave(3)), down: wave(6e6), up: wave(1e6), read: wave(9e7), write: wave(4e7), mem_all: '31,7 ГБ', mem_used: '10,7 ГБ', disk_free: '210,7 ГБ', disk_all: '476,0 ГБ' }, open: !!window.__open }),
    stop: () => void (stopped = true),
    async set_tweaks({ ids, on }) {
      const done = [];
      const bad = [];
      for (const [i, id] of ids.entries()) {
        const t = tweaks.find((x) => x.id === id);
        step({ payload: { text: t.name, part: i / ids.length } });
        if (ids.length > 1) await sleep(15);
        if (stopped) break;
        if (id === window.__badTweak) bad.push([t.name, 'Windows не дозволила.']);
        else {
          t.st = on ? 'on' : 'off';
          if (on) used[id] = ['2026-12-29 12:00', true];
          else delete used[id];
        }
        done.push(id);
      }
      stopped = false;
      opts.dirty++;
      return after(done, bad);
    },
    revert_all() { for (const id of Object.keys(used)) { tweaks.find((t) => t.id === id).st = 'off'; delete used[id]; } opts.dns = false; opts.restore = null; opts.extra = []; return after(tweaks.map((t) => t.id)); },
    undo_restore() { opts.restore = null; return after(tweaks.map((t) => t.id)); },
    point: ({ enable }) => { if (window.__noPoint && !enable) throw 'Захист системи вимкнено.'; },
    point_opt: ({ on }) => void (opts.point = on),
    async clean_measure() { await sleep(200); return { usertemp: [734003200, ''], wer: [0, ''], recycle: [52428800, ''] }; },
    async clean_run({ ids }) { await steps(ids.length, 'Чищу'); return { sum: '700,0 МБ', bad: [] }; },
    autoclean_get: () => 'week', autoclean_set: () => null,
    async apps_list() { await sleep(150); return apps; }, apps_more: async () => { await sleep(100); const b = new Uint8Array(4096); for (let i = 0; i < 4096; i += 4) b.set([200, 90, 60, 255], i); const p = btoa(String.fromCharCode(...b)); return { a1: { pic: p, about: 'Архіватор: ZIP, 7z, RAR та інші', own: false }, a2: { pic: '', about: '<b>My own tool</b>', own: true }, 'Clipchamp.Clipchamp': { pic: p, about: 'Простий монтаж відео, частина функцій платна', own: false } }; }, app_command: () => 'C:\\Program Files\\7-Zip\\Uninstall.exe ', app_remove: () => null, store_remove: () => [], install_apps: () => null,
    features: () => [{ id: 'Sandbox', name: 'Пісочниця Windows', desc: 'Одноразова Windows у вікні.', hint: '', on: false, wait: false }, { id: 'SMB1', name: 'SMB 1', desc: 'Застарілий і небезпечний.', hint: 'off', on: true, wait: false }], feature_set: () => true,
    startup_list: () => start.map((x) => ({ ...x })), startup_set: ({ id, on }) => void (start.find((x) => x.id === id).on = on), startup_add: () => 'notepad',
    disks: () => [
      { n: 0, key: 'k0', locked: 'на ньому Windows', removable: false, name: 'Samsung SSD 980 PRO 1TB', kind: 'SSD', bus: 'NVMe', size: 1e12, size_t: '931,5 ГБ', serial: 'S5GX', firmware: '5B2Q', temp: 41, hours: 9120, life: 93, score: 93, mark: 'good', why: [], starts: 812, cuts: 14, errors: 0, spare: 100, written_t: '58,3 ТБ', read_t: '71,0 ТБ', past: [], attrs: [] },
      { n: 1, key: 'k1', locked: null, removable: false, name: 'WDC WD40EFRX', kind: 'HDD', bus: 'SATA', size: 4e12, size_t: '3,6 ТБ', serial: 'WCC7', firmware: '82.00', temp: 52, hours: 38200, life: null, score: 61, mark: 'care', why: [{ mark: 'care', what: 'Замінено зіпсованих секторів: 8', act: 'Зробіть перевірку поверхні: вона покаже, чи росте кількість поганих місць.' }, { mark: 'care', what: 'Гарячий: 52 °C', act: 'Перевірте вентилятори, пил і радіатор.' }], starts: 200, written_t: '', read_t: '', moved: 8, pending: 3, lost: 0, past: Array.from({ length: 30 }, (_, i) => ({ t: `2026-${i < 15 ? 11 : 12}-${String((i % 15) * 2 + 1).padStart(2, '0')}`, s: 80 - Math.floor(i / 3) * 2, c: 44 + (i % 5), b: Math.floor(i / 3), w: 0 })), attrs: [{ id: 5, cur: 100, worst: 100, limit: 36, raw: 8 }, { id: 197, cur: 100, worst: 100, limit: 0, raw: 3 }] },
      { n: 2, key: 'k2', locked: null, removable: true, name: 'Kingston DataTraveler', kind: '', bus: 'USB', size: 64e9, size_t: '59,6 ГБ', serial: '', firmware: '', temp: 0, hours: null, life: null, score: null, mark: 'good', why: [], starts: null, written_t: '', read_t: '', attrs: [] },
    ],
    surface_map: () => ({ ...map, on: false, cells: [...map.cells], line: [...map.line] }),
    async surface_scan({ key, quick }) {
      stopped = false;
      Object.assign(map, { key, mode: 'scan', size: 4e12, pos: 0, cells: Array(600).fill(0), line: [], slow: 0, bad: 0, speed: 0, left: 0, done: false });
      for (let i = 0; i < 600; i += quick ? 10 : 2) {
        for (let k = i; k < i + (quick ? 10 : 2); k++) map.cells[k] = k === 333 || k === 334 ? 4 : k % 97 === 0 ? 2 : k === 200 ? 3 : 1;
        Object.assign(map, { pos: ((i + 10) / 600) * 4e12, speed: 160e6 - i * 1e5, left: 600 - i, slow: map.cells.filter((c) => c === 2 || c === 3).length, bad: map.cells.filter((c) => c === 4).length * 3 });
        map.line.push(Math.round(160 - i / 8 + (i % 7) * 2));
        await sleep(25);
        if (stopped) throw 'Скасовано';
      }
      Object.assign(map, { done: true, left: 0, pos: 4e12 });
      return { ...map };
    },
    surface_stop: () => void (stopped = true),
    surface_victims: () => ['D:\\Фото\\2019\\IMG_0042.jpg'],
    async surface_heal() { await steps(4, 'Сектор'); return { saved: 4, fixed: 2, dead: 0 }; },
    async surface_erase({ key }) { stopped = false; Object.assign(map, { key, mode: 'erase', size: 64e9, pos: 64e9, cells: Array(600).fill(1), line: [40, 41, 40], slow: 0, bad: 0, done: true }); await sleep(200); return { failed: 0, clean: true, quick: false }; },
    hw_all: () => [
      { id: 'pc', name: 'Lenovo Legion', rows: [r('Модель', '82YA'), r('Серійний номер', 'PF4SECRET', true)] }, { id: 'cpu', name: 'Intel Core i5-13450HX', rows: [r('Ядра', '10'), r('Потоки', '16'), r('Кеш L3', '20 МБ')] },
      { id: 'stick', name: 'DIMM A', rows: [r('Обсяг', '16,0 ГБ'), r('Тип', 'DDR5'), r('Швидкість', '4800 МТ/с'), r('Виробник', 'Samsung')] }, { id: 'screen', name: 'BOE NE160QDM', rows: [r('Матриця', '16,0", 2560×1600'), r('Частота кадрів', '165 Гц')] },
      { id: 'battery', name: 'L22', rows: [r('Заводська ємність', '80,0 Вт·год'), r('Нинішня повна ємність', '74,1 Вт·год'), r('Циклів заряджання', '120')] },
    ],
    hw_live: () => ({ batteries: [{ name: 'L22', now: 52, full: 74, volts: 15.4, watts: -18.4 - Math.random() * 4, temp: null, left: 172, plugged: false, charging: false, health: 93, charge: 70 }], cards: [{ name: 'GeForce RTX 4060', temp: 44, watts: 12.3, limit: 115, load: 3, mhz: 210, fan: null, used: 1.2e9, all: 8.6e9 }] }),
    hw_close: () => null, text_save: ({ name }) => `D:\\${name}.txt`, lang_set: ({ lang }) => { localStorage.setItem('lang', lang); },
    choices: () => choices.map((c) => ({ ...c })), choice_set: ({ id, n }) => { const c = choices.find((x) => x.id === id); c.now = n; return undo(`choice_${id}`, c.name); },
    pause_get: () => window.__pause ?? '', pause_set: ({ days }) => { window.__pause = days ? '2027-01-06' : ''; if (days) return undo('pause', 'Пауза оновлень'); opts.extra = opts.extra.filter((x) => x[0] !== 'pause'); return { ...opts }; },
    focus_set: ({ on }) => { opts.focus = on; return after([]); },
    wake_get: () => ({ on: ['HID-compliant mouse', 'HID Keyboard Device'], off: ['Realtek PCIe GbE Family Controller'], last: 'Журнал пробуджень: 1', timers: 'Немає активних таймерів.', busy: 'DISPLAY:\nНемає.' }), wake_set: ({ name, allow }) => { if (window.__noWake) throw 'Windows не дозволила.'; return allow ? { ...opts } : undo('wake', 'Пристрої, що будять ПК'); },
    menu_list: () => menu.map((m) => ({ ...m })), menu_set: ({ id, on }) => { menu.find((m) => m.id === id).on = on; return undo('menu_cu', 'Пункти меню правої кнопки'); },
    history: () => [['2026-12-29 13:30', 'Увімкнено: p_ads Без реклами', false], ['2026-12-29 13:29', 'Увімкнено частково: u_widgets Без віджетів: відмовлено', true]],
    extra_undo: ({ key }) => { opts.extra = opts.extra.filter((x) => x[0] !== key); return { ...opts }; },
    startup_icons: () => { const b = new Uint8Array(4096); for (let i = 0; i < 4096; i += 4) b.set([40, 120, 220, 255], i); return { s1: btoa(String.fromCharCode(...b)), s2: 'AAAA' }; }, startup_show: () => null,
    boot_times: () => ({ boots: [['2026-12-28 08:12', 41200], ['2026-12-20 09:01', 38900]], slow: [['steam.exe', 'Steam', 6100], ['searchindexer.exe', 'Індекс пошуку', 2100]] }),
    app_left: () => { window.__left = 1; }, left_scan: async () => { await steps(3, 'Теки'); window.__left = (window.__left ?? 0) + 1; const still = window.__left < 2; return { name: '7-Zip 24.08 (x64)', still, rows: still ? [] : [{ kind: 'folder', path: 'C:\\Program Files\\7-Zip', sure: true, data: false, size: '5,1 МБ' }, { kind: 'key', path: 'HKCU\\Software\\7-Zip', sure: true, size: '' }, { kind: 'folder', path: 'C:\\Users\\Я\\AppData\\Roaming\\7z', sure: false, data: true, size: '1 КБ' }] }; },
    left_remove: ({ pick }) => ({ n: pick.length, bad: [], copy: 'C:\\Users\\Я\\Documents\\Залишки програм\\7-Zip' }),
    winget_search: async () => { await steps(2, 'Питаю winget'); return [{ id: 'VideoLAN.VLC', name: 'VLC media player', version: '3.0.21', next: '' }]; },
    winget_upgrades: async () => { await steps(2, 'Звіряю'); return [{ id: 'Mozilla.Firefox', name: 'Firefox', version: '140.0', next: '146.0' }, { id: 'Git.Git', name: 'Git', version: '2.50', next: '2.52' }]; }, returned_keep: () => null,
    volumes: () => (location.search.includes('nodisk') ? { list: [], plan: null } : { list: vols.map((v) => ({ ...v })), plan }),
    async volumes_run({ what, ids }) {
      const out = [];
      for (const id of ids) {
        const v = vols.find((x) => x.id === id);
        try { await steps(3, `Диск ${id}:`); } catch (e) { if (!out.length) throw e; break; }
        if (what === 'check' && id === 'D') out.push({ id, mark: 'risk', text: 'Є помилки, або диск не вдалося перевірити', words: 'Windows знайшла проблеми.\nЗапустіть chkdsk /spotfix.', fix: true });
        else { v[what === 'check' ? 'checked' : 'optimized'] = '2026-12-29 12:00'; out.push({ id, mark: 'good', text: what === 'check' ? 'Помилок немає' : v.kind === 'SSD' ? 'TRIM виконано' : 'Дефрагментовано', words: 'Проблем не знайдено.', fix: false }); }
      }
      return out;
    },
    volume_fix: () => null, async volume_speed() { await steps(4, 'Читаю'); return { read: 980e6, write: 870e6, read4: 32e6, write4: 41e6 }; }, async volume_space() { await steps(2, 'Теки'); return [['D:\\Фільми', '120,0 ГБ', 0.7], ['D:\\Фото', '30,0 ГБ', 0.2]]; }, volume_act: ({ id, what, name }) => { if (what === 'rename') vols.find((v) => v.id === id).label = name; }, volumes_plan: ({ on }) => void (plan = on),
    info: () => [{ g: 'Windows', k: 'Редакція', v: 'Windows 11 Pro' }, { g: 'Процесор і памʼять', k: 'Памʼять', v: '32 ГБ' }],
    async tool_run({ id }) { await steps(3, id); if (id === 'sfc') return { bar: '', title: 'Перевірку закінчено', text: 'Відповідь Windows:\n\nПорушень не знайдено.', reboot: false }; return id === 'space' ? { bar: '', title: 'Найбільші теки', text: '100 ГБ   C:\\Users\n30 ГБ   C:\\Windows', reboot: false } : { bar: 'Готово.', title: '', text: '', reboot: id === 'netreset' }; },
    drivers_find: () => [{ id: 'oem1.inf', name: 'NVIDIA', desc: 'nv.inf, 31.0', info: '900 МБ' }], drivers_drop: ({ ids }) => [ids.length, 0, 0],
    net_check: () => [{ k: 'До роутера', v: '2 мс', t: 'good' }, { k: 'До інтернету', v: '140 мс, губиться 10%', t: 'risk' }], dns_race: () => [{ id: 'cf', name: 'Cloudflare', ms: 9, lost: 0 }, { id: 'auto', name: 'Як дає мережа', ms: 22, lost: 1 }, { id: 'quad9', name: 'Quad9', ms: null, lost: 15 }],
    dns_rows: () => ({ kits: [{ id: 'auto', name: 'Як дає мережа', desc: 'Адреси від роутера чи провайдера' }, { id: 'cf', name: 'Cloudflare', desc: 'Швидкий, 1.1.1.1' }], cur: window.__dns ?? 'auto', doh: false, any: true, own: window.__dns === '' ? '1.1.1.1, 8.8.8.8' : '' }), dns_set: ({ id }) => { window.__dns = id === 'back' ? 'auto' : id; opts.dns = id !== 'back'; return { ...opts }; },
    system: () => null,
    save_pick: () => ({ sys: true, env }), async save_run() { await steps(4, 'Зберігаю'); Object.assign(opts, { savedAt: '2026-12-29 12:00', savedTo: 'D:\\мій.wtsave', dirty: 0 }); return { file: 'D:\\мій.wtsave', size: '1,2 МБ', tweaks: 57, winget: 12, programs: 20, wifi: 3, drivers: null, warn: [], opts: { ...opts } }; },
    open_save: () => { window.__open = false; return { pc: 'СТАРИЙ', os: 'Windows 11 25H2', created: '2026-12-01', other: false, parts: parts.map((p) => p[0]), n: { tweaks: 9, person: 40, apps: 2, junk: 1, start: 1, dns: 1, env: 3, wifi: 3, drivers: 5, pins: 1 }, tweaks: tweaks.slice(0, 8).map((t) => t.id), dnsIp: '203.0.113.66', dnsKit: '', start: ['Steam'], samePc: false, env, junk: ['Clipchamp.Clipchamp'], programs: 20 }; },
    async restore_run({ parts: p }) { await steps(p.length, 'Відновлюю'); opts.restore = { t: '2026-12-29 12:00', n: 42 }; return { ok: ['вигляд і звички'], bad: p.includes('wifi') ? ['мережі Wi-Fi: пароль не підійшов'] : [], notes: [], after: after(tweaks.map((t) => t.id)) }; },
    restore_apps: () => ({ need: ['7zip.7zip'], listed: true }),
    setup_install: () => sleep(300), setup_open: () => null, setup_portable: () => 'E:\\WinTweakOptimizer', setup_remove: () => sleep(300), update_pick: () => ({ version: '3.2', notes: ['Швидше відкривається', '<b>не розмітка</b>'] }), update_run: () => sleep(200), update_check: async () => { await sleep(50); return window.__new ? { version: '3.3', notes: ['Швидше | Faster'] } : null; }, update_auto: ({ on }) => { opts.updates = on; return { ...opts }; }, update_get: () => steps(3, 'Завантажую'),
  };
  window.__TAURI__ = {
    core: { invoke: async (cmd, args) => { calls.push([cmd, args]); if (!api[cmd]) throw `немає команди ${cmd}`; if (fail[cmd]) throw fail[cmd]; await sleep(5); return api[cmd](args ?? {}); } },
    event: { listen: async (_, fn) => ((step = fn), () => {}) },
    window: { getCurrentWindow: () => ({ minimize: async () => calls.push(['min']), toggleMaximize: async () => calls.push(['max']), close: async () => calls.push(['close']) }) },
  };
})();
