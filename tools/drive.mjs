// Drives the real app window over WebView2's debugging port and saves screenshots. Development only.
// Headless Chrome on the same port works too, for the website.
// Usage: node tools/drive.mjs <out-folder> <script.mjs>   (start the app with the port open first)
import { writeFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const [out, script] = process.argv.slice(2);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
let page;
for (let i = 0; i < 60 && !page; i++) {
  page = await fetch('http://127.0.0.1:9333/json').then((r) => r.json()).then((l) => l.find((t) => t.type === 'page')).catch(() => null);
  if (!page) await wait(250);
}
if (!page) throw new Error('The app window never appeared.');
const socket = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r) => (socket.onopen = r));
let next = 0;
const waiting = new Map();
const problems = [];
socket.onmessage = ({ data }) => {
  const m = JSON.parse(data);
  if (m.id) waiting.get(m.id)?.(m);
  if (m.method === 'Runtime.exceptionThrown') problems.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text);
  if (m.method === 'Log.entryAdded' && m.params.entry.level === 'error') problems.push(m.params.entry.text);
};
const send = (method, params = {}) => new Promise((r) => { const id = ++next; waiting.set(id, r); socket.send(JSON.stringify({ id, method, params })); });
await send('Runtime.enable');
await send('Log.enable');
const run = async (expression) => {
  const { result } = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
  if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description);
  return result.result.value;
};
const until = async (expression, ms = 100000) => {
  const end = Date.now() + ms;
  while (Date.now() < end) { if (await run(expression)) return; await wait(200); }
  throw new Error(`Timed out waiting for ${expression}`);
};
const shot = async (name) => {
  await wait(250);
  const { result } = await send('Page.captureScreenshot', { format: 'png' });
  writeFileSync(`${out}/${name}.png`, Buffer.from(result.data, 'base64'));
};
const press = (text) => run(`(() => { const b = [...document.querySelectorAll('button')].find((b) => b.textContent.trim().startsWith(${JSON.stringify(text)}) && !b.disabled); if (!b) throw new Error('no button: ' + ${JSON.stringify(text)}); b.click(); })()`);
await (await import(pathToFileURL(script))).default({ run, until, shot, press, wait, send });
console.log(problems.length ? `PROBLEMS\n${problems.join('\n')}` : 'no page errors');
socket.close();
