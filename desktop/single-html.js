#!/usr/bin/env node
const fs = require('fs'), path = require('path');

const [out, site = path.join(__dirname, '../dist')] = process.argv.slice(2);
if (!out) throw new Error('Cách dùng: node single-html.js <tệp ra> [thư mục trang đã build, mặc định web/dist]');
const DIST = path.resolve(site);

const only = pattern => {
  const found = fs.readdirSync(DIST).filter(f => pattern.test(f));
  if (found.length !== 1) throw new Error(`${DIST} cần đúng 1 tệp ${pattern} (đang có ${found.length}) — hãy build lại.`);
  return path.join(DIST, found[0]);
};
const base64 = file => fs.readFileSync(file).toString('base64');
const cut = (html, pattern, by = '') => {
  if (!pattern.test(html)) throw new Error(`index.html không có ${pattern}`);
  return html.replace(pattern, () => by);
};

const assets = ['images', 'guides'].flatMap(dir => {
  const files = fs.readdirSync(path.join(DIST, dir)).filter(f => f.endsWith('.bin'));
  if (!files.length) throw new Error(`${path.join(DIST, dir)} trống — hãy build lại.`);
  return files.map(f => `<script type="text/plain" id="${dir}/${f}">${base64(path.join(DIST, dir, f))}</script>`);
});

const bindings = fs.readFileSync(only(/^trb-helper-.*\.js$/), 'utf8').replace(/<\/script/gi, '<\\/script');
const start = `<script type="module">
${bindings}
const embedded = id => document.getElementById(id)?.textContent;
const bytes = text => Uint8Array.from(atob(text), c => c.charCodeAt(0));
const download = window.fetch.bind(window);
window.fetch = (url, options) => {
  const text = typeof url === 'string' ? embedded(url) : undefined;
  return text === undefined ? download(url, options) : Promise.resolve(new Response(bytes(text)));
};
__wbg_init({ module_or_path: bytes(embedded('wasm')) }).catch(error => {
  document.getElementById('loader-status').textContent = 'Load failed: ' + error;
});
</script>`;

let html = fs.readFileSync(path.join(DIST, 'index.html'), 'utf8');
html = cut(html, /<script type="module">[\s\S]*?<\/script>/);
html = cut(html, /<meta name="google-site-verification"[^>]*>/);
html = cut(html, /<link rel="icon"[^>]*>/, `<link rel="icon" type="image/svg+xml" href="data:image/svg+xml;base64,${base64(only(/^favicon-.*\.svg$/))}">`);
html = html.replace(/<link rel="(?:modulepreload|preload)"[^>]*>/g, '');
html = cut(html, /<\/body>/, `<script type="text/plain" id="wasm">${base64(only(/^trb-helper-.*_bg\.wasm$/))}</script>\n${assets.join('\n')}\n${start}\n</body>`);

const outside = html.match(/(?:src|href)="\.\/[^"]*"/);
if (outside) throw new Error(`Còn trỏ ra tệp ngoài: ${outside[0]}`);
fs.writeFileSync(out, html);
console.log(`${out}: ${(fs.statSync(out).size / 1048576).toFixed(1)} MB, ${assets.length} ảnh`);
