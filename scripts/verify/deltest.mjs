// 사용: node scripts/verify/deltest.mjs <gid> — 데몬을 거쳐 테스트 작업만 지운다(이름이 "[asana-desktop 테스트]" 로 시작하지 않으면 거부).
import { execFileSync } from 'child_process';
const SOCK = (process.env.XDG_RUNTIME_DIR || '/run/user/1000') + '/asana-desktop.sock';
const gid = process.argv[2];
if (!/^[0-9]+$/.test(gid || '')) { console.log('bad gid'); process.exit(1); }
const t = JSON.parse(execFileSync('curl', ['-s', '--unix-socket', SOCK, 'http://x/v1/tasks/' + gid]));
const name = t.row?.name ?? t.name ?? '';
if (!name.startsWith('[asana-desktop 테스트]')) { console.log('refusing: name mismatch'); process.exit(1); }
console.log('delete', execFileSync('curl', ['-s', '-o', '/dev/null', '-w', '%{http_code}', '--unix-socket', SOCK, '-X', 'DELETE', 'http://x/v1/tasks/' + gid]).toString());
