// Assembles the website: the pages in site/, plus the real interface running on sample data at /app/.
// About, Contact and Privacy are written once in Markdown and served as HTML to people and Markdown to agents.
import { execFileSync } from 'node:child_process';
import { cpSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const SITE = 'https://headroom-gilt.vercel.app';
const root = new URL('../', import.meta.url);
const at = (p) => new URL(p, root);
const read = (p) => readFileSync(at(p), 'utf8').replaceAll('\r\n', '\n');
const write = (p, text) => writeFileSync(at(`public/${p}`), text);

const escape = (s) => s.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('"', '&quot;').replace(/(\w)'(\w)/g, '$1\u2019$2');
const inline = (s) => escape(s)
  .replace(/\[([^\]]+)\]\(([^)]+)\)/g, (_, text, url) => `<a href="${url.replace(SITE, '') || '/'}">${text}</a>`)
  .replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
/** Just the Markdown these pages use: headings, paragraphs and simple lists. */
const html = (markdown) => markdown.trim().split(/\n{2,}/).map((block) => {
  const heading = block.match(/^(#{1,3}) (.+)$/);
  if (heading) return `<h${heading[1].length}>${inline(heading[2])}</h${heading[1].length}>`;
  if (block.startsWith('- ')) return `<ul>${block.split('\n').map((l) => `<li>${inline(l.slice(2))}</li>`).join('')}</ul>`;
  return `<p>${inline(block)}</p>`;
}).join('\n');

rmSync(at('public'), { recursive: true, force: true });
mkdirSync(at('public'));
cpSync(at('site'), at('public'), { recursive: true, filter: (from) => !/[\\/](pages|page\.html)$/.test(from) });

const template = read('site/page.html');
const page = (file, path, { title, description, body }) => write(file, template
  .replaceAll('{{title}}', escape(title)).replaceAll('{{description}}', escape(description)).replaceAll('{{path}}', path).replace('{{body}}', () => html(body)));
const names = readdirSync(at('site/pages')).map((f) => f.replace('.md', ''));
for (const name of names) {
  const [, meta, body] = read(`site/pages/${name}.md`).match(/^---\n([\s\S]*?)\n---\n([\s\S]*)$/);
  const field = (key) => meta.match(new RegExp(`^${key}: (.+)$`, 'm'))[1];
  page(`${name}.html`, `/${name}`, { title: field('title'), description: field('description'), body });
  write(`${name}.md`, body);
}
page('404.html', '/404', { title: 'Page not found', description: 'There is nothing at this address.', body: read('site/404.md') });
writeFileSync(at('public/404.html'), readFileSync(at('public/404.html'), 'utf8').replace(/<link rel="(canonical|alternate)"[^>]*>\n/g, '').replace('<title>', '<meta name="robots" content="noindex">\n<title>'));

/** The date a source file last changed in Git; Vercel's shallow copy falls back to today. */
const changed = (path) => {
  try { return execFileSync('git', ['log', '-1', '--format=%cs', '--', path], { cwd: fileURLToPath(root), encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim() || null; } catch { return null; }
};
const today = new Date().toISOString().slice(0, 10);
const urls = [['/', 'site/index.html'], ...names.map((n) => [`/${n}`, `site/pages/${n}.md`])];
write('sitemap.xml', `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls.map(([path, source]) => `  <url><loc>${SITE}${path}</loc><lastmod>${changed(source) ?? today}</lastmod></url>`).join('\n')}\n</urlset>\n`);

cpSync(at('ui'), at('public/app'), { recursive: true });
const ui = read('ui/index.html');
if (!ui.includes('<!-- demo -->')) throw new Error('ui/index.html lost its demo marker');
write('app/index.html', ui.replace('<!-- demo -->', '<meta name="robots" content="noindex">\n    <script type="module" src="demo.js"></script>'));
console.log(`Built public/ with ${names.length + 1} pages`);
