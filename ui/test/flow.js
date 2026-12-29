// Прохід вікном на підставному ядрі. У консолі сторінки: await (await import('/flow.js')).default()
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function until(f, what) {
  for (let i = 0; i < 150; i++) {
    const x = f();
    if (x) return x;
    await sleep(20);
  }
  throw new Error(`не дочекався: ${what}`);
}
const dlg = (t) => until(() => $$('dialog[open]:not(.busy)').find((d) => $('h1', d).textContent.includes(t)), `діалог «${t}»`);
const button = (t, r = document) => $$('button', r).find((b) => b.textContent.startsWith(t) || b.getAttribute('aria-label') === t);
const press = async (t, r) => (await until(() => { const b = button(t, r ?? document); return b && !b.disabled && b; }, `кнопка «${t}»`)).click();
const go = async (key, wait) => {
  await until(() => !$('dialog[open]'), 'діалоги закрито');
  await sleep(30);
  $(`#nav [data-key=${key}]`).click();
  await until(() => $(`#nav [data-key=${key}]`).classList.contains('on') && (!wait || $('#page').textContent.includes(wait)), `сторінка ${key}`);
};
const called = (cmd) => window.__calls.filter((c) => c[0] === cmd).at(-1)?.[1];
const bar = (t) => until(() => !$('#bar').hidden && $('#bar').textContent.includes(t), `смуга «${t}»`);

export default async function flow() {
  const out = [];
  const errors = [];
  window.addEventListener('error', (e) => errors.push(e.message));
  window.addEventListener('unhandledrejection', (e) => errors.push(String(e.reason)));
  document.addEventListener('securitypolicyviolation', (e) => errors.push(`CSP: ${e.violatedDirective} ${e.blockedURI}`));
  const test = async (name, f) => {
    try {
      await f();
      out.push(`ok ${name}`);
    } catch (e) {
      out.push(`ЗБІЙ ${name}: ${e.message ?? e}`);
      for (const d of $$('dialog')) if (!d.classList.contains('busy')) $$('button', d)[0]?.click();
      await sleep(300);
    }
  };
  const must = (x, t) => { if (!x) throw new Error(t); };
  const wide = () => must($('#page').scrollWidth <= $('#page').clientWidth + 1 && document.documentElement.scrollWidth <= innerWidth, 'не вміщується завширшки');

  await test('усі сторінки', async () => {
    for (const [k, t] of [['privacy', 'Телеметрія'], ['perf'], ['net', 'Cloudflare'], ['look'], ['system'], ['guard'], ['services'], ['clean', 'Кошик'], ['apps', '7-Zip'], ['startup', 'Steam'], ['menu', '7-Zip'], ['disks', 'Samsung'], ['tools', 'OneDrive'], ['info', 'Редакція'], ['back', 'Журнал'], ['move', 'Що зберегти'], ['home', 'Готові набори']]) {
      await go(k, t);
      wide();
      const bad = $$('#page button').filter((b) => !b.textContent.trim() && !b.getAttribute('aria-label'));
      must(!bad.length, `${k}: кнопка без назви`);
    }
  });
  await test('перемикач і скасування', async () => {
    await go('privacy');
    const sw = $('#page .switch[aria-checked=false]');
    sw.click();
    await bar('Увімкнено');
    must(sw.getAttribute('aria-checked') === 'true', 'перемикач не змінився');
    await press('Скасувати', $('#bar'));
    await bar('Вимкнено');
    must(sw.getAttribute('aria-checked') === 'false', 'не скасувалося');
  });
  await test('ризиковане питає, Escape відмовляє', async () => {
    await go('guard');
    const r = $$('#page .row').find((x) => $('.tag.risk', x) && $('.switch[aria-checked=false]', x));
    const n = window.__calls.length;
    $('.switch', r).click();
    const d = await dlg($('.row-name span', r).textContent);
    must(document.activeElement.textContent === 'Не треба', 'фокус на небезпечній кнопці');
    d.dispatchEvent(new Event('cancel', { cancelable: true }));
    await sleep(50);
    must(!window.__calls.slice(n).some((c) => c[0] === 'set_tweaks'), 'увімкнулося без згоди');
  });
  await test('помилка перемикача видна', async () => {
    await go('look');
    const sw = $$('#page .row').find((x) => !$('.tag.risk', x) && $('.switch[aria-checked=false]', x));
    const name = $('.row-name span', sw).textContent;
    const all = await (await fetch('tweaks.json')).json();
    window.__badTweak = all.find((t) => t.name === name).id;
    $('.switch', sw).click();
    await press('Зрозуміло', await dlg('Увімкнулося не все'));
    await bar('Не все вдалося');
    must($('.switch', sw).getAttribute('aria-checked') === 'false', 'показує ввімкненим');
    window.__badTweak = '';
  });
  await test('набір: точка, зняти зайве, скасувати посередині', async () => {
    await go('home');
    window.__noPoint = true;
    await press('Максимум').catch(() => {});
    $$('.kit').at(-1).click();
    const d = await dlg('Максимум');
    const first = $('.dlg-rows .row', d);
    $('input', first).click();
    const skip = $('.row-name span', first).textContent;
    await press('Застосувати', d);
    await press('Увімкнути захист', await dlg('Точку відновлення не створено'));
    await until(() => $('dialog.busy[open]') && $('dialog.busy p').textContent, 'поступ');
    await press('Скасувати', $('dialog.busy'));
    await bar('Решту скасовано');
    const all = await (await fetch('tweaks.json')).json();
    must(!called('set_tweaks').ids.includes(all.find((t) => t.name === skip).id), 'зняте застосовано');
  });
  await test('пошук', async () => {
    const f = $('#find');
    f.value = "пам'ят";
    f.dispatchEvent(new Event('input'));
    await until(() => $('#title').textContent === 'Пошук' && $$('#page .row').length, 'знахідки з іншим апострофом');
    f.value = 'немаєтакого';
    f.dispatchEvent(new Event('input'));
    await until(() => $('#page').textContent.includes('Нічого не знайдено'), 'порожній пошук');
    f.value = '';
    f.dispatchEvent(new Event('input'));
    await until(() => $('#title').textContent === 'Огляд', 'назад на огляд');
  });
  await test('очищення й кошик', async () => {
    await go('clean', '700,0 МБ');
    $$('#page .row').find((r) => r.textContent.includes('Кошик')).click();
    await press('Очистити 750');
    await press('Очистити', await dlg('Кошик'));
    await bar('Звільнено');
    must(called('clean_run').ids.length === 3, 'не ті цілі');
    await press('Щодня');
    await bar('ввімкнено');
  });
  await test('програми', async () => {
    await go('apps', '7-Zip');
    must(!$('#page img') && $('#page').textContent.includes('<img'), 'чужа назва стала розміткою');
    await press('Прибрати зайве');
    await press('Скасувати', await dlg('Прибрати зайве'));
    await press('Видалити', $$('#page .row').find((r) => r.textContent.includes('7-Zip')));
    const d = await dlg('Видалити «7-Zip');
    must(d.textContent.includes('Uninstall.exe'), 'команду не показано');
    await press('Видалити', d);
    await press('Шукати залишки', await dlg('Деінсталятор відкрито'));
    await press('Перевірити ще раз', await dlg('Програма ще встановлена'));
    const l = await dlg('Залишки: 7-Zip');
    must($$('input', l).map((x) => x.checked).join() === 'true,true,false', 'непевне позначено наперед');
    must(document.activeElement.textContent === 'Лишити', 'фокус на небезпечній кнопці');
    await press('Прибрати', l);
    await press('Добре', await dlg('Прибрано без сліду'));
    must(called('left_remove').pick.join() === '0,1', 'не те прибрано');
    await sleep(60);
    await press('Прибрати', (await until(() => $$('#page .row').find((x) => x.textContent.includes('деінсталятора немає')), 'запис без деінсталятора')));
    await press('Шукати', await dlg('Прибрати «'));
    await press('Лишити', await dlg('Залишки'));
    await sleep(80);
    await press('Встановити');
    (await until(() => $('#page .pick'), 'каталог')).click();
    $('#page [aria-label^="Знайти програму в"]').value = 'vlc';
    await press('Шукати');
    (await until(() => $$('#page .pick').find((x) => x.textContent.includes('VideoLAN.VLC')), 'пошук winget')).click();
    await press('Встановити: 2');
    await bar('окремому вікні');
    must(called('install_apps').ids.includes('VideoLAN.VLC'), 'знайдене не встановлюється');
    await press('Оновлення', $('#page .segment'));
    await press('Шукати оновлення');
    (await until(() => $('#page .pick'), 'оновлення')).click();
    await press('Оновити: 1');
    await bar('Оновлення йде');
    must(called('install_apps').ids.join() === 'Git.Git', 'оновлюється зняте');
    await press('Компоненти');
    await until(() => $('#page').textContent.includes('краще вимкнути'), 'компоненти');
    await press('SMB 1');
    await bar('SMB 1: вимкнено');
    await press('Усі');
  });
  await test('автозавантаження: вимкнути, скасувати, фільтр', async () => {
    await go('startup', 'Steam');
    const n = () => $('#page .tile-value').textContent;
    const was = Number(n());
    await press('Steam');
    await bar('більше не стартує');
    must(Number(n()) === was - 1, 'лічильник не змінився');
    await press('Скасувати', $('#bar'));
    await bar('Steam: стартує');
    must(Number(n()) === was && called('startup_set').on === true, 'не повернулося');
    await press('Без файла');
    await until(() => $$('#page .row').length === 1 && $('#page').textContent.includes('файла немає'), 'фільтр');
    await press('Усі');
  });
  await test('меню правої кнопки', async () => {
    await go('menu', 'псує права');
    must($('#page .note.red'), 'немає попередження');
    await press('Стати власником');
    await bar('прибрано з меню');
    await press('Від програм');
    await until(() => $$('#page .row').length === 2, 'фільтр');
    await press('Усі');
  });
  await test('вибір вигляду, пауза, повернення', async () => {
    await go('look', 'Де стоїть панель');
    const sel = $('#page .select');
    sel.value = '1';
    sel.dispatchEvent(new Event('change'));
    await bar('згори');
    must(sel.value === '1' && called('choice_set').n === 1, 'вибір не той');
    window.__fail.choice_set = 'відмовлено';
    sel.value = '2';
    sel.dispatchEvent(new Event('change'));
    await press('Зрозуміло', await dlg('Не вийшло'));
    must(sel.value === '1', 'показує те, чого Windows не прийняла');
    delete window.__fail.choice_set;
    await go('system', 'Призупинити оновлення');
    await press('14');
    await bar('призупинено на 14 днів');
    await until(() => $('#page').textContent.includes('Діє до 06.01.2027'), 'строк');
    await go('back', 'Пауза оновлень');
    await press('Повернути', $$('#page .row').find((x) => x.textContent.includes('Пауза оновлень')));
    await bar('Повернуто: Пауза');
    must(!$$('#page .row').some((x) => x.textContent.includes('Пауза оновлень')), 'лишилося в переліку');
    $('#page details summary').click();
    await until(() => $('#page').textContent.includes('Без віджетів: відмовлено'), 'історія');
  });
  await test('профіль «Гра» і що будить ПК', async () => {
    await go('home', 'Профіль');
    await press('Гра');
    await bar('Профіль «Гра»');
    await press('Звичайний');
    await bar('як було');
    must(called('focus_set').on === false, 'не повернулося');
    await go('tools');
    await press('Подивитися', $$('#page .row').find((x) => x.textContent.includes('Що будить')));
    const d = await dlg('Що будить');
    const sw = $$('.switch', d);
    must(sw.map((x) => x.getAttribute('aria-checked')).join() === 'true,true,false', 'стани не ті');
    sw[0].click();
    await until(() => sw[0].getAttribute('aria-checked') === 'false', 'перемикач');
    window.__noWake = true;
    sw[1].click();
    await until(() => d.textContent.includes('не дозволила'), 'помилка видна');
    must(sw[1].getAttribute('aria-checked') === 'true', 'показує те, чого не сталося');
    window.__noWake = false;
    await press('Закрити', d);
  });
  await test('диски: перевірка, виправлення лише після згоди', async () => {
    await go('disks', 'Архів');
    const card = (t) => until(() => $$('.volume').find((v) => v.textContent.includes(t)), t);
    must((await card('KINGSTON')).textContent.includes('є помилки'), 'помилку не видно');
    must(button('Оптимізувати', await card('KINGSTON')).disabled, 'оптимізує диск із помилками');
    await press('Перевірити', await card('Архів'));
    let d = await dlg('Є на що зважити');
    must(d.textContent.includes('Windows знайшла проблеми'), 'слів Windows немає');
    await press('Виправити D:', d);
    d = await dlg('Виправити диск D:?');
    must(document.activeElement.textContent === 'Скасувати', 'фокус на небезпечній кнопці');
    await press('Скасувати', d);
    await sleep(50);
    must(!called('volume_fix'), 'виправляє без згоди');
    await press('Перевірити', await card('Windows (C:)'));
    await press('Закрити', await dlg('Диски справні'));
  });
  await test('диски: оптимізувати всі, крім зіпсованого, і скасувати', async () => {
    await go('disks', 'Архів');
    await press('Оптимізувати всі');
    let d = await dlg('Оптимізувати диски');
    must($$('.pick', d).length === 2, 'диск із помилками в переліку');
    await press('Оптимізувати', d);
    await bar('C: TRIM виконано');
    must(called('volumes_run').ids.join() === 'C,D' && called('volumes_run').what === 'optimize', 'не те');
    await press('Оптимізувати всі');
    await press('Оптимізувати', await dlg('Оптимізувати диски'));
    await press('Скасувати', await until(() => $('dialog.busy[open]'), 'поступ'));
    await bar('Скасовано');
  });
  await test('системні файли: відповідь Windows', async () => {
    await go('disks', 'Файли самої Windows');
    await press('Перевірити', $$('#page .row').find((r) => r.textContent.includes('системні файли')));
    must((await dlg('Перевірку закінчено')).textContent.includes('Порушень не знайдено'), 'немає відповіді');
    await press('Закрити', $('dialog[open]'));
  });
  await test('пошук знаходить сторінку за справою', async () => {
    $('#find').value = 'дефраг';
    $('#find').dispatchEvent(new Event('input'));
    await until(() => $('#page').textContent.includes('Диски'), 'сторінка');
    $('#find').value = '';
    $('#find').dispatchEvent(new Event('input'));
  });
  await test('інструменти', async () => {
    await go('tools');
    const row = (t) => $$('#page .row').find((r) => r.textContent.includes(t));
    $('button', row('Що займає')).click();
    await press('Закрити', await dlg('Найбільші теки'));
    await sleep(50);
    $('button', row('OneDrive')).click();
    await press('Скасувати', await dlg('Видалити OneDrive?'));
    await sleep(50);
    $('button', await until(() => row('старі драйвери'), 'рядок')).click();
    await press('Видалити', await dlg('Старі драйвери: 1'));
    await bar('Прибрано драйверів: 1');
  });
  await test('DNS і звʼязок', async () => {
    await go('net', 'Cloudflare');
    await press('Перевірити', $$('#page .row').find((r) => r.textContent.includes('Перевірити звʼязок')));
    must((await dlg('Звʼязок')).textContent.includes('провайдері'), 'порада не та');
    await press('Закрити', $('dialog[open]'));
    await press('Поміряти');
    await press('Поставити Cloudflare', await dlg('Найшвидший: Cloudflare'));
    await bar('DNS: Cloudflare');
    await until(() => $('#page').textContent.includes('без шифрування') && $('#page').textContent.includes('Як було'), 'нинішній DNS');
  });
  await test('збереження: різні паролі, потім вдале', async () => {
    await go('move');
    for (const n of ['Wi-Fi', 'Змінні']) $$('#page .pick').find((r) => r.textContent.includes(n)).click();
    const pass = async (a, b) => {
      await press('Зберегти у файл');
      await press('Усе одно', await dlg('Це диск із Windows'));
      let d = await dlg('Пароль для мереж');
      $('.field', d).value = a;
      await press('Далі', d);
      if (!b) return;
      d = await dlg('Ще раз');
      $('.field', d).value = b;
      await press('Зберегти', d);
    };
    await pass('мало');
    await press('Зрозуміло', await dlg('Не вийшло'));
    await sleep(50);
    await pass('довгий пароль', 'інший пароль');
    await press('Зрозуміло', await dlg('Не вийшло'));
    await sleep(50);
    await pass('довгий пароль', 'довгий пароль');
    const d = await dlg('Змінні середовища');
    must($$('input', d).map((x) => x.checked).join() === 'true,false,true', 'схоже на ключ позначено');
    await press('Далі', d);
    await press('Добре', await dlg('Збережено'));
    must(called('save_run').env.join() === '0,2', 'не ті змінні');
    must(!$$('input[type=password]').length, 'пароль лишився на сторінці');
  });
  await test('відновлення з чужого файла', async () => {
    window.__noPoint = false;
    window.__open = true; // як подвійне клацання по файлу
    const d = await dlg('Відновити');
    const on = (t) => $('input', $$('.pick', d).find((r) => r.textContent.includes(t))).checked;
    must(!on('невідомий DNS') && !on('з іншого ПК') && !on('Закріплене') && !on('Змінні'), 'небезпечне позначено наперед');
    await press('Далі', d);
    let p = await dlg('Пароль');
    $('.field', p).value = 'не той пароль';
    await press('Далі', p);
    p = await until(() => $$('dialog[open]:not(.busy)').find((x) => x.textContent.includes('Налаштування WinTweakOptimizer')), 'план');
    must($$('.pick', p).every((r) => !$('.tag.risk', r) || !$('input', r).checked), 'ризиковане позначено');
    await press('Застосувати', p);
    await press('Видалити', await dlg('Прибрати зайві'));
    await press('Встановити', await dlg('Встановити програми'));
    const r = await dlg('Відновлено не все');
    must(r.textContent.includes('пароль не підійшов'), 'помилку не показано');
    await press('Добре', r);
    await bar('Відновлення завершено');
    must(!called('restore_run').parts.includes('dns'), 'чужий DNS поставлено');
  });
  await test('повернути все', async () => {
    await go('back', 'Відновлення з файла');
    await press('Повернути все');
    await press('Повернути все', await dlg('Повернути все?'));
    await bar('Усе повернуто');
    must($('#page').textContent.includes('Поки що їх немає'), 'список не порожній');
  });
  await test('оновлення з файла', async () => {
    await go('info', 'Оновити з файла');
    await press('Оновити з файла');
    const d = await dlg('Оновити до 3.1');
    must(d.textContent.includes('<b>не розмітка</b>'), 'опис версії став розміткою');
    must(!called('update_run'), 'почалося без згоди');
    await press('Оновити', d);
    await until(() => window.__calls.some((c) => c[0] === 'update_run'), 'запуск');
  });
  await test('помилка сторінки не лишає її порожньою', async () => {
    window.__fail.disks = 'WMI не відповідає';
    await go('disks');
    await press('Оновити');
    await until(() => $('#page').textContent.includes('WMI не відповідає'), 'помилка');
    delete window.__fail.disks;
    await press('Спробувати');
    await until(() => $('#page').textContent.includes('Samsung'), 'друга спроба');
  });
  await go('home');
  if (errors.length) out.push(`ЗБІЙ помилки сторінки: ${errors.join('; ')}`);
  return out;
}
