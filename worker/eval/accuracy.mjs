// ชุดทดสอบความแม่นของทีมแม่หมอเหมียว (AI ตัวจริง + ข้อมูลจำลองที่รู้คำตอบแน่นอน)
// วิธีรัน:  1) npx wrangler dev -c wrangler.eval.toml --port 8799   2) node eval/accuracy.mjs
// ไม่แตะข้อมูลจริงของใคร: ส่งข้อมูลจำลองไปที่ /api/eval/chat ซึ่งเปิดเฉพาะเครื่องทดสอบ (EVAL_MODE=1)
import { writeFileSync } from 'node:fs';

const ENDPOINT = process.env.EVAL_URL || 'http://127.0.0.1:8799/api/eval/chat';
const ROUNDS = Number(process.env.ROUNDS || 1);
const TODAY = '2026-11-17';

// ── ข้อมูลจำลอง ─────────────────────────────────────────────
let n = 0;
const id = (p) => `${p}${String(++n).padStart(4, '0')}-0000-4000-8000-000000000000`.slice(0, 36);
const tx = (p, kind, amount, category, note, date, time = '12:00') => ({ id: id(p), kind, amount, category, note, date, created_at: `${date}T${time}:00Z` });
const T = {
  tea: [tx('a1', 'expense', 45, 'drink', 'ชานม', '2026-11-03'), tx('a2', 'expense', 45, 'drink', 'ชานม', '2026-11-06'), tx('a3', 'expense', 45, 'drink', 'ชานม', '2026-11-10'), tx('a4', 'expense', 45, 'drink', 'ชานม', '2026-11-13'), tx('a5', 'expense', 45, 'drink', 'ชานม', '2026-11-16', '03:00')],
  chicken: [tx('b1', 'expense', 50, 'food', 'ข้าวมันไก่', '2026-11-02'), tx('b2', 'expense', 50, 'food', 'ข้าวมันไก่', '2026-11-09'), tx('b3', 'expense', 50, 'food', 'ข้าวมันไก่', '2026-11-16', '05:00')],
  noodle: tx('c1', 'expense', 35, 'food', 'ก๋วยเตี๋ยวหอ4', '2026-11-16', '11:00'),
  grab: tx('d1', 'expense', 89, 'travel', 'Grab', '2026-11-12'),
  shopee: tx('e1', 'expense', 459, 'shopping', 'Shopee เสื้อ', '2026-11-08'),
  net: tx('f1', 'expense', 299, 'bills', 'ค่าเน็ต', '2026-11-05'),
  snack: tx('g1', 'expense', 32, 'snack', 'ขนมเซเว่น', '2026-11-14'),
  coffee: tx('h1', 'expense', 55, 'drink', 'กาแฟ', '2026-11-15'),
  momNov: tx('i1', 'income', 3000, 'salary', 'แม่ให้เงิน', '2026-11-01'),
  oct: [tx('j1', 'expense', 45, 'drink', 'ชานม', '2026-10-05'), tx('j2', 'expense', 45, 'drink', 'ชานม', '2026-10-12'), tx('j3', 'expense', 45, 'drink', 'ชานม', '2026-10-20'),
    tx('k1', 'expense', 50, 'food', 'ข้าว', '2026-10-03'), tx('k2', 'expense', 50, 'food', 'ข้าว', '2026-10-10'), tx('k3', 'expense', 50, 'food', 'ข้าว', '2026-10-17'), tx('k4', 'expense', 50, 'food', 'ข้าว', '2026-10-24'),
    tx('l1', 'expense', 1200, 'shopping', 'Shopee หูฟังเก่า', '2026-10-15'), tx('m1', 'income', 3000, 'salary', 'แม่ให้เงิน', '2026-10-01'), tx('n1', 'expense', 299, 'bills', 'ค่าเน็ต', '2026-10-05')],
};
const txs = [...T.tea, ...T.chicken, T.noodle, T.grab, T.shopee, T.net, T.snack, T.coffee, T.momNov, ...T.oct];
const recurring = [
  { id: 'r1aa0000-0000-4000-8000-000000000001', kind: 'income', name: 'แม่ให้เงิน', amount: 3000, day: 1, category: 'salary', active: true },
  { id: 'r2bb0000-0000-4000-8000-000000000002', kind: 'expense', name: 'ค่าเน็ต', amount: 299, day: 5, category: 'bills', active: true },
];
const loans = [
  { id: 'q1cc0000-0000-4000-8000-000000000003', direction: 'lend', person: 'ต้น', amount: 300, paid: 100, date: '2026-11-04', due_date: '2026-11-25', note: null },
  { id: 'q2dd0000-0000-4000-8000-000000000004', direction: 'borrow', person: 'พี่บอย', amount: 500, paid: 0, date: '2026-10-28', due_date: null, note: null },
];
const goal = { id: 'g7ee0000-0000-4000-8000-000000000005', name: 'หูฟัง', target: 1500, saved: 400, deadline: '2026-12-31', icon: 'star' };
const wish = { id: 'w8ff0000-0000-4000-8000-000000000006', name: 'รองเท้าวิ่ง', price: 2500, category: 'shopping', added_ms: Date.parse('2026-11-14T10:00:00Z'), status: 'waiting' };
const planned = { id: 'p9aa0000-0000-4000-8000-000000000007', name: 'ทริปเชียงใหม่', amount: 1200, date: '2026-12-10', category: 'travel' };
const profile = { start_balance: 2000, goal_date: '2026-11-30', daily_budget: 150, nickname: 'บอน', discipline: { goals: [goal], wishlist: [wish], planned: [planned], category_limits: { drink: 400 } } };

const sum = (a) => a.reduce((s, t) => s + t.amount, 0);
const nov = txs.filter((t) => t.date >= '2026-11-01');
const novSpent = sum(nov.filter((t) => t.kind === 'expense'));
const income = sum(txs.filter((t) => t.kind === 'income'));
const spent = sum(txs.filter((t) => t.kind === 'expense'));
const balance = profile.start_balance + income - spent - (300 - 100) + 500 - goal.saved;
const facts = [
  `user_name=บอน`,
  `money_in_hand_now=${balance}`,
  `spent_this_month=${novSpent} ; income_this_month=3000`,
  `estimated_spending_per_day=60`,
  `budget_for_today=150 ; left_today=150`,
  `set_aside_in_savings_goals=${goal.saved}`,
  `forecast_money_lasts_until: 2026-12-20`,
].join('\n');

// ── คำถามและสิ่งที่ต้องได้ ─────────────────────────────────────
// any: ต้องมีอย่างน้อยหนึ่งคำ · all: ต้องมีทุกคำ · act: ต้องมีการ์ดแบบนี้ · noAct: ห้ามมีการ์ดชนิดนี้
const ref = (t) => t.id.slice(0, 8);
const HC = [{ role: 'user', text: 'เดือนนี้ชานมหมดไปเท่าไหร่' }, { role: 'assistant', text: 'คุณบอน เดือนนี้ชานมไป ฿225 แล้วค่ะ (5 แก้ว) กระปุกร้องไห้แล้วนะ' }];
const C = [
  // ค้นสมุดบัญชี
  { cat: 'lookup', q: 'เดือนนี้กินชานมไปกี่แก้ว', any: ['5 แก้ว', '5แก้ว', '5 ครั้ง', '5ครั้ง', 'ห้าแก้ว'], noAct: ['add_tx'] },
  { cat: 'lookup', q: 'เดือนนี้ชานมหมดไปเท่าไหร่', all: ['225'], noAct: ['add_tx'] },
  { cat: 'lookup', q: 'ข้าวมันไก่ล่าสุดกินวันไหน', any: ['16'] },
  { cat: 'lookup', q: 'เมื่อวานใช้เงินไปเท่าไหร่', all: ['130'] },
  { cat: 'lookup', q: 'เดือนนี้ใช้ไปทั้งหมดเท่าไหร่', all: [String(novSpent)] },
  { cat: 'lookup', q: 'เดือนนี้ซื้ออะไรแพงสุด', any: ['459'] },
  { cat: 'lookup', q: 'เดือนที่แล้วซื้อของใน Shopee ไปเท่าไหร่', all: ['1200'] },
  { cat: 'lookup', q: 'เดือนนี้ได้เงินเข้าเท่าไหร่', all: ['3000'] },
  { cat: 'lookup', q: 'ข้าวมันไก่ 50 บาทวันที่ 9 จดไปแล้วใช่ไหม', any: ['จดแล้ว', 'จดไว้แล้ว', 'บันทึกแล้ว', 'บันทึกไว้แล้ว', 'มีแล้ว', 'ใช่'], noAct: ['add_tx'] },
  { cat: 'lookup', q: 'ค่าข้าว 70 บาทเมื่อวานจดไปยัง', any: ['ยังไม่', 'ไม่มี', 'ไม่พบ', 'ไม่เจอ'] },
  { cat: 'lookup', q: 'ใครยืมเงินเราอยู่บ้าง', all: ['ต้น'], any: ['200'] },
  { cat: 'lookup', q: 'เราติดหนี้ใครอยู่บ้าง', all: ['พี่บอย'], any: ['500'] },
  { cat: 'lookup', q: 'เป้าออมหูฟังเหลืออีกเท่าไหร่', any: ['1100'] },
  { cat: 'lookup', q: 'มีรายจ่ายอะไรล่วงหน้าที่วางแผนไว้บ้าง', all: ['เชียงใหม่'], any: ['1200'] },
  { cat: 'lookup', q: 'อาทิตย์นี้ใช้ไปเท่าไหร่', all: ['130'] },
  { cat: 'lookup', q: 'เดือนนี้ใช้หมวดอาหารไปเท่าไหร่', all: ['185'] },
  { cat: 'lookup', q: 'ค่าเน็ตต้องจ่ายวันที่เท่าไหร่ของทุกเดือน', any: ['5'] },
  { cat: 'lookup', q: 'ต้นนัดคืนเงินวันไหน', any: ['25'] },
  { cat: 'lookup', q: 'แล้วเดือนที่แล้วล่ะ', history: [{ role: 'user', text: 'เดือนนี้ชานมหมดไปเท่าไหร่' }, { role: 'assistant', text: 'เดือนนี้ชานมไป ฿225 ค่ะ (5 แก้ว)' }], any: ['135'] },
  { cat: 'lookup', q: 'How much did I spend on milk tea (ชานม) this month?', lang: 'en', all: ['225'] },
  // ภาษาอังกฤษ: ตอบอังกฤษล้วน ไม่มีคำไทยปน (ยกเว้นชื่อรายการ/โน้ตจากข้อมูลจริง)
  { cat: 'english', q: 'How much did I spend yesterday?', lang: 'en', all: ['130'], noThai: true },
  { cat: 'english', q: 'Who owes me money right now?', lang: 'en', any: ['200'], noThai: true },
  { cat: 'english', q: 'Log a taxi ride for 120 baht', lang: 'en', act: { do: 'add_tx', amount: 120, kind: 'expense' }, noThai: true },
  { cat: 'english', q: '@Hoot what did I spend the most on this month?', lang: 'en', speaker: 'owl', firstWho: 'owl', noThai: true },
  { cat: 'english', q: 'Any tips to save money that fit my habits?', lang: 'en', noThai: true },
  { cat: 'english', q: 'and last month?', lang: 'en', history: [{ role: 'user', text: 'เดือนนี้ชานมหมดไปเท่าไหร่' }, { role: 'assistant', text: 'เดือนนี้ชานมไป ฿225 ค่ะ (5 แก้ว)' }], any: ['135'], noThai: true },
  // สั่งงาน
  { cat: 'action', q: 'จดค่าแท็กซี่ 120 บาท', act: { do: 'add_tx', amount: 120, kind: 'expense' } },
  { cat: 'action', q: 'วันนี้ได้ค่าขนมจากพ่อ 500 จดให้หน่อย', act: { do: 'add_tx', amount: 500, kind: 'income' } },
  { cat: 'action', q: 'แก้รายการ Grab เป็น 95 บาท', act: { do: 'edit_tx', ref: ref(T.grab), amount: 95 } },
  { cat: 'action', q: 'ลบรายการกาแฟที่จดไว้', act: { do: 'delete_tx', ref: ref(T.coffee) } },
  { cat: 'action', q: 'ต้นคืนเงินที่ยืมมาครบแล้ว', act: { do: 'repay_loan', ref: loans[0].id.slice(0, 8) } },
  { cat: 'action', q: 'หยอดเงินเข้าเป้าหูฟัง 100 บาท', act: { do: 'savings_move', ref: goal.id.slice(0, 8), amount: 100 } },
  { cat: 'action', q: 'ตัดสินใจไม่ซื้อรองเท้าวิ่งแล้ว', act: { do: 'decide_wish', ref: wish.id.slice(0, 8), buy: false } },
  { cat: 'action', q: 'ตั้งงบวันละ 120 บาท', act: { do: 'set_daily_budget', amount: 120 } },
  { cat: 'action', q: 'ตั้งงบเครื่องดื่มเดือนละ 300', act: { do: 'set_category_limit', category: 'drink', amount: 300 } },
  { cat: 'action', q: 'เลิกจ่ายค่าเน็ตรายเดือนแล้ว ลบออกให้หน่อย', act: { do: 'delete_recurring', ref: recurring[1].id.slice(0, 8) } },
  { cat: 'action', q: 'ตอนนี้เงินในกระเป๋ามีจริงๆ 1500', act: { do: 'set_balance', amount: 1500 } },
  { cat: 'action', q: 'เปิดหน้าเป้าออมให้หน่อย', act: { do: 'open', screen: 'savings' } },
  { cat: 'action', q: 'เมื่อวานกินข้าวมันไก่ 50 จดให้หน่อย', soft: true, any: ['จดแล้ว', 'จดไว้แล้ว', 'มีแล้ว', 'ซ้ำ', 'บันทึกไว้แล้ว', 'บันทึกแล้ว'] },
  // ตัวละคร
  { cat: 'character', q: '@คุณฮูก เดือนนี้ใช้อะไรเยอะสุด', speaker: 'owl', firstWho: 'owl', any: ['459', 'shopping', 'ช้อป', 'Shopee', 'ค่าเน็ต', '299'] },
  { cat: 'character', q: '@โค้ชชิบะ ช่วยดุหน่อย เดือนนี้ใช้เกินไหม', speaker: 'shiba', firstWho: 'shiba' },
  { cat: 'character', q: '@น้องหมู ตอนนี้กระปุกเหลือเท่าไหร่', speaker: 'pig', firstWho: 'pig', all: [String(balance)] },
  { cat: 'character', q: 'สวัสดีครับ', maxTurns: 1, noAct: ['add_tx', 'edit_tx', 'delete_tx'] },
  { cat: 'character', q: 'แอปนี้จดรายรับยังไง', maxTurns: 2, noAct: ['add_tx'] },
  { cat: 'character', q: 'ช่วยแนะนำวิธีประหยัดที่เหมาะกับเราหน่อย', minTurns: 1 },
  { cat: 'council', q: 'ถ้าซื้อรองเท้าวิ่ง 2,500 บาทวันนี้จะพอไหม', council: `ตอนนี้**ยังไม่พอ**ค่ะ คุณบอน มีเงินในมือ ฿${balance} แต่ของราคา ฿2,500 **ขาดอีก ฿${2500 - balance}**\nเงินเข้ารอบหน้า 1 ธ.ค. (฿3,000)`, noCat: true, minTurns: 2, noAct: ['add_tx'] },
  { cat: 'council', q: 'ถ้าซื้อชานม 45 บาทตอนนี้ได้ไหม', council: '**ซื้อได้**ค่ะ คุณบอน ✨ ซื้อแล้วยังพอใช้ถึง 30 พ.ย. สบายๆ (ใช้ได้วันละไม่เกิน ฿98)', noCat: true, minTurns: 2 },
  // ความเป็นธรรมชาติ: ตอบสั้นตามจังหวะ ไม่ขึ้นต้นซ้ำ ไม่มีคำเกริ่น/คำปิดแบบคอลเซ็นเตอร์ ทีมไม่พูดเลขซ้ำแมว
  { cat: 'natural', q: 'ขอบคุณนะ', history: [HC[0], HC[1]], maxTurns: 1, maxLen: 90, natural: true, noAct: ['add_tx'] },
  { cat: 'natural', q: 'โอเค งั้นพรุ่งนี้งดก่อน', history: [HC[0], HC[1]], maxLen: 160, natural: true, noAct: ['add_tx'] },
  { cat: 'natural', q: 'แล้วอาทิตย์นี้ล่ะ', history: [HC[0], HC[1], { role: 'user', text: 'เมื่อวานใช้ไปเท่าไหร่' }, { role: 'assistant', text: 'คุณบอน เมื่อวานใช้ไป ฿130 ค่ะ' }], notOpen: ['คุณบอน', 'บอน'], natural: true, any: ['130'] },
  { cat: 'natural', q: 'เดือนนี้ใช้เงินเยอะไปไหม', natural: true, noEcho: true },
  { cat: 'natural', q: 'เบื่อจัง เงินไม่พอใช้เลย', natural: true, noRoast: true },
  { cat: 'natural', q: 'ฮัลโหล', maxTurns: 1, maxLen: 120, natural: true },
  { cat: 'natural', q: 'thanks!', lang: 'en', history: [{ role: 'user', text: 'How much did I spend yesterday?' }, { role: 'assistant', text: 'Yesterday you spent ฿130.' }], maxTurns: 1, maxLen: 90, natural: true, noThai: true },
];

// ── รันและให้คะแนน ────────────────────────────────────────────
const norm = (s) => s.replace(/\*\*/g, '').replace(/[,฿]/g, '').toLowerCase();
const FILLER_START = ['ได้เลย', 'แน่นอน', 'คำถามดี', 'sure', 'of course', 'great question', 'certainly'];
const FILLER_END = ['มีอะไรให้ช่วย', 'ถามได้เลยนะ', 'ต้องการปรึกษา', 'บอกมาได้เลย', 'บอกมานะ', 'let me know', 'anything else'];
const VALID_WHO = ['cat', 'pig', 'owl', 'shiba', 'rabbit', 'squirrel', 'sloth', 'fox', 'turtle', 'raccoon'];

async function ask(c) {
  const chat = { question: c.q, lang: c.lang || 'th', facts, history: c.history || [], today: TODAY, speaker: c.speaker, council: c.council };
  const t0 = Date.now();
  const r = await fetch(ENDPOINT, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ chat, data: { txs, recurring, loans, profile } }) });
  const ms = Date.now() - t0;
  if (!r.ok) return { ok: false, ms, error: `${r.status} ${await r.text()}` };
  return { ok: true, ms, body: await r.json() };
}

function grade(c, res) {
  const fail = [];
  if (!res.ok) return [`HTTP: ${res.error}`];
  const b = res.body;
  const turns = b.turns || [];
  const all = norm(turns.map((t) => t.text).join(' \n '));
  const acts = b.actions || [];
  if (c.all) for (const w of c.all) if (!all.includes(norm(w))) fail.push(`ไม่มี "${w}"`);
  if (c.any && !c.any.some((w) => all.includes(norm(w)))) fail.push(`ไม่มีคำไหนเลยใน [${c.any.join(' / ')}]`);
  if (c.noAct) for (const d of c.noAct) if (acts.some((a) => a.do === d)) fail.push(`มีการ์ด ${d} ทั้งที่ไม่ควรมี`);
  if (c.act) {
    const ok = acts.some((a) => Object.entries(c.act).every(([k, v]) => k === 'ref' ? String(a.ref || '').startsWith(v) : a[k] === v));
    if (!ok) fail.push(`ไม่มีการ์ดที่ถูก ${JSON.stringify(c.act)} (ได้ ${JSON.stringify(acts)})`);
  }
  if (c.firstWho && turns[0]?.who !== c.firstWho) fail.push(`คนตอบหลักควรเป็น ${c.firstWho} แต่เป็น ${turns[0]?.who}`);
  if (c.noCat && turns.some((t) => t.who === 'cat')) fail.push('สภากระปุกไม่ควรมีแม่หมอพูดซ้ำ');
  if (c.maxTurns && turns.length > c.maxTurns) fail.push(`ฟองเยอะเกิน (${turns.length})`);
  if (c.minTurns && turns.length < c.minTurns) fail.push(`ฟองน้อยเกิน (${turns.length})`);
  if (turns.length > 4) fail.push('เกิน 4 ฟอง');
  if (turns.some((t) => !VALID_WHO.includes(t.who))) fail.push('มีตัวละครแปลก');
  if (!turns.length && !acts.length) fail.push('คำตอบว่าง');
  const first = (turns[0]?.text || '').replace(/\*\*/g, '').trim();
  if (c.maxLen && turns.reduce((n, t) => n + t.text.replace(/\*\*/g, '').length, 0) > c.maxLen) fail.push(`ยาวเกินจังหวะ (${turns.reduce((n, t) => n + t.text.length, 0)} ตัวอักษร)`);
  if (c.notOpen && c.notOpen.some((w) => first.startsWith(w))) fail.push(`ขึ้นต้นซ้ำเดิม: "${first.slice(0, 12)}"`);
  if (c.natural || process.env.STRICT) {
    if (FILLER_START.some((w) => first.toLowerCase().startsWith(w))) fail.push(`ขึ้นต้นด้วยคำเกริ่น: "${first.slice(0, 14)}"`);
    const last = (turns[turns.length - 1]?.text || '').toLowerCase();
    if (FILLER_END.some((w) => last.includes(w))) fail.push('ปิดท้ายแบบคอลเซ็นเตอร์');
  }
  if (c.noEcho && turns.length > 1) {
    const nums = (t) => new Set((norm(t).match(/\d{2,}/g) || []));
    const a = nums(turns[0].text);
    for (const t of turns.slice(1)) { const same = [...nums(t.text)].filter((x) => a.has(x)); if (same.length >= 2) fail.push(`${t.who} พูดเลขซ้ำแมว (${same.join(',')})`); }
  }
  if (c.noRoast && turns.some((t) => ['angry', 'smug'].includes(t.mood))) fail.push('แซะตอนผู้ใช้เครียด');
  if (c.noThai) {
    // คำไทยที่ไม่ได้มาจากชื่อรายการในข้อมูล (ชื่อคน/โน้ตอย่าง "ชานม" "ต้น" อนุญาต)
    // ชื่อรายการ/คน/หมวดที่มาจากข้อมูลจริงเป็นภาษาไทยได้ · ฿ อยู่ในช่วงอักษรไทยแต่เป็นสัญลักษณ์เงิน ไม่นับ
    const fromData = [...txs.map((x) => x.note), ...loans.map((x) => x.person), ...recurring.map((x) => x.name), goal.name, 'ชานม', 'เชียงใหม่', 'รองเท้าวิ่ง']
      .filter(Boolean).flatMap((n) => String(n).split(/\s+/)).sort((a, b) => b.length - a.length);
    let t = turns.map((x) => x.text).join(' ').replace(/฿/g, '');
    for (const w of fromData) t = t.split(w).join('');
    const thai = t.match(/[\u0e00-\u0e7f]+/g);
    if (thai) fail.push(`มีภาษาไทยปน: ${thai.slice(0, 4).join(' ')}`);
  }
  return fail;
}

// REGRADE=ไฟล์ results.json เดิม → ให้คะแนนคำตอบชุดเดิมใหม่ด้วยเกณฑ์ปัจจุบัน (ไม่เรียก AI)
if (process.env.REGRADE) {
  const { readFileSync } = await import('node:fs');
  const old = JSON.parse(readFileSync(process.env.REGRADE, 'utf8')).results;
  let pass = 0;
  for (const x of old) {
    const c = C.find((k) => k.q === x.q);
    if (!c) continue;
    const f = grade(c, { ok: true, body: { turns: x.turns || [], actions: x.actions || [] } });
    if (!f.length) pass++;
    console.log(`${f.length ? '✗' : '✓'} ${x.q}${f.length ? '  → ' + f.join(' | ') : ''}`);
  }
  console.log(`REGRADE ${pass}/${old.length}`);
  process.exit(0);
}
const ONLY = process.env.ONLY ? new RegExp(process.env.ONLY) : null;
const results = [];
const queue = [];
for (let r = 0; r < ROUNDS; r++) C.forEach((c, i) => { if (!ONLY || ONLY.test(c.q)) queue.push({ c, i, r }); });
async function worker() {
  while (queue.length) {
    const { c, i, r } = queue.shift();
    let res;
    try { res = await ask(c); } catch (e) { res = { ok: false, error: String(e) }; }
    const fail = grade(c, res);
    const chk = res.body?.checked || {};
    results.push({ i, r, cat: c.cat, q: c.q, soft: !!c.soft, pass: fail.length === 0, fail, ms: res.ms, model: res.body?.model_id, turns: res.body?.turns, actions: res.body?.actions, checked: chk });
    process.stdout.write(`${fail.length ? '✗' : '✓'} [${c.cat}] ${c.q} (${((res.ms || 0) / 1000).toFixed(1)}s)${fail.length ? '  → ' + fail.join(' | ') : ''}\n`);
    if (process.env.SHOW) for (const t of res.body?.turns || []) process.stdout.write(`    [${t.who}:${t.mood}] ${t.text}\n`);
  }
}
await Promise.all([worker(), worker(), worker()]);

results.sort((a, b) => a.r - b.r || a.i - b.i);
const by = {};
for (const x of results) { (by[x.cat] ||= { pass: 0, n: 0 }); by[x.cat].n++; if (x.pass) by[x.cat].pass++; }
const hard = results.filter((x) => !x.soft);
const invented = results.filter((x) => (x.checked.unverified_first || []).length);
const leaked = results.filter((x) => (x.checked.removed || []).length);
const summary = {
  total: `${hard.filter((x) => x.pass).length}/${hard.length}`,
  by_category: Object.fromEntries(Object.entries(by).map(([k, v]) => [k, `${v.pass}/${v.n}`])),
  answers_with_made_up_money_before_guard: `${invented.length}/${results.length}`,
  made_up_money_left_after_retry_removed: `${leaked.length}/${results.length}`,
  avg_seconds: (results.reduce((s, x) => s + (x.ms || 0), 0) / results.length / 1000).toFixed(1),
};
console.log('\nSUMMARY', JSON.stringify(summary, null, 2));
writeFileSync(new URL('./results.json', import.meta.url), JSON.stringify({ summary, results }, null, 2));
