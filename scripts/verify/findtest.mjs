// 사용: node scripts/verify/findtest.mjs — 내 작업 중 이름이 "[asana-desktop 테스트]" 로 시작하는 것(지울 대상)을 출력. 데몬이 떠 있어야 함.
const SOCK = (process.env.XDG_RUNTIME_DIR || '/run/user/1000') + '/asana-desktop.sock';
import { execFileSync } from 'child_process';
const me = JSON.parse(execFileSync('curl', ['-s', '--unix-socket', SOCK, 'http://x/v1/me']));
const mt = JSON.parse(execFileSync('curl', ['-s', '--unix-socket', SOCK, 'http://x/v1/my-tasks?workspace=' + me.workspace.gid]));
console.log(JSON.stringify(mt.tasks.filter(t => t.name.startsWith('[asana-desktop 테스트]')).map(t => ({gid: t.gid, name: t.name}))));
