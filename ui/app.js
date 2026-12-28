const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);

const state = {
  page: 'start',
  drives: [],
  admin: false,
  report: null,
  scanning: null,
  groups: new Set(),
  items: new Set(),
  dev: { groups: new Set(), items: new Set(), idle: 90, kind: 'all', shown: 100 },
  search: '',
  leaving: null,
  focus: null,
  filter: { kind: 'all', idle: 30, size: 0, sort: 'size' },
  shown: 200,
  dir: 0,
};

/* Building blocks. File names are untrusted text, so everything goes in as text, never as HTML. */

const ICONS = {
  overview: 'M2 3h14L9 9zM2 15h14L9 9.6z',
  clean: 'M7 1h4v7h4l1.5 9h-15L3 8h4z',
  review: 'M3 1h8l4 4v12H3z',
  programs: 'M1 1h7v7H1zm9 0h7v7h-7zM1 10h7v7H1zm9 0h7v7h-7z',
  developer: 'M6 3 0 9l6 6 1.7-1.7L3.4 9l4.3-4.3zm6 0-1.700 1.700L14.600 9l-4.300 4.300L12 15l6-6z',
  explore: 'M1 3h6l2 2h8v11H1z',
  history: 'M9 1a8 8 0 1 1-7.700 5.800l2.200.6A5.700 5.700 0 1 0 9 3.300v2.600L4.500 2.200 9-1z M8 5h2v4l3 2-1 1.700-4-2.600z',
  arrow: 'M10 3.500 16.500 10 10 16.500 8.300 14.800 11.900 11.200H3V8.800h8.900L8.300 5.200z',
};
function icon(name) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('viewBox', name === 'arrow' ? '0 0 20 20' : '0 0 18 18');
  svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  path.setAttribute('d', ICONS[name]);
  svg.append(path);
  return svg;
}

function h(tag, props = {}, ...children) {
  const [name, ...classes] = tag.split('.');
  const el = document.createElement(name || 'div');
  if (classes.length) el.className = classes.join(' ');
  for (const [key, value] of Object.entries(props)) {
    if (value === undefined || value === null || value === false) continue;
    if (key.startsWith('on')) el.addEventListener(key.slice(2), value);
    else if (key === 'style') Object.assign(el.style, value);
    else if (key === 'checked' || key === 'indeterminate' || key === 'value') el[key] = value;
    else el.setAttribute(key, value === true ? '' : value);
  }
  el.append(...children.flat(3).filter((c) => c !== null && c !== undefined && c !== false));
  return el;
}

function size(bytes) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let i = 0;
  while (bytes >= 1024 && i < 4) { bytes /= 1024; i++; }
  return `${bytes >= 100 || i < 2 ? Math.round(bytes) : bytes.toFixed(1)} ${units[i]}`;
}
const count = (n, one, many = `${one}s`) => `${n.toLocaleString()} ${n === 1 ? one : many}`;
const sum = (list) => list.reduce((total, x) => total + x.size, 0);
const date = (secs) => new Date(secs * 1000).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' });
/** Typographic apostrophes for sentences written by the engine. Never used on file names. */
const say = (text) => text.replace(/(\w)'(\w)/g, '$1\u2019$2');
const now = () => Date.now() / 1000;

function ago(secs) {
  const days = Math.max(0, Math.floor((now() - secs) / 86400));
  if (days < 1) return 'Today';
  if (days < 2) return 'Yesterday';
  if (days < 60) return `${days} days ago`;
  if (days < 730) return `${Math.floor(days / 30)} months ago`;
  return `${Math.floor(days / 365)} years ago`;
}

let toastTimer;
function toast(message) {
  $('toast').textContent = message;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => ($('toast').textContent = ''), 6000);
}

/** Runs a command and shows its error instead of failing silently. */
async function call(command, args) {
  try {
    return { ok: true, value: await invoke(command, args) };
  } catch (error) {
    toast(String(error));
    return { ok: false };
  }
}

/** The brand's figure: a number held in the gap between two arrowheads. */
function gap(bytes) {
  const [value, unit] = size(bytes).split(' ');
  return h('.gap', {}, h('i'), h('b', {}, value, h('small', {}, unit)), h('i'));
}

function ask({ title, body, action }) {
  return new Promise((resolve) => {
    const dialog = $('dialog');
    const close = (answer) => { dialog.close(); resolve(answer); };
    dialog.oncancel = () => resolve(false);
    dialog.replaceChildren(h('form', { method: 'dialog', onsubmit: (e) => e.preventDefault() },
      h('h2', { id: 'dialog-title' }, title),
      body,
      h('.row', {},
        action && h('button', { type: 'button', onclick: () => close(false) }, 'Cancel'),
        h('button.main', { type: 'button', onclick: () => close(true) }, action ?? 'Done'))));
    dialog.showModal();
  });
}

/* Moving around */

const PAGES = [
  ['overview', 'Overview'],
  ['clean', 'Clean up'],
  ['review', 'Your files'],
  ['programs', 'Programs'],
  ['developer', 'Developer'],
  ['explore', 'Folders'],
  ['history', 'History'],
];

function go(page) {
  state.page = page;
  state.focus = null;
  render();
  $('main').focus({ preventScroll: true });
}

/** Redraws the page. `keep` holds the scroll position when only a detail changed. */
function render(keep = false) {
  const top = keep ? document.querySelector('.scroll')?.scrollTop ?? 0 : 0;
  const active = keep ? document.activeElement?.id : null;
  const page = state.page;
  drawNav();
  const views = { start, scanning, overview, clean, review, programs, developer, explore, history };
  Promise.resolve(views[page]()).then((view) => {
    if (!view || page !== state.page) return;
    $('main').replaceChildren(...[view].flat());
    const scroll = document.querySelector('.scroll, .start');
    if (scroll) {
      if (!keep) scroll.classList.add('enter');
      scroll.scrollTop = top;
    }
    const again = active && $(active);
    if (again) {
      again.focus({ preventScroll: true });
      if (again.type === 'search') again.setSelectionRange(again.value.length, again.value.length);
    }
  });
}

/* What each page counts */

const caches = () => state.report.groups.filter((g) => !g.developer);
const tools = () => state.report.groups.filter((g) => g.developer);
const UNUSED = 90 * 86400;
const used = (a) => a.last_opened ?? a.last_read;
const stale = (a) => used(a) && now() - used(a) > UNUSED;
const unusedApps = () => state.report.apps.filter((a) => a.removable && stale(a));

function drawNav() {
  const r = state.report;
  const busy = state.page === 'scanning';
  const totals = r && {
    clean: sum(caches()), review: sum(r.items), programs: sum(unusedApps()), developer: sum(tools()) + sum(r.projects),
  };
  $('nav').replaceChildren(
    h('.brand', {}, h('img', { src: 'mark.svg', alt: '' }), h('span', {}, 'Headroom')),
    ...PAGES.map(([id, label]) => h('button.page', {
      onclick: () => go(id),
      disabled: busy || (!r && id !== 'history'),
      'aria-current': state.page === id && 'page',
    }, icon(id), h('span', {}, label), totals?.[id] > 0 && h('span.count', {}, size(totals[id])))),
    (r || state.page === 'history') && !busy && h('.drive', {},
      r && [h('strong', {}, driveName(r.drive)), meter(r.drive), h('span.small.soft', {}, `${size(r.drive.free)} free of ${size(r.drive.total)}`)],
      h('.row', {}, r && h('button', { onclick: () => scan(r.drive.letter) }, 'Scan again'), h('button', { onclick: () => go('start') }, r ? 'Switch' : 'Choose a drive'))) || '',
  );
}

const driveName = (d) => `${d.label || (d.system ? 'Windows' : 'Drive')} (${d.letter}:)`;
const isFull = (d) => d.free / d.total < 0.1;
function meter(d) {
  return h('.meter', {}, h(isFull(d) ? 'i.full' : 'i', { style: { transform: `scaleX(${1 - d.free / d.total})` } }));
}

/* Start and scanning */

async function start() {
  const status = await call('status');
  if (status.ok) Object.assign(state, status.value);
  return h('.start', {},
    h('div', {},
      h('h1', {}, 'Which drive needs room?'),
      h('p.lead', {},
        'Headroom looks through the drive, explains what it finds in plain words, and tells you when each file was last used. Scanning changes nothing.')),
    h('.drives', {}, state.drives.map((d) => h('button', { onclick: () => scan(d.letter) },
      h('strong', {}, driveName(d)),
      h('span', {}, `${size(d.free)} free of ${size(d.total)}`),
      meter(d),
      isFull(d) && h('span.small', { style: { color: 'var(--stop)' } }, 'Nearly full')))));
}

async function scan(letter) {
  state.scanning = { letter, files: 0, bytes: 0, used: 1, current: '' };
  go('scanning');
  const done = await call('scan', { letter });
  state.scanning = null;
  if (!done.ok || !done.value) return go(state.report ? 'overview' : 'start');
  await refresh();
  state.groups = new Set(caches().filter(ready).map((g) => g.id));
  state.items.clear();
  state.dev.groups.clear();
  state.dev.items.clear();
  state.dir = 0;
  state.shown = 200;
  go('overview');
}

async function refresh() {
  const report = await call('report');
  if (report.ok) state.report = report.value;
}

function scanning() {
  const s = state.scanning;
  if (!s) return null;
  return h('.start', {},
    h('.scan-sign', { id: 'scan-sign', role: 'progressbar', 'aria-label': 'Scan progress' }, h('i'), h('b', { id: 'scan-percent' }, '0%'), h('i')),
    h('div', {},
      h('h1', {}, `Looking through ${s.letter}:`),
      h('p', { id: 'scan-count', style: { marginTop: '12px' } }, 'Starting'),
      h('p.small.soft.clip', { id: 'scan-now' }, '\u00a0')),
    h('div', {}, h('button', { onclick: () => invoke('cancel_scan') }, 'Stop')));
}

listen('scan-progress', ({ payload }) => {
  if (!$('scan-sign')) return;
  // Shared files are counted more than once, so the raw figure can pass 100%.
  const percent = Math.floor(Math.min(99, (100 * payload.bytes) / payload.used));
  $('scan-sign').style.setProperty('--open', Math.min(1, percent / 60));
  $('scan-percent').textContent = `${percent}%`;
  $('scan-count').textContent = `${payload.files.toLocaleString()} files, ${size(payload.bytes)}`;
  $('scan-now').textContent = payload.current || '\u00a0';
});

/* Overview */

function overview() {
  const { report: r } = state;
  const b = r.breakdown;
  const safe = sum(caches());
  const unused = unusedApps();
  const dev = [...tools(), ...r.projects];
  const parts = [
    ['Windows', b.system, 'var(--bar-system)'],
    ['Programs', b.apps, 'var(--bar-apps)'],
    ['App data', b.app_data, 'var(--bar-data)'],
    ['Your files', b.yours, 'var(--bar-yours)'],
  ].filter(([, bytes]) => bytes > 0);
  const door = (page, title, text, bytes) => h('button.door', { onclick: () => go(page) },
    h('div', {}, h('h3', {}, title), h('span.soft', {}, text)), h('b', {}, size(bytes)), icon('arrow'));
  return h('.scroll', {},
    safe > 0
      ? h('.sign', {}, gap(safe),
        h('div', {}, h('h1', {}, 'Safe to clear right now'), h('p', {}, 'Caches and leftovers that apps rebuild by themselves. No documents, photos, passwords or settings.')),
        h('button.dark.big', { onclick: () => go('clean') }, 'Review and clear'))
      : h('.head', {}, h('div', {}, h('h1', {}, `No app caches on ${r.drive.letter}:`), h('p', {}, 'They usually live on the drive Windows is installed on. Here\u2019s what else you could remove.'))),
    h('.section', { style: safe > 0 ? {} : { marginTop: '0' } },
      h('header', {}, h('h2', {}, 'More room, if you want it')),
      h('.doors', {},
        door('review', 'Your files', r.items.length ? `${count(r.items.length, 'large file')} you haven\u2019t opened in a while` : 'Nothing large has gone unused', sum(r.items)),
        door('programs', 'Programs', unused.length ? `${count(unused.length, 'program')} you haven\u2019t opened in 3 months` : 'No programs known to be unused', sum(unused)),
        door('developer', 'Developer', dev.length ? `Project folders, packages and SDKs you can download again` : 'No developer files found', sum(dev)))),
    h('.section', {},
      h('header', {}, h('div', {}, h('h2', {}, `Where ${size(r.drive.total)} went`),
        h('p', {}, `${count(r.files, 'file')} checked.${r.unreadable ? ` ${count(r.unreadable, 'protected folder')} couldn\u2019t be opened and count as Windows.` : ''}`))),
      h('.stack', { 'aria-hidden': 'true' }, parts.map(([, bytes, color]) => h('i', { style: { flex: `${bytes} 0 0`, background: color } })), h('i.free', { style: { flex: `${r.drive.free} 0 0` } })),
      h('ul.legend', {},
        parts.map(([label, bytes, color]) => h('li', {}, h('i', { style: { background: color } }), h('span.soft', {}, label), h('b', {}, size(bytes)))),
        h('li', {}, h('i.free'), h('span.soft', {}, 'Free'), h('b', {}, size(r.drive.free))))),
    r.managed.length > 0 && h('.section', {},
      h('header', {}, h('div', {}, h('h2', {}, 'Big files Windows needs'), h('p', {}, 'Headroom leaves these alone.'))),
      h('ul.rows', {}, r.managed.map((m) => h('li.item.plain', {}, h('div', {}, h('h3', {}, m.title), h('p', {}, say(m.text))), h('span.size', {}, size(m.size)))))));
}

/* Lists of things that can be cleared by rule */

const ready = (g) => !g.needs_admin && !g.close_first.length;

function groupRow(g, picked) {
  const id = `g-${g.id}`;
  const on = picked.has(g.id) && ready(g);
  return h(on ? 'li.item.on' : 'li.item', {},
    h('input', { type: 'checkbox', id, checked: on, disabled: !ready(g), onchange: (e) => { e.target.checked ? picked.add(g.id) : picked.delete(g.id); render(true); } }),
    h('div', {},
      h('label', { for: id }, h('h3', {}, g.title)),
      h('p', {}, say(g.what)),
      g.close_first.length > 0 && h('p.note', {}, `${g.close_first.join(' and ')} is open. Close it completely, then `, h('button.link', { onclick: recheck }, 'check again'), '.'),
      g.needs_admin && h('p.note', {}, 'Needs administrator rights.'),
      h('details', {}, h('summary', {}, 'What happens if I clear it?'),
        h('p', {}, say(g.effect)),
        h('p.small.path', {}, `${count(g.count, 'file')} in ${g.folders.join(', ')}`))),
    h('div.num', {}, h('span.size', {}, size(g.size)), g.developer && g.last_change > 0 && h('.small.soft', {}, `Added to ${ago(g.last_change).toLowerCase()}`)));
}

function dock(bytes, text, button) {
  return h('.dock', {}, h('div', {}, h('strong', {}, size(bytes)), h('span.small', {}, text)), button);
}

/* Clean up */

function clean() {
  const { report: r } = state;
  const groups = caches();
  const picked = groups.filter((g) => state.groups.has(g.id) && ready(g));
  return [
    h('.scroll', {},
      h('.head', {}, h('div', {},
        h('h1', {}, 'Safe to clear'),
        h('p', {}, 'Apps and Windows recreate all of this when they need it. It\u2019s deleted for good, so the space comes back right away.'))),
      groups.length ? h('ul.rows', {}, groups.map((g) => groupRow(g, state.groups)))
        : h('.empty', {}, h('h2', {}, 'Nothing to clear here'), h('p.soft', {}, 'Caches usually live on the drive Windows is installed on.')),
      groups.some((g) => g.needs_admin) && h('p', { style: { marginTop: '14px' } }, h('button', { onclick: () => call('restart_as_admin') }, 'Restart as administrator')),
      r.bin.count > 0 && h('.section', {},
        h('header', {}, h('div', {}, h('h2', {}, 'Recycle Bin'), h('p', {}, `${count(r.bin.count, 'item')} still taking up ${size(r.bin.size)}. Emptying it can\u2019t be undone.`)),
          h('button', { onclick: emptyBin }, 'Empty Recycle Bin')))),
    dock(sum(picked), `${picked.length} of ${groups.length} selected`, h('button.main.big', { disabled: !picked.length, onclick: () => erase(picked, []) }, 'Clear selected')),
  ];
}

/** Re-reads which apps are open by cleaning nothing. */
async function recheck() {
  if ((await call('clean', { groups: [], items: [] })).ok) { await refresh(); render(true); }
}

/** Permanent removal, for things that can be recreated. */
async function erase(groups, folders) {
  const all = [...groups.map((g) => [g.title, g.size]), ...folders.map((i) => [i.name, i.size])];
  const sure = await ask({
    title: `Delete ${size(sum(groups) + sum(folders))} for good?`,
    body: [
      h('ul', {}, all.map(([name, bytes]) => h('li.path', {}, `${name}, ${size(bytes)}`))),
      groups.filter((g) => g.id.startsWith('android')).map((g) => h('p', {}, say(g.effect))),
      h('p.soft', {}, 'This skips the Recycle Bin and can\u2019t be undone, but all of it can be downloaded or built again. Anything in use is left alone.'),
    ],
    action: 'Delete for good',
  });
  if (sure) await run(groups.map((g) => g.id), folders.map((i) => i.id));
}

async function run(groups, items) {
  document.querySelectorAll('.dock button').forEach((b) => { b.disabled = true; b.textContent = 'Working\u2026'; });
  const result = await call('clean', { groups, items });
  await refresh();
  state.focus = null;
  const left = new Set([...state.report.items, ...state.report.projects].map((i) => i.id));
  state.items = new Set([...state.items].filter((id) => left.has(id)));
  state.dev.items = new Set([...state.dev.items].filter((id) => left.has(id)));
  groups.forEach((id) => state.dev.groups.delete(id));
  render(true);
  if (!result.ok) return;
  const { freed, recycled, recycled_count: moved, skipped } = result.value;
  await ask({
    title: freed ? `${size(freed)} freed` : moved ? `${count(moved, 'item')} moved to the Recycle Bin` : 'Nothing was removed',
    body: [
      moved > 0 && h('p', {}, `You can put them back from History. The ${size(recycled)} they use comes back when you empty the bin.`),
      h('p.soft', {}, `${state.report.drive.letter}: now has ${size(state.report.drive.free)} free.`),
      skipped.length > 0 && h('div', {}, h('h3', {}, 'Left alone'), h('ul.small', {}, skipped.map((s) => h('li', {}, `${s.name}: ${say(s.why)}`)))),
    ].filter(Boolean),
  });
}

async function emptyBin() {
  const { bin, drive } = state.report;
  const sure = await ask({
    title: `Permanently delete ${count(bin.count, 'item')}?`,
    body: h('p', {}, `This empties everything in the Recycle Bin for ${drive.letter}:, including things you put there yourself. They can\u2019t be recovered.`),
    action: 'Delete permanently',
  });
  if (!sure) return;
  if ((await call('empty_bin')).ok) toast(`Recycle Bin emptied. ${size(bin.size)} freed.`);
  await refresh();
  render(true);
}

/* Your files */

const KINDS = {
  video: 'Video', audio: 'Audio', picture: 'Picture', archive: 'Archive', installer: 'Installer',
  disc_image: 'Disc image', document: 'Document', download: 'Unfinished download', log: 'Log', project: 'Rebuildable folder',
};
const EVIDENCE = { never_opened: 'Never opened', opened_by_you: 'Opened by you', read: 'Last read', changes_only: 'Last changed' };

const choose = (id, label, value, options, set) => h('label', {}, label, h('select', { id, onchange: (e) => { set(e.target.value); render(true); } },
  options.map(([v, text]) => h('option', { value: v, selected: String(value) === String(v) }, text))));

function pickAll(id, shown, picked) {
  const chosen = shown.filter((i) => picked.has(i.id)).length;
  return h('label.all', {}, h('input', {
    type: 'checkbox', id, checked: chosen > 0 && chosen === shown.length, indeterminate: chosen > 0 && chosen < shown.length,
    onchange: (e) => { shown.forEach((i) => (e.target.checked ? picked.add(i.id) : picked.delete(i.id))); render(true); },
  }), `Select all ${shown.length.toLocaleString()} shown`);
}

/** One selectable file or folder. Clicking anywhere but the box opens its details. */
function pickRow(i, picked, text) {
  const on = picked.has(i.id);
  return h(`li.item.pick.press${on ? '.on' : ''}`, { onclick: (e) => { if (e.target.tagName !== 'INPUT') { state.focus = i.id; render(true); } } },
    h('input', { type: 'checkbox', id: `i-${i.id}`, 'aria-label': `Select ${i.name}`, checked: on, onchange: (e) => { e.target.checked ? picked.add(i.id) : picked.delete(i.id); render(true); } }),
    h('div', { style: { minWidth: 0 } },
      h('button.name.clip', { id: `n-${i.id}`, title: i.name }, i.name),
      h('.small.soft.clip', { title: i.folder }, i.folder),
      text && h('.small', {}, say(text))),
    h('div.when', {}, h('div', {}, ago(i.usage.last_used)), h(i.usage.evidence === 'never_opened' ? 'span.tag.go' : 'span.small.soft', {}, i.is_folder ? 'Last worked on' : EVIDENCE[i.usage.evidence])),
    h('span.size.num', {}, size(i.size)));
}

const more = (total, shown, add) => total > shown && h('p', { style: { marginTop: '14px' } }, h('button', { onclick: () => { add(); render(true); } }, `Show more (${(total - shown).toLocaleString()} left)`));

function review() {
  const { report: r, filter: f } = state;
  const all = r.items
    .filter((i) => (f.kind === 'all' || i.kind === f.kind) && i.usage.idle_days >= f.idle && i.size >= f.size)
    .sort((a, b) => (f.sort === 'size' ? b.size - a.size : b.usage.idle_days - a.usage.idle_days));
  const picked = r.items.filter((i) => state.items.has(i.id));
  const focus = r.items.find((i) => i.id === state.focus);
  const visible = all.slice(0, state.shown);
  const set = (key, number) => (v) => { f[key] = number ? Number(v) : v; state.shown = 200; };
  const kinds = [...new Set(r.items.map((i) => i.kind))].map((k) => [k, KINDS[k]]);
  return [
    h(focus ? '.split.with' : '.split', {},
      h('.scroll', {},
        h('.head', {}, h('div', {},
          h('h1', {}, 'Files you may not need'),
          h('p', {}, 'Large files, with when each was last opened. Whatever you pick goes to the Recycle Bin, so you can change your mind.'))),
        !r.tracked && h('.about', {}, h('span.tag.look', {}, 'Good to know'), h('span', {}, 'Windows isn\u2019t recording when files on this drive are opened, so \u201clast used\u201d here means last changed.')),
        h('.filters', {},
          visible.length > 0 && pickAll('pick-all', visible, state.items),
          choose('f-kind', 'Show', f.kind, [['all', 'Everything'], ...kinds], set('kind')),
          choose('f-idle', 'Unused for', f.idle, [[30, '1 month'], [90, '3 months'], [180, '6 months'], [365, '1 year'], [730, '2 years']], set('idle', true)),
          choose('f-size', 'Over', f.size, [[0, 'Any size'], [104857600, '100 MB'], [524288000, '500 MB'], [1073741824, '1 GB']], set('size', true)),
          choose('f-sort', 'Order', f.sort, [['size', 'Largest first'], ['idle', 'Longest unused first']], set('sort'))),
        all.length ? h('ul.rows', {}, visible.map((i) => pickRow(i, state.items, i.reason)))
          : h('.empty', {}, h('h2', {}, r.items.length ? 'Nothing matches' : 'Nothing large has gone unused'), h('p.soft', {}, r.items.length ? 'Try a shorter time or a smaller size.' : 'Files show up here after a month without being opened.')),
        more(all.length, visible.length, () => { state.shown += 200; })),
      focus && detail(focus)),
    dock(sum(picked), picked.length ? `${count(picked.length, 'item')} selected` : 'Nothing selected', h('button.main.big', { disabled: !picked.length, onclick: () => recycle(picked) }, 'Move to Recycle Bin')),
  ];
}

function detail(item) {
  const u = item.usage;
  const live = h('span', {}, 'Checking\u2026');
  invoke('open_in', { id: item.id })
    .then((apps) => { live.textContent = apps.length ? `Yes, in ${apps.join(', ')}` : 'No'; })
    .catch(() => { live.textContent = 'Couldn\u2019t check'; });
  const row = (label, value) => [h('dt', {}, label), h('dd', {}, value)];
  return h('aside', { 'aria-label': 'Details' },
    h('div', {}, h('h2', {}, item.name), h('span.soft', {}, `${KINDS[item.kind]}, ${size(item.size)}`)),
    h('p', {}, item.confidence === 'likely'
      ? h('span.tag.go', {}, 'Probably not needed')
      : h('span.tag.look', {}, 'Check before deleting')),
    h('p', {}, say(item.reason)),
    h('dl', {},
      !item.is_folder && row('Saved here', date(u.saved)),
      row(item.is_folder ? 'Last worked on' : 'Changed', date(u.modified)),
      u.read && row('Last read', date(u.read)),
      !item.is_folder && row('Opened by you', u.opened ? date(u.opened) : 'No record'),
      !item.is_folder && row('Open now', live)),
    u.evidence === 'read' && h('p.small.soft', {}, 'A read can come from you or from a background program such as a virus scan. It still means nothing has touched the file since.'),
    item.cautions.length > 0 && h('div', {}, h('h3', {}, 'Before you delete it'), h('ul', {}, item.cautions.map((c) => h('li', {}, say(c))))),
    h('p.small.soft.path', {}, item.path),
    h('div', {}, h('button', { onclick: () => call('reveal_item', { id: item.id }) }, 'Show in File Explorer')));
}

async function recycle(picked) {
  const careful = picked.filter((i) => i.confidence === 'check').length;
  const sure = await ask({
    title: `Move ${count(picked.length, 'item')} to the Recycle Bin?`,
    body: [
      h('ul', {}, picked.map((i) => h('li.path', {}, `${i.name}, ${size(i.size)}`))),
      careful > 0 && h('p', {}, `${careful} of these ${careful === 1 ? 'is' : 'are'} marked \u201cCheck before deleting\u201d.`),
      h('p.soft', {}, 'You can put them back from History until the bin is emptied.'),
    ].filter(Boolean),
    action: 'Move to Recycle Bin',
  });
  if (sure) await run([], picked.map((i) => i.id));
}

/* Programs */

function programs() {
  const { report: r } = state;
  const wanted = state.search.trim().toLowerCase();
  const match = r.apps.filter((a) => !wanted || `${a.name} ${a.publisher}`.toLowerCase().includes(wanted));
  const mine = match.filter((a) => !a.support);
  const old = mine.filter(stale);
  const unknown = mine.filter((a) => !a.last_opened && !stale(a));
  const recent = mine.filter((a) => a.last_opened && now() - a.last_opened <= UNUSED);
  const support = match.filter((a) => a.support);
  const row = (a) => {
    const behind = r.groups.filter((g) => a.leaves.includes(g.id));
    const added = Math.max(0, ...behind.map((g) => g.last_change));
    return h('li.item.four', {},
      h('div', { style: { minWidth: 0 } }, h('h3.clip', { title: a.name }, a.name), h('.small.soft.clip', {}, a.publisher || '\u00a0')),
      h('span', {}, a.last_opened || stale(a) ? ago(used(a)) : h('span.soft', {}, 'No record')),
      h('span.size.num', {}, a.size ? size(a.size) : '\u2013'),
      a.support ? h('span') : h('button', { disabled: !a.removable, 'aria-label': `Uninstall ${a.name}`, onclick: () => remove(a) }, 'Uninstall'),
      behind.length > 0 && h('p.wide.small', {}, `It also keeps ${size(sum(behind))} in other folders: ${behind.map((g) => g.title).join(', ')}. ${now() - added > UNUSED ? `Nothing new there since ${date(added)}. ` : ''}`,
        h('button.link', { onclick: () => leftovers(behind) }, 'See them')));
  };
  const section = (title, text, list, first) => list.length > 0 && h('.section', { style: first ? { marginTop: '0' } : {} },
    h('header', {}, h('div', {}, h('h2', {}, title), h('p', {}, text))), h('ul.rows', {}, list.map(row)));
  return h('.scroll', {},
    h('.head', {},
      h('div', {}, h('h1', {}, 'Programs'), h('p', {}, 'Uninstall opens the program\u2019s own uninstaller, so nothing is left half removed.')),
      h('input', { type: 'search', id: 'app-search', placeholder: 'Find a program', 'aria-label': 'Find a program', value: state.search, oninput: (e) => { state.search = e.target.value; render(true); } })),
    section('Not used in 3 months or more', `${size(sum(old))} in all.`, old, true),
    section('No record of being opened', 'Windows didn\u2019t log these. You may still use them, especially command-line tools, so check before removing.', unknown, !old.length),
    section('Opened recently', 'In the last 3 months.', recent, !old.length && !unknown.length),
    section('Needed by other programs', 'Windows or other programs rely on these, so leave them installed.', support),
    !match.length && h('.empty', {}, h('h2', {}, wanted ? 'No program by that name' : 'No programs on this drive')));
}

function leftovers(groups) {
  state.dev.groups = new Set(groups.filter(ready).map((g) => g.id));
  go('developer');
}

async function remove(app) {
  const sure = await ask({
    title: `Uninstall ${app.name}?`,
    body: h('p', {}, 'Its own uninstaller opens next and may ask a few questions. Come back here when it\u2019s done.'),
    action: 'Open uninstaller',
  });
  if (sure && (await call('uninstall', { id: app.id })).ok) {
    state.leaving = app;
    toast('Uninstaller opened. This list updates when you come back.');
  }
}

// Coming back to the window after an uninstaller ran.
window.addEventListener('focus', async () => {
  const app = state.leaving;
  if (!app || !state.report || state.checking) return;
  state.checking = true;
  if ((await call('refresh_apps')).ok) await refresh();
  state.checking = false;
  if (state.report.apps.some((a) => a.id === app.id)) return render(true);
  state.leaving = null;
  render(true);
  const behind = state.report.groups.filter((g) => app.leaves.includes(g.id));
  const see = await ask({
    title: `${app.name} is gone`,
    body: behind.length
      ? h('p', {}, `It left ${size(sum(behind))} in other folders: ${behind.map((g) => g.title).join(', ')}.`)
      : h('p', {}, `${state.report.drive.letter}: now has ${size(state.report.drive.free)} free.`),
    action: behind.length ? 'See what\u2019s left' : null,
  });
  if (see && behind.length) leftovers(behind);
});

/* Developer */

const folderKind = (i) => i.name.split(' \u203a ').pop();

function developer() {
  const { report: r, dev: d } = state;
  const kinds = [...new Set(r.projects.map(folderKind))].sort();
  const all = r.projects.filter((i) => i.usage.idle_days >= d.idle && (d.kind === 'all' || folderKind(i) === d.kind));
  const visible = all.slice(0, d.shown);
  const groups = tools().filter((g) => d.groups.has(g.id) && ready(g));
  const folders = r.projects.filter((i) => d.items.has(i.id));
  const focus = r.projects.find((i) => i.id === state.focus);
  return [
    h(focus ? '.split.with' : '.split', {},
      h('.scroll', {},
        h('.head', {}, h('div', {},
          h('h1', {}, 'Developer files'),
          h('p', {}, 'Everything your tools can download or build again, in one place. Your own code is never included.'))),
        h('.section', { style: { marginTop: '0' } },
          h('header', {}, h('div', {}, h('h2', {}, 'Project folders'), h('p', {}, 'node_modules, build output and environments, longest unused first.'))),
          r.projects.length > 0 && h('.filters', {},
            visible.length > 0 && pickAll('pick-dev', visible, d.items),
            kinds.length > 1 && choose('d-kind', 'Show', d.kind, [['all', 'Everything'], ...kinds.map((k) => [k, k])], (v) => { d.kind = v; }),
            choose('d-idle', 'Unused for', d.idle, [[0, 'Any time'], [30, '1 month'], [90, '3 months'], [180, '6 months'], [365, '1 year']], (v) => { d.idle = Number(v); })),
          all.length ? h('ul.rows', {}, visible.map((i) => pickRow(i, d.items)))
            : h('.empty', {}, h('h3', {}, r.projects.length ? 'No project has been idle that long' : 'No project folders on this drive'), r.projects.length > 0 && h('p.soft', {}, `${count(r.projects.length, 'folder')} in projects you\u2019ve worked on more recently.`)),
          more(all.length, visible.length, () => { d.shown += 200; })),
        tools().length > 0 && h('.section', {},
          h('header', {}, h('div', {}, h('h2', {}, 'Packages, SDKs and tools'), h('p', {}, 'Shared downloads that pile up behind the scenes.'))),
          h('ul.rows', {}, tools().map((g) => groupRow(g, d.groups))))),
      focus && detail(focus)),
    dock(sum(groups) + sum(folders), groups.length + folders.length ? `${count(groups.length + folders.length, 'item')} selected` : 'Nothing selected',
      h('button.main.big', { disabled: !(groups.length + folders.length), onclick: () => erase(groups, folders) }, 'Delete selected')),
  ];
}

/* Folders */

const ADVICE = {
  leave: ['Leave alone', 'span.tag.stop'],
  manage: ['Handle with care', 'span.tag.look'],
  yours: ['Yours', 'span.tag'],
  clearable: ['Can be cleared', 'span.tag.go', 'clean', 'Clean up'],
  uninstall: ['Uninstall it', 'span.tag', 'programs', 'Programs'],
  developer: ['Can be cleared', 'span.tag.go', 'developer', 'Developer'],
};
const advice = (about) => about && h(ADVICE[about.advice][1], {}, ADVICE[about.advice][0]);
const route = (about) => about && ADVICE[about.advice][2] && h('button.link.small', { onclick: (e) => { e.stopPropagation(); go(ADVICE[about.advice][2]); } }, `Go to ${ADVICE[about.advice][3]}`);

async function explore() {
  const listing = await call('browse', { dir: state.dir });
  if (!listing.ok) return h('.scroll', {}, h('p', {}, 'That folder couldn\u2019t be shown.'));
  const { trail, about, rows, size: total } = listing.value;
  const open = (dir) => { state.dir = dir; render(); };
  const limit = 300;
  return h('.scroll', {},
    h('.head', {},
      h('div', {}, h('h1', {}, 'What\u2019s in each folder'), h('p', {}, 'Largest first, with what it is and the right way to deal with it.')),
      h('button', { onclick: () => call('reveal_dir', { dir: state.dir }) }, 'Show in File Explorer')),
    h('.crumbs', { role: 'navigation', 'aria-label': 'Folder' }, trail.map(([id, name], i) => i === trail.length - 1
      ? h('b', {}, name)
      : [h('button', { onclick: () => open(id) }, name), h('span.soft', { 'aria-hidden': 'true' }, '\u203a')])),
    about && h('.about', {}, advice(about), h('span', {}, say(about.text)), route(about)),
    h('ul.rows', {}, rows.slice(0, limit).map((row) => {
      const enter = row.dir !== null && row.files > 0;
      return h(enter ? 'li.item.folder.press' : 'li.item.folder', { onclick: enter ? () => open(row.dir) : null },
        h('div', { style: { minWidth: 0 } },
          enter ? h('button.name.clip', { title: row.name }, row.name) : h('span.clip', { style: { display: 'block', fontWeight: 600 }, title: row.name }, row.name),
          row.about && h('.about-line.small', {}, advice(row.about), h('span.soft', {}, say(row.about.text)), route(row.about))),
        h('.meter.share', {}, h('i', { style: { transform: `scaleX(${total ? row.size / total : 0})` } })),
        h('span.size.num', {}, size(row.size)));
    })),
    rows.length > limit && h('p.soft', { style: { marginTop: '12px' } }, `The ${(rows.length - limit).toLocaleString()} smallest aren\u2019t shown.`));
}

/* History */

async function history() {
  const runs = await call('history');
  const list = runs.ok ? runs.value : [];
  const back = async (entry) => {
    if ((await call('restore', { path: entry.path })).ok) toast(`${entry.name} is back where it was.`);
  };
  return h('.scroll', {},
    h('.head', {}, h('div', {}, h('h1', {}, 'History'), h('p', {}, 'Everything Headroom has removed. Items in the Recycle Bin can be put back until it\u2019s emptied.'))),
    list.length ? list.map((r) => h('.section', { style: { marginTop: '28px' } },
      h('header', {}, h('h2', {}, new Date(r.when * 1000).toLocaleString(undefined, { dateStyle: 'long', timeStyle: 'short' }))),
      h('ul.rows', {}, r.entries.map((e) => h('li.item.plain', {},
        h('div', {}, h('h3', {}, e.name), h('p.small.path', {}, e.path || `${count(e.count, 'file')} deleted`)),
        h('div', { style: { display: 'flex', gap: '14px', alignItems: 'center' } },
          h('span.size', {}, size(e.size)),
          e.method === 'recycled' && h('button', { onclick: () => back(e) }, 'Put back')))))))
      : h('.empty', {}, h('h2', {}, 'Nothing removed yet'), h('p.soft', {}, 'Cleanups you run will be listed here.')));
}

render();
