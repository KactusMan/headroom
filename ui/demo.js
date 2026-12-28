// Stands in for the Rust engine on the website, with a made-up laptop. The desktop app never loads this file.
const GB = 1073741824, MB = 1048576, DAY = 86400, now = Math.floor(Date.now() / 1000);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
let progress = () => {}, stopped = false, runs = [];
const drive = { letter: 'C', label: 'Windows', format: 'NTFS', total: 237 * GB, free: 6.1 * GB, system: true };
const usage = (evidence, idle, saved = idle) => ({ evidence, last_used: now - idle * DAY, idle_days: idle, saved: now - saved * DAY, modified: now - saved * DAY, read: now - idle * DAY, opened: evidence === 'opened_by_you' ? now - idle * DAY : null });
const group = (id, title, bytes, count, what, effect, folder, extra = {}) => ({ id, title, what, effect, size: bytes, count, folders: [folder], needs_admin: false, close_first: [], developer: false, last_change: 0, ...extra });
const web = ['Copies of pictures and pages from sites you\'ve visited, kept so they load faster next time.', 'Sites load a little slower the first time. You stay signed in; history, bookmarks and passwords aren\'t touched.'];
const local = 'C:\\Users\\Sam\\AppData\\Local\\';
let groups = [
  group('chrome', 'Chrome cache', 4.3 * GB, 31204, ...web, `${local}Google\\Chrome\\User Data\\Default\\Cache`),
  group('spotify', 'Spotify cache', 3.8 * GB, 2210, 'Songs you streamed, kept so they don\'t have to be fetched twice.', 'Songs stream again when you play them. Playlists live online, and songs saved for offline aren\'t touched.', `${local}Spotify\\Data`, { close_first: ['Spotify'] }),
  group('temp', 'Temporary files', 2.6 * GB, 8127, 'Scratch files that apps and installers made while working and didn\'t tidy up.', 'Nothing you\'ll notice. Only files untouched for a week are included, so running installs are safe.', `${local}Temp`),
  group('vscode', 'VS Code cache', 1.2 * GB, 411, 'Compiled copies of the editor\'s own code, plus extension installers it has already used.', 'The editor starts slower once. Settings, extensions and unsaved work aren\'t touched.', 'C:\\Users\\Sam\\AppData\\Roaming\\Code\\CachedData'),
  group('crash-reports', 'Crash reports', 640 * MB, 19, 'Snapshots of memory saved when an app crashed, meant for its developers.', 'Nothing, unless you\'re working with someone to diagnose a crash.', `${local}CrashDumps`),
  group('android-sdk', 'Android SDK', 11.4 * GB, 48210, 'Build tools, Android versions and emulator images that Android Studio downloaded.', 'You can\'t build Android apps, React Native and Flutter included, until you download it again from Android Studio\'s SDK Manager.', `${local}Android\\Sdk`, { developer: true, last_change: now - 410 * DAY }),
  group('android-emulators', 'Android virtual phones', 7.9 * GB, 86, 'The pretend phones you made for testing apps. Each one can take several gigabytes.', 'The virtual phones and everything inside them are gone. You can create new ones in Android Studio.', 'C:\\Users\\Sam\\.android\\avd', { developer: true, last_change: now - 402 * DAY }),
  group('npm', 'npm', 5.2 * GB, 77310, 'Every package npm has ever downloaded, kept in case it\'s needed again.', 'The next install downloads what it needs, so it takes longer and needs internet. Your projects keep working.', `${local}npm-cache\\_cacache`, { developer: true, last_change: now - 6 * DAY }),
];
const file = (id, name, folder, kind, bytes, u, confidence, reason, cautions = []) => ({ id, name, folder, path: `${folder}\\${name}`, kind, size: bytes, is_folder: false, usage: u, confidence, reason, cautions });
const own = 'Only you know if it matters. Make sure you have a copy if it can\'t be replaced.';
let items = [
  file(0, 'Lisbon trip raw footage.mp4', 'C:\\Users\\Sam\\Videos', 'video', 6.4 * GB, usage('never_opened', 402), 'likely', 'No sign it\'s been opened since it was saved 13 months ago.', [own]),
  file(1, 'ubuntu-24.04-desktop-amd64.iso', 'C:\\Users\\Sam\\Downloads', 'disc_image', 5.8 * GB, usage('opened_by_you', 233, 240), 'check', 'You last opened it 7 months ago.'),
  file(2, 'wedding-photos-backup.zip', 'C:\\Users\\Sam\\Documents', 'archive', 3.1 * GB, usage('never_opened', 571), 'check', 'No sign it\'s been opened since it was saved 19 months ago.', ['It looks like a backup. Those are meant to sit unopened, so check you have a newer one first.']),
  file(3, 'Unconfirmed 482113.crdownload', 'C:\\Users\\Sam\\Downloads', 'download', 1.9 * GB, usage('never_opened', 158), 'likely', 'A download that never finished, so it can\'t be opened. Started 5 months ago.'),
  file(4, 'screen-recording-standup.mkv', 'C:\\Users\\Sam\\Videos\\Captures', 'video', 1.2 * GB, usage('read', 96, 300), 'check', 'Nothing has opened it for 3 months.', [own]),
  file(5, 'obs-studio-installer.exe', 'C:\\Users\\Sam\\Downloads', 'installer', 154 * MB, usage('never_opened', 301), 'likely', 'Installer. Once the app is installed you don\'t need this file. No sign it\'s been opened since it was saved 10 months ago.'),
];
const project = (id, name, kind, bytes, idle, command = 'npm install') => ({ ...file(1e6 + id, `${name} \u203a ${kind}`, `C:\\Users\\Sam\\code\\${name}`, 'project', bytes, { ...usage('changes_only', idle), read: null }, idle >= 90 ? 'likely' : 'check', `Downloaded packages for a project you haven't worked on in ${idle} days. Your own code isn't included; "${command}" brings this folder back.`, ['You\'ll need internet to download it again, and any hand edits inside are lost.']), is_folder: true, path: `C:\\Users\\Sam\\code\\${name}\\${kind}` });
let projects = [project(0, 'hackathon-2025', 'node_modules', 1.3 * GB, 488), project(1, 'weather-app', '.next', 910 * MB, 301, 'npm run build'), project(2, 'weather-app', 'node_modules', 640 * MB, 301), project(3, 'thesis-model', '.venv', 2.2 * GB, 214, 'pip install'), project(4, 'portfolio', 'node_modules', 520 * MB, 12)];
const app = (id, name, publisher, bytes, idle, extra = {}) => ({ id, name, publisher, size: bytes, last_opened: idle === null ? null : now - idle * DAY, support: false, removable: true, leaves: [], ...extra });
let apps = [
  app('a', 'Android Studio', 'Google LLC', 3.4 * GB, 398, { leaves: ['android-sdk', 'android-emulators'] }), app('b', 'Cities: Skylines', 'Paradox', 12.8 * GB, 266), app('c', 'Postman', 'Postman', 908 * MB, 214),
  app('d', 'Google Chrome', 'Google LLC', 1.1 * GB, 0), app('e', 'Slack', 'Slack Technologies', 916 * MB, 1), app('f', 'Git', 'The Git Development Community', 403 * MB, null),
  app('g', 'Microsoft Visual C++ 2015-2022 Redistributable', 'Microsoft', 21 * MB, null, { support: true, removable: false }),
];
const sum = (l) => l.reduce((t, x) => t + x.size, 0);
const about = (advice, text) => ({ advice, text });
const row = (dir, name, bytes, note = null) => ({ dir, name, size: bytes, files: 100, modified: now, about: note });
const tree = {
  0: { path: [], rows: [row(1, 'Users', 121 * GB, about('manage', 'One folder for each person who uses this PC.')), row(2, 'Windows', 38 * GB, about('leave', 'Windows itself. Deleting things here by hand can stop the PC from starting.')), row(null, 'hiberfil.sys', 12.7 * GB, about('leave', 'Your open work is saved here while the laptop hibernates.')), row(3, 'Program Files', 44 * GB, about('uninstall', 'Your installed programs. Remove the ones you don\'t need from the Programs page.'))] },
  1: { path: [[0, 'C:\\']], name: 'Users', rows: [row(4, 'Sam', 121 * GB, about('yours', 'Your account: documents, downloads, pictures, and the settings of your apps.'))] },
  2: { path: [[0, 'C:\\']], name: 'Windows', about: about('leave', 'Windows itself. Deleting things here by hand can stop the PC from starting.'), rows: [row(null, 'WinSxS', 14 * GB, about('leave', 'Parts Windows needs for updates and repairs. It looks bigger than it is, because many files are counted twice.')), row(null, 'System32', 11 * GB, about('leave', 'The core of Windows. Never touch it.')), row(null, 'Installer', 5 * GB, about('leave', 'Needed to update or uninstall your apps. Deleting it breaks both.'))] },
  3: { path: [[0, 'C:\\']], name: 'Program Files', about: about('uninstall', 'Your installed programs. Remove the ones you don\'t need from the Programs page.'), rows: [row(null, 'Cities Skylines', 12.8 * GB), row(null, 'Android', 3.4 * GB), row(null, 'Google', 1.1 * GB)] },
  4: { path: [[0, 'C:\\'], [1, 'Users']], name: 'Sam', about: about('yours', 'Your account: documents, downloads, pictures, and the settings of your apps.'), rows: [row(null, 'AppData', 52 * GB, about('leave', 'Settings, sign-ins and saved data for your apps. Headroom clears only the safe parts.')), row(null, 'Videos', 21 * GB, about('yours', 'Your own files. Only you can say what matters here.')), row(null, 'Downloads', 17 * GB, about('yours', 'Everything you\'ve downloaded. Usually the best place to find things you no longer need.')), row(null, '.android', 7.9 * GB, about('developer', 'Android phone emulators. Remove them from the Developer page.')), row(null, '.ssh', 12 * 1024, about('leave', 'Keys that prove who you are. Losing them locks you out of things.'))] },
};
const only = 'The online demo can\'t open this. The Windows app does.';
const commands = {
  status: () => ({ drives: [drive, { letter: 'D', label: 'Media', format: 'NTFS', total: 931 * GB, free: 402 * GB, system: false }], admin: false }),
  async scan({ letter }) {
    if (letter !== 'C') throw 'The demo only has a C: drive to look through.';
    stopped = false;
    for (let i = 1; i <= 26 && !stopped; i++) {
      progress({ payload: { files: i * 31840, bytes: i * 8.9 * GB, used: 231 * GB, current: ['C:\\Windows\\WinSxS', 'C:\\Users\\Sam\\AppData\\Local', 'C:\\Program Files', 'C:\\Users\\Sam\\Videos'][i % 4] } });
      await wait(75);
    }
    return !stopped;
  },
  cancel_scan: () => { stopped = true; },
  report: () => ({ drive: { ...drive }, breakdown: { system: 52.7 * GB, apps: 44 * GB, app_data: 52 * GB, yours: drive.total - drive.free - 148.7 * GB }, groups, items, projects, apps, managed: [{ id: 'hibernation', title: 'Hibernation file', text: 'Holds your open work while the laptop hibernates, and speeds up starting. Keep it unless you never hibernate.', size: 12.7 * GB }], bin: { size: 0, count: 0, capacity: null }, tracked: true, admin: false, finished: now, files: 827840, unreadable: 214 }),
  browse({ dir }) { const t = tree[dir]; return { trail: [...t.path, [dir, t.name ?? 'C:\\']], about: t.about ?? null, size: sum(t.rows), rows: [...t.rows].sort((a, b) => b.size - a.size) }; },
  open_in: () => [],
  async clean({ groups: ids, items: picked }) {
    if (!ids.length && !picked.length) { groups.forEach((g) => { g.close_first = []; }); return { freed: 0, recycled: 0, recycled_count: 0, skipped: [] }; }
    await wait(900);
    const gone = groups.filter((g) => ids.includes(g.id)), dirs = projects.filter((i) => picked.includes(i.id)), files = items.filter((i) => picked.includes(i.id));
    groups = groups.filter((g) => !gone.includes(g)); projects = projects.filter((i) => !dirs.includes(i)); items = items.filter((i) => !files.includes(i));
    const freed = sum(gone) + sum(dirs);
    drive.free += freed;
    runs.unshift({ when: Date.now() / 1000, entries: [...gone.map((g) => ({ name: g.title, path: '', size: g.size, count: g.count, method: 'deleted' })), ...dirs.map((i) => ({ name: i.name, path: i.path, size: i.size, count: 1, method: 'deleted' })), ...files.map((i) => ({ name: i.name, path: i.path, size: i.size, count: 1, method: 'recycled', item: i }))] });
    return { freed, recycled: sum(files), recycled_count: files.length, skipped: [] };
  },
  history: () => runs,
  restore({ path }) { for (const r of runs) { const e = r.entries.find((x) => x.path === path && x.item); if (e) { items.push(e.item); r.entries = r.entries.filter((x) => x !== e); return; } } throw 'It\'s no longer in the Recycle Bin.'; },
  uninstall({ id }) { const gone = apps.find((a) => a.id === id); apps = apps.filter((a) => a.id !== id); drive.free += gone.size; setTimeout(() => window.dispatchEvent(new Event('focus')), 900); },
  refresh_apps: () => {},
};
window.__TAURI__ = {
  core: { invoke: async (name, args = {}) => { if (!commands[name]) throw only; return commands[name](args); } },
  event: { listen: async (_, f) => { progress = f; } },
};
