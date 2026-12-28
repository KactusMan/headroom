// Serves the Markdown version of a page to clients that prefer it (https://acceptmarkdown.com).
import { next, rewrite } from '@vercel/functions';

export const config = { matcher: ['/((?!app/|fonts/|img/).*)'] };

const PAGES = new Set(['/', '/about', '/contact', '/privacy']);

/** How much a client wants a type, from 0 to 1. The most specific matching entry wins. */
export function quality(accept, type) {
  const wanted = [type, `${type.split('/')[0]}/*`, '*/*'];
  const entries = accept.toLowerCase().split(',').map((part) => {
    const [name, ...options] = part.split(';').map((s) => s.trim());
    const q = options.find((o) => o.startsWith('q='));
    return { name, q: q ? Number(q.slice(2)) || 0 : 1 };
  });
  for (const name of wanted) {
    const entry = entries.find((e) => e.name === name);
    if (entry) return entry.q;
  }
  return 0;
}

export function wantsMarkdown(accept) {
  // Browsers never name Markdown, so a bare */* keeps getting HTML.
  return /text\/markdown/i.test(accept) && quality(accept, 'text/markdown') > 0
    && quality(accept, 'text/markdown') >= quality(accept, 'text/html');
}

export default async function middleware(request) {
  const url = new URL(request.url);
  if (!wantsMarkdown(request.headers.get('accept') ?? '')) return next();
  const path = url.pathname.replace(/(.)\/$/, '$1');
  if (PAGES.has(path)) return rewrite(new URL(path === '/' ? '/index.md' : `${path}.md`, url));
  if (/\.\w+$/.test(path)) return next();
  const body = await fetch(new URL('/404.md', url)).then((r) => r.text());
  return new Response(body, { status: 404, headers: { 'content-type': 'text/markdown; charset=utf-8', vary: 'Accept' } });
}
