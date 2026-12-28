// Assembles the website: the landing page in site/, plus the real interface running on sample data at /app/.
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';

const root = new URL('../', import.meta.url);
const at = (p) => new URL(p, root);
rmSync(at('public'), { recursive: true, force: true });
mkdirSync(at('public'));
cpSync(at('site'), at('public'), { recursive: true });
cpSync(at('ui'), at('public/app'), { recursive: true });
const page = readFileSync(at('ui/index.html'), 'utf8');
if (!page.includes('<!-- demo -->')) throw new Error('ui/index.html lost its demo marker');
writeFileSync(at('public/app/index.html'), page.replace('<!-- demo -->', '<meta name="robots" content="noindex">\n    <script type="module" src="demo.js"></script>'));
console.log('Built public/');
