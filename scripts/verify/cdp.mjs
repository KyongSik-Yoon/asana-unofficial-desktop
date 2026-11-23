// 사용: node scripts/verify/cdp.mjs <script.json>  (전용 프로필 Chrome 이 --remote-debugging-port=9222 로 떠 있어야 함)
// 단계: viewport [w,h] · nav+wait · click/rclick/cclick(Ctrl) [x,y] · text(insertText) · key{key,vk,mods} · sleep · eval(js) · shot(path)
//  — [{nav:url,wait:ms}|{eval:js}|{shot:path}|{viewport:[w,h]}] 를 순서대로 실행, 결과 JSON 출력
import fs from 'fs';
const steps = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const list = await (await fetch('http://127.0.0.1:9222/json/list')).json();
const page = list.find(t => t.type === 'page' && t.url.startsWith('https://app.asana.com/'));
if (!page) { console.log(JSON.stringify({error: 'no asana page'})); process.exit(1); }
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r, j) => { ws.onopen = r; ws.onerror = j; });
let id = 0; const pending = new Map();
ws.onmessage = ev => { const m = JSON.parse(ev.data); if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id); } };
const send = (method, params = {}) => new Promise(r => { const i = ++id; pending.set(i, r); ws.send(JSON.stringify({id: i, method, params})); });
const out = [];
for (const s of steps) {
  if (s.viewport) { const r = await send('Emulation.setDeviceMetricsOverride', {width: s.viewport[0], height: s.viewport[1], deviceScaleFactor: 1, mobile: false}); out.push({viewport: !r.error}); }
  if (s.nav) { await send('Page.navigate', {url: s.nav}); await new Promise(r => setTimeout(r, s.wait ?? 4000)); out.push({nav: s.nav.replace(/\d{6,}/g,'<gid>')}); }
  if (s.click) { const [x, y] = s.click; for (const type of ['mouseMoved','mousePressed','mouseReleased']) await send('Input.dispatchMouseEvent', {type, x, y, button: 'left', clickCount: 1}); out.push({click: s.click}); }
  if (s.rclick) { const [x, y] = s.rclick; await send('Input.dispatchMouseEvent', {type: 'mouseMoved', x, y}); await send('Input.dispatchMouseEvent', {type: 'mousePressed', x, y, button: 'right', clickCount: 1}); await send('Input.dispatchMouseEvent', {type: 'mouseReleased', x, y, button: 'right', clickCount: 1}); out.push({rclick: s.rclick}); }
  if (s.cclick) { const [x, y] = s.cclick; for (const type of ['mouseMoved','mousePressed','mouseReleased']) await send('Input.dispatchMouseEvent', {type, x, y, button: 'left', clickCount: 1, modifiers: 2}); out.push({cclick: s.cclick}); }
  if (s.text) { await send('Input.insertText', {text: s.text}); out.push({text: s.text.length}); }
  if (s.key) { await send('Input.dispatchKeyEvent', {type: 'keyDown', key: s.key, code: s.key, windowsVirtualKeyCode: s.vk, modifiers: s.mods || 0}); await send('Input.dispatchKeyEvent', {type: 'keyUp', key: s.key, code: s.key, windowsVirtualKeyCode: s.vk, modifiers: s.mods || 0}); }
  if (s.sleep) await new Promise(r => setTimeout(r, s.sleep));
  if (s.eval) { const r = await send('Runtime.evaluate', {expression: s.eval, returnByValue: true, awaitPromise: true}); out.push({eval: r.result?.result?.value ?? r.result?.exceptionDetails?.text ?? r.error}); }
  if (s.shot) { const r = await send('Page.captureScreenshot', {format: 'png'}); fs.writeFileSync(s.shot, Buffer.from(r.result.data, 'base64')); out.push({shot: s.shot.split('/').pop()}); }
}
ws.close();
console.log(JSON.stringify(out));
