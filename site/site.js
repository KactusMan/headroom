const $ = (id) => document.getElementById(id);
const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
document.documentElement.classList.add('js');

/* Each part of a section rises as it arrives. */
const seen = new IntersectionObserver((entries) => entries.forEach((e) => {
  if (e.isIntersecting) { e.target.classList.add('in'); seen.unobserve(e.target); }
}), { rootMargin: '0px 0px -8% 0px' });
document.querySelectorAll('.try-head > *, iframe, .ask > *, .old-text > *, .slip, .gone > h2, .pairs > div, .shot, .never > *, .how > h2, .stages, .notes li, .origin > *, .faq > h2, .faq > div > *, .close > *').forEach((el) => {
  el.classList.add('rise');
  el.style.setProperty('--d', `${([...el.parentElement.children].indexOf(el) % 4) * 0.075}s`);
  seen.observe(el);
});

/* The plate in the headline: free space going up as things are cleared. */
if (!calm) {
  const from = 2.6, to = 18.5, start = performance.now() + 900;
  const step = (t) => {
    const p = Math.min(1, Math.max(0, (t - start) / 1500));
    $('plate').textContent = (from + (to - from) * (1 - (1 - p) ** 4)).toFixed(1);
    if (p < 1) requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
} else $('plate').textContent = '18.5';

/* Can I delete it? The answers match what the app says. */
const LEAVE = ['', 'Leave it alone'], YES = ['yes', 'Yes, you can clear it'], CARE = ['care', 'Yes, but the right way'], YOURS = ['none', 'That one\u2019s your call'];
const BOOK = [
  [/^hiberfil(\.sys)?$/, LEAVE, 'Windows saves your open work here while the laptop hibernates. It can be several gigabytes, and that\u2019s normal.'],
  [/^(pagefile|swapfile)(\.sys)?$/, LEAVE, 'Extra room Windows uses when memory runs low. Windows sizes it itself.'],
  [/^winsxs$/, LEAVE, 'Parts Windows needs for updates and repairs. It looks bigger than it is, because many files are counted twice.'],
  [/^(system32|syswow64)$/, LEAVE, 'The core of Windows. Your PC won\u2019t start without it, whatever the internet says.'],
  [/^installer$/, LEAVE, 'The one inside Windows is needed to update or uninstall your apps. Deleting it breaks both.'],
  [/^programdata$/, LEAVE, 'Data that apps share between everyone who uses the PC.'],
  [/^appdata$/, LEAVE, 'Your apps\u2019 settings, sign-ins and saved data. Only certain cache folders inside it are safe, and Headroom knows which.'],
  [/^(\.ssh|\.gnupg)$/, LEAVE, 'Keys that prove who you are. Losing them locks you out of things.'],
  [/^\.git$/, LEAVE, 'The whole history of a project. Without it, only the latest version is left.'],
  [/^(node_modules|\.next|\.venv|venv)$/, YES, 'Developer tools can bring it back with one command. Headroom lists every one of them by how long the project has been idle.'],
  [/^(temp|tmp|%temp%)$/, YES, 'Scratch files apps forgot. Skip anything from the last week, in case an install is still running.'],
  [/^(npm-cache|npm cache|_cacache|yarn cache|pip cache)$/, YES, 'Packages kept in case they\u2019re needed again. The next install downloads what it needs.'],
  [/^(softwaredistribution)$/, CARE, 'Windows Update\u2019s working folder. The old downloads inside can go, but the folder itself should stay.'],
  [/^windows\.old$/, CARE, 'Your previous version of Windows. Remove it from Settings, under Temporary files. After that you can\u2019t go back.'],
  [/^(\.android|android sdk|android studio|sdk)$/, CARE, 'Uninstall Android Studio first. Its SDK and virtual phones stay behind in other folders, and those can go too.'],
  [/^\.gradle$/, YES, 'Libraries downloaded for Android and Java projects. The next build fetches them again.'],
  [/^program files( \(x86\))?$/, CARE, 'Your installed programs. Uninstall the ones you don\u2019t use instead of deleting their folders.'],
  [/^(thumbs\.db|thumbcache.*)$/, YES, 'Small picture previews. Windows draws them again as you open folders.'],
  [/^memory\.dmp$/, YES, 'A snapshot from a blue screen. Keep it only if someone is helping you find the cause.'],
  [/^\$?recycle(\.| )bin$/, YES, 'Empty it from the desktop. Check what\u2019s inside first, because that can\u2019t be undone.'],
  [/\.(crdownload|part)$/, YES, 'A download that never finished, so it can\u2019t be opened.'],
  [/\.(msi|exe)$/, YOURS, 'If it\u2019s an installer in Downloads and the app is already installed, you don\u2019t need it any more.'],
  [/\.(mp4|mov|mkv|avi|jpg|jpeg|png|psd|pdf|docx?|zip|iso)$/, YOURS, 'Only you know if it matters. Headroom can tell you when it was last opened.'],
  [/^(downloads|documents|desktop|pictures|videos)$/, YOURS, 'Your own files. Downloads is usually the best place to find things you\u2019ve finished with.'],
];
const TRIES = ['node_modules', 'WinSxS', '.android', 'AppData', 'holiday.mp4', 'Windows.old'];

function answer() {
  const text = $('query').value.trim().toLowerCase().replace(/^.*[\\/](?=.)/, '');
  const hit = BOOK.find(([name]) => name.test(text));
  const [kind, title] = hit ? hit[1] : ['none', text ? 'Not one we know by name' : 'Type a file or folder'];
  $('answer').className = `answer rise in ${kind}`;
  $('answer').querySelector('strong').textContent = title;
  $('answer').querySelector('p').textContent = hit ? hit[2] : text ? 'If you don\u2019t know what it is, leave it. Headroom looks at where a file is and what\u2019s around it before suggesting anything.' : 'Try something you\u2019ve seen on your own C: drive.';
  document.querySelectorAll('#tries button').forEach((b) => b.setAttribute('aria-pressed', b.textContent === $('query').value));
}
TRIES.forEach((name) => {
  const b = document.createElement('button');
  b.type = 'button';
  b.textContent = name;
  b.onclick = () => { $('query').value = name; answer(); };
  $('tries').append(b);
});
$('query').addEventListener('input', answer);
$('query').addEventListener('focus', () => $('query').select());

/* One name lit at a time. */
const names = [...document.querySelectorAll('#names span')];
let lit = 0;
names[0].classList.add('lit');
if (!calm) setInterval(() => { names[lit].classList.remove('lit'); lit = (lit + 1) % names.length; names[lit].classList.add('lit'); }, 1800);
