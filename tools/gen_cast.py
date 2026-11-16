# -*- coding: utf-8 -*-
"""สร้างทีมสัตว์ของกระปุกจด: ไฟล์ SVG ต่อตัว + CSS แอนิเมชันรวม
ทุกตัววาดบนผืน 120×120 เส้นหมึกหนา 4 สีพาสเทล ให้เข้าชุดกับไอคอนในแอป
รัน:  python3 tools/gen_cast.py <โฟลเดอร์ svg> <ไฟล์ css>"""
import sys
I = "#3b3355"          # หมึก
css = []
def kf(name, frames):
    ps = [p for p, _ in frames]; assert ps == sorted(ps) and 0 <= ps[0] and ps[-1] <= 100, (name, ps)
    css.append("@keyframes %s { %s }" % (name, " ".join("%s%% { %s }" % (("%.2f" % p).rstrip('0').rstrip('.'), v) for p, v in frames)))
def rule(sel, body): css.append("%s { %s }" % (sel, body))
def S(w=4): return f'stroke="{I}" stroke-width="{w}" stroke-linejoin="round" stroke-linecap="round"'
def eyes(lx=47, rx=73, y=53, r=3.9):
    e = lambda x: f'<circle cx="{x}" cy="{y}" r="{r}" fill="{I}"/><circle cx="{x+1.3}" cy="{y-1.4}" r="{r*0.34:.1f}" fill="#fff"/>'
    return f'<g class="bd-blink">{e(lx)}{e(rx)}</g>'
def blush(lx=38, rx=82, y=61, c="#ff8fae"):
    return f'<ellipse cx="{lx}" cy="{y}" rx="6" ry="3.6" fill="{c}" opacity=".55"/><ellipse cx="{rx}" cy="{y}" rx="6" ry="3.6" fill="{c}" opacity=".55"/>'
def shadow(rx=32): return f'<ellipse cx="60" cy="113" rx="{rx}" ry="4.5" fill="{I}" opacity=".13"/>'
STAR = 'M0 -6 L1.7 -1.7 L6 0 L1.7 1.7 L0 6 L-1.7 1.7 L-6 0 L-1.7 -1.7 Z'
def star(x, y, cls, fill="#ffe59a", s=1): return f'<g transform="translate({x} {y}) scale({s})"><path class="{cls}" d="{STAR}" fill="{fill}" {S(2.2)}/></g>'
def wrap(who, inner, alt): return f'<svg class="buddy-svg bd-{who}" viewBox="0 0 120 120" role="img" aria-label="{alt}">{inner}</svg>'
cast = {}

# ───────── ส่วนที่ใช้ร่วมกัน ─────────
rule(".buddy-svg", "width: var(--bd, 76px); height: auto; display: block; overflow: visible; flex: 0 0 auto")
rule(".buddy-svg *", "transform-box: fill-box; transform-origin: 50% 50%")
rule(".bd-breathe", "transform-origin: 50% 100%; animation: bd-breathe 2.4s ease-in-out infinite alternate")
rule(".bd-blink", "animation: bd-blink 4.4s ease-in-out infinite")
rule(".bd-head", "transform-origin: 50% 95%; animation: bd-head 3.4s ease-in-out infinite alternate")
kf("bd-breathe", [(0, "transform: scale(1, 1)"), (100, "transform: scale(1.015, 1.03)")])
kf("bd-blink", [(0, "transform: none"), (44, "transform: none"), (47, "transform: scaleY(.1)"), (50, "transform: none"), (90, "transform: none"), (93, "transform: scaleY(.1)"), (96, "transform: none"), (100, "transform: none")])
kf("bd-head", [(0, "transform: rotate(-2.5deg)"), (100, "transform: rotate(2.5deg)")])
kf("bd-twinkle", [(0, "transform: scale(0) rotate(0deg); opacity: 0"), (35, "transform: scale(1.15) rotate(45deg); opacity: 1"), (70, "transform: scale(.3) rotate(90deg); opacity: 0"), (100, "transform: scale(0); opacity: 0")])
kf("bd-sway", [(0, "transform: rotate(-9deg)"), (100, "transform: rotate(10deg)")])

# ───────── 1) แมวดำหมอดู ─────────
F = "#5a4f78"; SH = "#b79cf2"
cat = f'''{shadow(30)}
<g class="cat-tail"><path d="M82 106 C100 108 108 94 101 82 C97 75 103 70 107 74" fill="none" stroke="{I}" stroke-width="11" stroke-linecap="round"/><path d="M82 106 C100 108 108 94 101 82 C97 75 103 70 107 74" fill="none" stroke="{F}" stroke-width="5" stroke-linecap="round"/></g>
<g class="bd-breathe"><path d="M35 111 C29 92 38 73 60 73 C82 73 91 92 85 111 Z" fill="{F}" {S()}/>
<path d="M33 96 C36 78 46 72 60 72 C74 72 84 78 87 96 C78 88 70 86 60 90 C50 86 42 88 33 96 Z" fill="{SH}" {S()}/>
<circle cx="45" cy="84" r="1.6" fill="#ffe59a"/><circle cx="76" cy="83" r="1.6" fill="#ffe59a"/><circle cx="60" cy="80" r="1.6" fill="#fff"/></g>
<g class="bd-head"><path d="M33 40 L33 13 L53 27 Z" fill="{F}" {S()}/><path d="M87 40 L87 13 L67 27 Z" fill="{F}" {S()}/>
<path d="M37 31 L37 21 L45 27 Z" fill="#ff9db8"/><path d="M83 31 L83 21 L75 27 Z" fill="#ff9db8"/>
<ellipse cx="60" cy="50" rx="30" ry="25" fill="{F}" {S()}/>
<path d="M56 32 A7 7 0 1 0 64 39 A5.2 5.2 0 1 1 56 32 Z" fill="#ffe59a" {S(1.8)}/>
<g class="bd-blink"><ellipse cx="46.5" cy="53" rx="5.6" ry="5" fill="#ffe59a" {S(2.4)}/><ellipse cx="73.5" cy="53" rx="5.6" ry="5" fill="#ffe59a" {S(2.4)}/>
<ellipse class="cat-pupil" cx="46.5" cy="53" rx="1.7" ry="3.7" fill="{I}"/><ellipse class="cat-pupil" cx="73.5" cy="53" rx="1.7" ry="3.7" fill="{I}"/></g>
<path d="M57.5 59 L62.5 59 L60 62 Z" fill="#ff9db8" {S(1.6)}/><path d="M60 62 q-3 4 -6.5 1.5 M60 62 q3 4 6.5 1.5" fill="none" {S(2.2)}/>
<path d="M36 60 L27 58 M36 64 L28 66 M84 60 L93 58 M84 64 L92 66" stroke="#fff" stroke-width="1.8" stroke-linecap="round" opacity=".85"/></g>
<circle class="cat-glow" cx="60" cy="96" r="20" fill="#bfe6ff"/>
<path d="M49 113 L71 113 L67 106 L53 106 Z" fill="{SH}" {S(3.4)}/>
<circle cx="60" cy="95" r="14" fill="#dff1ff" {S()}/>
<g class="cat-swirl"><path d="M52 96 q3 -9 11 -6 q7 3 2 9 q-4 4 -8 0" fill="none" stroke="#8fc9ff" stroke-width="2.8" stroke-linecap="round"/><circle cx="64" cy="101" r="1.6" fill="#b79cf2"/></g>
<path d="M51 89 q3 -5 8 -6" fill="none" stroke="#fff" stroke-width="3" stroke-linecap="round"/>
<ellipse class="cat-pawL" cx="42" cy="97" rx="6.5" ry="8" fill="{F}" {S()}/><ellipse class="cat-pawR" cx="78" cy="97" rx="6.5" ry="8" fill="{F}" {S()}/>
{star(26, 84, "cat-st1")}{star(96, 92, "cat-st2", "#fff", .8)}{star(60, 70, "cat-st3", "#ffe59a", .7)}'''
cast["cat"] = wrap("cat", cat, "แมวดำหมอดู")
rule(".cat-tail", "transform-origin: 0% 100%; animation: bd-sway 2.6s ease-in-out infinite alternate")
rule(".cat-glow", "animation: cat-glow 2.2s ease-in-out infinite alternate")
rule(".cat-swirl", "animation: cat-swirl 5s linear infinite")
rule(".cat-pawL", "animation: cat-paw 2.2s ease-in-out infinite alternate")
rule(".cat-pawR", "animation: cat-paw 2.2s ease-in-out -1.1s infinite alternate")
rule(".cat-pupil", "animation: cat-pupil 6s ease-in-out infinite")
rule(".cat-st1", "animation: bd-twinkle 2.4s ease-out infinite"); rule(".cat-st2", "animation: bd-twinkle 2.4s ease-out .8s infinite"); rule(".cat-st3", "animation: bd-twinkle 2.4s ease-out 1.6s infinite")
kf("cat-glow", [(0, "opacity: .25; transform: scale(.85)"), (100, "opacity: .8; transform: scale(1.08)")])
kf("cat-swirl", [(0, "transform: rotate(0deg)"), (100, "transform: rotate(360deg)")])
kf("cat-paw", [(0, "transform: translate(0, 1px) rotate(-6deg)"), (100, "transform: translate(0, -7px) rotate(8deg)")])
kf("cat-pupil", [(0, "transform: scaleX(1)"), (60, "transform: scaleX(1)"), (68, "transform: scaleX(2.4)"), (86, "transform: scaleX(2.4)"), (94, "transform: scaleX(1)"), (100, "transform: scaleX(1)")])

# ───────── 2) นกฮูกนักบัญชี ─────────
F = "#d9b48c"
owl = f'''{shadow(30)}
<g class="owl-all"><ellipse cx="50" cy="110" rx="7" ry="4" fill="#ffb347" {S(3)}/><ellipse cx="70" cy="110" rx="7" ry="4" fill="#ffb347" {S(3)}/>
<path d="M36 44 L33 20 L52 32 Z" fill="{F}" {S()}/><path d="M84 44 L87 20 L68 32 Z" fill="{F}" {S()}/>
<g class="bd-breathe"><ellipse cx="60" cy="68" rx="32" ry="41" fill="{F}" {S()}/>
<ellipse cx="60" cy="86" rx="20" ry="21" fill="#fff3df"/>
<path d="M50 80 l4 4 l4 -4 M62 80 l4 4 l4 -4 M56 90 l4 4 l4 -4" fill="none" stroke="#e3c39a" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/></g>
<ellipse class="owl-wingL" cx="29" cy="80" rx="8" ry="17" fill="#c79f72" {S()}/>
<circle cx="46.5" cy="56" r="13.5" fill="#fff" {S()}/><circle cx="73.5" cy="56" r="13.5" fill="#fff" {S()}/>
<path d="M58.5 53 q1.5 -2 3 0" fill="none" {S(3)}/>
<g class="owl-eyes"><g class="bd-blink"><circle cx="47.5" cy="57" r="5.4" fill="{I}"/><circle cx="72.5" cy="57" r="5.4" fill="{I}"/><circle cx="49.3" cy="55" r="1.9" fill="#fff"/><circle cx="74.3" cy="55" r="1.9" fill="#fff"/></g></g>
<path d="M55.5 66 L64.5 66 L60 74.5 Z" fill="#ffb347" {S(3)}/>
<g class="owl-board"><rect x="72" y="76" width="30" height="34" rx="4" fill="#fff" {S(3.6)}/><rect x="81" y="72.5" width="12" height="7" rx="2.5" fill="#b5dcf7" {S(3)}/>
<path d="M77 104 h20" stroke="{I}" stroke-width="2.4" stroke-linecap="round"/>
<rect class="owl-bar owl-b1" x="78.5" y="94" width="4.6" height="9" fill="#ffc2d1"/><rect class="owl-bar owl-b2" x="84.8" y="89" width="4.6" height="14" fill="#bfe8d2"/><rect class="owl-bar owl-b3" x="91.1" y="84" width="4.6" height="19" fill="#ffe59a"/></g>
<g transform="translate(72.5 95)"><ellipse rx="5.5" ry="8.5" fill="#c79f72" {S()} transform="rotate(18)"/></g></g>'''
cast["owl"] = wrap("owl", owl, "นกฮูกนักบัญชี")
rule(".owl-all", "transform-origin: 50% 100%; animation: owl-tilt 5s ease-in-out infinite")
rule(".owl-wingL", "transform-origin: 60% 0%; animation: owl-wing 5s ease-in-out infinite")
rule(".owl-eyes", "animation: owl-look 5s ease-in-out infinite")
rule(".owl-bar", "transform-origin: 50% 100%; animation: owl-bar 4s cubic-bezier(.34,1.56,.64,1) infinite")
rule(".owl-b2", "animation-delay: .25s"); rule(".owl-b3", "animation-delay: .5s")
kf("owl-tilt", [(0, "transform: rotate(0deg)"), (20, "transform: rotate(0deg)"), (30, "transform: rotate(5deg)"), (55, "transform: rotate(5deg)"), (65, "transform: rotate(-3deg)"), (85, "transform: rotate(-3deg)"), (95, "transform: rotate(0deg)"), (100, "transform: rotate(0deg)")])
kf("owl-wing", [(0, "transform: rotate(0deg)"), (66, "transform: rotate(0deg)"), (74, "transform: rotate(38deg)"), (80, "transform: rotate(28deg)"), (86, "transform: rotate(38deg)"), (94, "transform: rotate(0deg)"), (100, "transform: rotate(0deg)")])
kf("owl-look", [(0, "transform: none"), (22, "transform: none"), (30, "transform: translate(3px, 2px)"), (55, "transform: translate(3px, 2px)"), (65, "transform: none"), (100, "transform: none")])
kf("owl-bar", [(0, "transform: scaleY(0)"), (12, "transform: scaleY(0)"), (30, "transform: scaleY(1)"), (86, "transform: scaleY(1)"), (96, "transform: scaleY(0)"), (100, "transform: scaleY(0)")])

# ───────── 3) ชิบะโค้ช ─────────
F = "#f5b062"; CR = "#fff3df"
shiba = f'''<ellipse class="shi-shadow" cx="60" cy="113" rx="31" ry="4.5" fill="{I}" opacity=".13"/>
<g class="shi-hop"><g class="shi-tail"><path d="M82 96 C96 98 100 84 92 78 C86 74 82 80 86 84" fill="{CR}" {S()}/></g>
<g class="bd-breathe"><path d="M36 111 C30 92 38 74 60 74 C82 74 90 92 84 111 Z" fill="{F}" {S()}/><ellipse cx="60" cy="98" rx="14" ry="13" fill="{CR}"/></g>
<ellipse cx="40" cy="96" rx="6" ry="9" fill="{F}" {S()}/>
<g class="shi-arm"><path d="M78 92 C84 86 88 78 90 70" fill="none" stroke="{I}" stroke-width="13" stroke-linecap="round"/><path d="M78 92 C84 86 88 78 90 70" fill="none" stroke="{F}" stroke-width="6" stroke-linecap="round"/>
<circle cx="92" cy="60" r="9" fill="#fff" {S(3.4)}/><rect x="89.5" y="47" width="5" height="5" rx="1.5" fill="#ff6b6b" {S(2.4)}/><path class="shi-hand" d="M92 60 L92 54" {S(2.6)}/></g>
<g class="bd-head"><path d="M35 40 L35 16 L54 30 Z" fill="{F}" {S()}/><path d="M85 40 L85 16 L66 30 Z" fill="{F}" {S()}/>
<path d="M39 32 L39 23 L46 28 Z" fill="{CR}"/><path d="M81 32 L81 23 L74 28 Z" fill="{CR}"/>
<ellipse cx="60" cy="50" rx="30" ry="25" fill="{F}" {S()}/>
<path d="M32 55 C36 73 50 76 60 70 C70 76 84 73 88 55 C80 62 70 60 60 56 C50 60 40 62 32 55 Z" fill="{CR}"/>
<ellipse cx="60" cy="50" rx="30" ry="25" fill="none" {S()}/>
<path d="M31 41 Q60 27 89 41 L89 47.5 Q60 33.5 31 47.5 Z" fill="#ff6b6b" {S(3)}/>
<g class="shi-knot"><path d="M88 44 l11 -4 l-2 7 Z M88 45 l10 6 l-6 3 Z" fill="#ff6b6b" {S(2.6)}/></g>
<path d="M41 47 l9 2.5 M79 47 l-9 2.5" {S(3)}/>{eyes(47, 73, 55, 3.7)}
<ellipse cx="60" cy="62" rx="4" ry="2.8" fill="{I}"/><path d="M60 65 q-3.5 4.5 -7.5 1.5 M60 65 q3.5 4.5 7.5 1.5" fill="none" {S(2.4)}/>
{blush(37, 83, 63, "#ff9c7a")}</g>
<g class="shi-fweet"><path d="M20 30 l-8 -5 M17 40 l-9 0 M21 50 l-8 5" stroke="#ff6b6b" stroke-width="3.4" stroke-linecap="round"/></g></g>'''
cast["shiba"] = wrap("shiba", shiba, "ชิบะโค้ช")
rule(".shi-hop", "transform-origin: 50% 100%; animation: shi-hop 1.6s ease-in-out infinite")
rule(".shi-shadow", "animation: shi-shadow 1.6s ease-in-out infinite")
rule(".shi-tail", "transform-origin: 0% 100%; animation: bd-sway .32s ease-in-out infinite alternate")
rule(".shi-arm", "transform-origin: 10% 95%; animation: shi-arm 1.6s ease-in-out infinite")
rule(".shi-hand", "transform-origin: 50% 100%; animation: cat-swirl 2s linear infinite")
rule(".shi-knot", "transform-origin: 0% 50%; animation: bd-sway .5s ease-in-out infinite alternate")
rule(".shi-fweet", "transform-origin: 100% 50%; animation: shi-fweet 1.6s ease-out infinite")
kf("shi-hop", [(0, "transform: scale(1.04, .95)"), (22, "transform: translateY(-9px) scale(.98, 1.03)"), (44, "transform: scale(1.04, .95)"), (56, "transform: none"), (100, "transform: none")])
kf("shi-shadow", [(0, "transform: scaleX(1.03)"), (22, "transform: scaleX(.8)"), (44, "transform: scaleX(1.03)"), (100, "transform: scaleX(1)")])
kf("shi-arm", [(0, "transform: rotate(10deg)"), (22, "transform: rotate(-16deg)"), (44, "transform: rotate(10deg)"), (100, "transform: rotate(6deg)")])
kf("shi-fweet", [(0, "opacity: 0; transform: scale(.4)"), (10, "opacity: 1; transform: scale(1)"), (34, "opacity: 1; transform: scale(1.15)"), (50, "opacity: 0; transform: scale(1.3)"), (100, "opacity: 0; transform: scale(.4)")])

# ───────── 4) กระต่ายเลขา ─────────
F = "#fff5ea"
rabbit = f'''{shadow(29)}
<g class="bd-breathe"><path d="M37 111 C31 93 39 76 60 76 C81 76 89 93 83 111 Z" fill="{F}" {S()}/></g>
<g class="bd-head"><g class="rab-earL"><ellipse cx="47" cy="19" rx="7.5" ry="18" fill="{F}" {S()}/><ellipse cx="47" cy="21" rx="3.2" ry="11" fill="#ffc2d1"/></g>
<g class="rab-earR"><ellipse cx="73" cy="19" rx="7.5" ry="18" fill="{F}" {S()}/><ellipse cx="73" cy="21" rx="3.2" ry="11" fill="#ffc2d1"/></g>
<ellipse cx="60" cy="54" rx="29" ry="24" fill="{F}" {S()}/>{eyes(47, 73, 55, 3.9)}{blush(38, 82, 63)}
<g class="rab-nose"><path d="M57.3 61 L62.7 61 L60 64.2 Z" fill="#ff9db8" {S(1.6)}/></g>
<path d="M60 64.5 q-3.5 4 -7 1.5 M60 64.5 q3.5 4 7 1.5" fill="none" {S(2.3)}/><rect x="57.6" y="67.4" width="4.8" height="4.6" rx="1" fill="#fff" {S(1.8)}/>
<path d="M30 40 q-3 -8 4 -10" fill="none" stroke="#b5dcf7" stroke-width="3.4" stroke-linecap="round"/></g>
<g><rect x="37" y="82" width="34" height="29" rx="3.5" fill="#fff" {S(3.6)}/><path d="M43 82 v-3 M51 82 v-3 M59 82 v-3 M67 82 v-3" {S(2.6)}/>
<path class="rab-ln rab-l1" d="M43 90.5 h21" stroke="#b5dcf7" stroke-width="3" stroke-linecap="round" pathLength="1"/><path class="rab-ln rab-l2" d="M43 97 h21" stroke="#ffc2d1" stroke-width="3" stroke-linecap="round" pathLength="1"/><path class="rab-ln rab-l3" d="M43 103.5 h14" stroke="#bfe8d2" stroke-width="3" stroke-linecap="round" pathLength="1"/></g>
<ellipse cx="34" cy="98" rx="6" ry="8" fill="{F}" {S()}/>
<g class="rab-pen"><path d="M66 100 L84 78 L90 83 L72 105 Z" fill="#ffe59a" {S(3)}/><path d="M66 100 L72 105 L64.5 107 Z" fill="#ffd7b0" {S(2.4)}/><path d="M84 78 L90 83 L93 79.5 L87 74.5 Z" fill="#ff9db8" {S(2.6)}/>
<ellipse cx="80" cy="93" rx="6.5" ry="7.5" fill="{F}" {S()}/></g>'''
cast["rabbit"] = wrap("rabbit", rabbit, "กระต่ายเลขา")
rule(".rab-earL", "transform-origin: 50% 100%; animation: rab-earL 4.8s ease-in-out infinite")
rule(".rab-earR", "transform-origin: 50% 100%; animation: rab-earR 4.8s ease-in-out infinite")
rule(".rab-nose", "animation: rab-nose 1.1s ease-in-out infinite")
rule(".rab-pen", "transform-origin: 0% 100%; animation: rab-pen 4.8s ease-in-out infinite")
rule(".rab-ln", "stroke-dasharray: 1; animation: rab-l1 4.8s ease-in-out infinite")
rule(".rab-l2", "animation-name: rab-l2"); rule(".rab-l3", "animation-name: rab-l3")
kf("rab-earL", [(0, "transform: rotate(-6deg)"), (50, "transform: rotate(-9deg)"), (100, "transform: rotate(-6deg)")])
kf("rab-earR", [(0, "transform: rotate(8deg)"), (58, "transform: rotate(8deg)"), (66, "transform: rotate(58deg)"), (84, "transform: rotate(54deg)"), (92, "transform: rotate(4deg)"), (96, "transform: rotate(10deg)"), (100, "transform: rotate(8deg)")])
kf("rab-nose", [(0, "transform: none"), (50, "transform: translateY(-.8px) scale(1.18)"), (100, "transform: none")])
def wr(a, b, y): return [(a + (b - a) * i / 6, f"transform: translate({-21 + 21 * i / 6:.1f}px, {y + (1.5 if i % 2 else -1.5):.1f}px) rotate({3 if i % 2 else -3}deg)") for i in range(7)]
kf("rab-pen", [(0, "transform: translate(-21px, -13px)")] + wr(4, 24, -13) + [(27, "transform: translate(-21px, -6.5px)")] + wr(29, 49, -6.5) + [(52, "transform: translate(-21px, 0px)")] + [(54 + (70 - 54) * i / 4, f"transform: translate({-21 + 14 * i / 4:.1f}px, {(1.5 if i % 2 else -1.5):.1f}px) rotate({3 if i % 2 else -3}deg)") for i in range(5)] + [(78, "transform: translate(4px, -4px) rotate(-8deg)"), (92, "transform: translate(4px, -4px) rotate(-8deg)"), (100, "transform: translate(-21px, -13px)")])
for n, (a, b) in enumerate([(4, 24), (29, 49), (54, 70)], 1):
    kf(f"rab-l{n}", [(0, "stroke-dashoffset: 1; opacity: 1"), (a, "stroke-dashoffset: 1; opacity: 1"), (b, "stroke-dashoffset: 0; opacity: 1"), (92, "stroke-dashoffset: 0; opacity: 1"), (97, "stroke-dashoffset: 0; opacity: 0"), (100, "stroke-dashoffset: 1; opacity: 0")])

# ───────── 5) กระรอกนักออม ─────────
F = "#eaa56b"; D = "#d58a4c"
squirrel = f'''{shadow(31)}
<g class="sq-tail"><path d="M40 110 C10 108 2 66 24 46 C40 32 58 46 48 62 C41 72 30 68 35 59 C26 72 32 92 48 100 Z" fill="{D}" {S()}/><path d="M22 60 C20 76 26 92 38 100" fill="none" stroke="#f3c08f" stroke-width="4" stroke-linecap="round"/></g>
<g class="bd-breathe"><path d="M40 111 C34 93 41 76 62 76 C83 76 90 93 85 111 Z" fill="{F}" {S()}/><ellipse cx="62" cy="99" rx="13" ry="12" fill="#fff3df"/></g>
<g class="bd-head"><path d="M40 36 C38 24 44 18 52 22 L54 34 Z" fill="{F}" {S()}/><path d="M84 36 C86 24 80 18 72 22 L70 34 Z" fill="{F}" {S()}/>
<ellipse cx="62" cy="52" rx="29" ry="24" fill="{F}" {S()}/>
<g class="sq-cheekL"><circle cx="45" cy="63" r="9.5" fill="#fff3df"/></g><g class="sq-cheekR"><circle cx="79" cy="63" r="9.5" fill="#fff3df"/></g>
<ellipse cx="62" cy="52" rx="29" ry="24" fill="none" {S()}/>{eyes(50, 74, 52, 4)}
<ellipse cx="62" cy="59" rx="3" ry="2.2" fill="{I}"/><path d="M62 61.5 q-3 3.6 -6 1 M62 61.5 q3 3.6 6 1" fill="none" {S(2.2)}/><rect x="59.6" y="63.6" width="4.8" height="4.6" rx="1" fill="#fff" {S(1.8)}/>
{blush(38, 86, 60, "#ff9c7a")}</g>
<g class="sq-coin"><circle cx="62" cy="93" r="10" fill="#ffe59a" {S(3.2)}/><circle cx="62" cy="93" r="6.3" fill="none" stroke="#e9c75a" stroke-width="1.8"/><text x="62" y="97" text-anchor="middle" class="bd-baht">฿</text></g>
<ellipse cx="49" cy="96" rx="6" ry="7.5" fill="{F}" {S()}/><ellipse cx="75" cy="96" rx="6" ry="7.5" fill="{F}" {S()}/>'''
cast["squirrel"] = wrap("squirrel", squirrel, "กระรอกนักออม")
rule(".bd-baht", "font: 700 11px sans-serif; fill: #3b3355")
rule(".sq-tail", "transform-origin: 80% 100%; animation: sq-tail 2.8s ease-in-out infinite alternate")
rule(".sq-coin", "animation: sq-coin 3.6s ease-in-out infinite")
rule(".sq-cheekL, .sq-cheekR", "animation: sq-cheek 3.6s ease-in-out infinite")
kf("sq-tail", [(0, "transform: rotate(-5deg)"), (100, "transform: rotate(7deg)")])
kf("sq-coin", [(0, "transform: translateY(22px) scale(.6); opacity: 0"), (10, "transform: translateY(0) scale(1.08); opacity: 1"), (16, "transform: none; opacity: 1"), (42, "transform: none; opacity: 1"), (52, "transform: translateY(-24px) scale(.55); opacity: 1"), (55, "transform: translateY(-27px) scale(.2); opacity: 0"), (100, "transform: translateY(-27px) scale(.2); opacity: 0")])
kf("sq-cheek", [(0, "transform: none"), (52, "transform: none"), (58, "transform: scale(1.45)"), (64, "transform: scale(1.3)"), (70, "transform: scale(1.42)"), (76, "transform: scale(1.3)"), (82, "transform: scale(1.38)"), (94, "transform: none"), (100, "transform: none")])

# ───────── 6) สลอธใจเย็น ─────────
F = "#cdb79e"; D = "#8d735d"
sloth = f'''{shadow(31)}
<g class="bd-breathe"><path d="M34 111 C28 92 37 74 60 74 C83 74 92 92 86 111 Z" fill="{F}" {S()}/></g>
<g class="slo-head"><ellipse cx="60" cy="50" rx="30" ry="25" fill="{F}" {S()}/><ellipse cx="60" cy="53" rx="22" ry="18" fill="#fff3df"/>
<path d="M36 50 C40 42 50 44 53 51 C50 58 40 60 36 50 Z" fill="{D}"/><path d="M84 50 C80 42 70 44 67 51 C70 58 80 60 84 50 Z" fill="{D}"/>
<g class="slo-eyes"><circle cx="47" cy="51" r="3.2" fill="#fff"/><circle cx="73" cy="51" r="3.2" fill="#fff"/><circle cx="47.4" cy="51.6" r="1.9" fill="{I}"/><circle cx="72.6" cy="51.6" r="1.9" fill="{I}"/></g>
<g class="slo-lids"><path d="M42.5 51 q4.5 3.4 9 0 M68.5 51 q4.5 3.4 9 0" fill="none" stroke="#fff" stroke-width="2.6" stroke-linecap="round"/></g>
<ellipse cx="60" cy="58" rx="4.2" ry="3" fill="{D}"/><path d="M53 64 q7 5 14 0" fill="none" {S(2.4)}/>
<path d="M50 27 q4 -7 10 -3 q5 -5 10 2" fill="none" {S(3)}/></g>
<g class="slo-glass"><path d="M48 80 h24 M48 110 h24" {S(3.6)}/><path d="M51 80 C51 90 58 92 58 95 C58 98 51 100 51 110 L69 110 C69 100 62 98 62 95 C62 92 69 90 69 80 Z" fill="#e9f6ff" {S(3)}/>
<path class="slo-top" d="M53.5 83 h13 C66 88 61 91 60 93 C59 91 54 88 53.5 83 Z" fill="#ffe59a"/><path class="slo-bot" d="M52.5 109 C53 104 57 101 60 100 C63 101 67 104 67.5 109 Z" fill="#ffe59a"/>
<path class="slo-grain" d="M60 93 v8" stroke="#ffe59a" stroke-width="1.8" stroke-dasharray="1.5 2.5"/></g>
<path d="M36 86 C36 98 42 104 50 102" fill="none" stroke="{I}" stroke-width="12" stroke-linecap="round"/><path d="M36 86 C36 98 42 104 50 102" fill="none" stroke="{F}" stroke-width="5.5" stroke-linecap="round"/>
<path d="M84 86 C84 98 78 104 70 102" fill="none" stroke="{I}" stroke-width="12" stroke-linecap="round"/><path d="M84 86 C84 98 78 104 70 102" fill="none" stroke="{F}" stroke-width="5.5" stroke-linecap="round"/>
<text class="slo-z slo-z1" x="92" y="34">z</text><text class="slo-z slo-z2" x="100" y="24">z</text>'''
cast["sloth"] = wrap("sloth", sloth, "สลอธใจเย็น")
rule(".slo-head", "transform-origin: 50% 95%; animation: slo-head 7s ease-in-out infinite")
rule(".slo-eyes", "animation: slo-eyes 7s steps(1, end) infinite"); rule(".slo-lids", "opacity: 0; animation: slo-lids 7s steps(1, end) infinite")
rule(".slo-top", "transform-origin: 50% 100%; animation: slo-top 7s linear infinite"); rule(".slo-bot", "transform-origin: 50% 100%; animation: slo-bot 7s linear infinite")
rule(".slo-grain", "animation: slo-grain .5s linear infinite")
rule(".slo-glass", "animation: slo-flip 7s ease-in-out infinite")
rule(".slo-z", "font: 700 13px sans-serif; fill: var(--ink); opacity: 0; animation: slo-z 7s ease-out infinite"); rule(".slo-z2", "font-size: 10px; animation-delay: .7s")
kf("slo-head", [(0, "transform: rotate(-3deg)"), (40, "transform: rotate(3deg)"), (55, "transform: rotate(5deg) translateY(2px)"), (86, "transform: rotate(5deg) translateY(2px)"), (92, "transform: rotate(-4deg)"), (100, "transform: rotate(-3deg)")])
kf("slo-eyes", [(0, "opacity: 1"), (20, "opacity: 0"), (24, "opacity: 1"), (50, "opacity: 0"), (88, "opacity: 1"), (100, "opacity: 1")])
kf("slo-lids", [(0, "opacity: 0"), (20, "opacity: 1"), (24, "opacity: 0"), (50, "opacity: 1"), (88, "opacity: 0"), (100, "opacity: 0")])
kf("slo-top", [(0, "transform: scaleY(1)"), (86, "transform: scaleY(.05)"), (100, "transform: scaleY(.05)")])
kf("slo-bot", [(0, "transform: scaleY(.05)"), (86, "transform: scaleY(1)"), (100, "transform: scaleY(1)")])
kf("slo-grain", [(0, "stroke-dashoffset: 0"), (100, "stroke-dashoffset: -4")])
kf("slo-flip", [(0, "transform: rotate(0deg)"), (88, "transform: rotate(0deg)"), (99.9, "transform: rotate(180deg)"), (100, "transform: rotate(0deg)")])
kf("slo-z", [(0, "opacity: 0; transform: translate(-6px, 8px) scale(.6)"), (52, "opacity: 0; transform: translate(-6px, 8px) scale(.6)"), (62, "opacity: 1; transform: none"), (78, "opacity: 1; transform: translate(4px, -8px)"), (88, "opacity: 0; transform: translate(7px, -14px)"), (100, "opacity: 0; transform: translate(-6px, 8px)")])

# ───────── 7) จิ้งจอกฝ่ายยืม-คืน ─────────
F = "#ff9c5e"; W = "#fff6ea"; D = "#7a4a3a"
fox = f'''{shadow(31)}
<g class="fox-tail"><path d="M80 108 C104 110 112 88 100 72 C96 86 86 92 78 96 Z" fill="{F}" {S()}/><path d="M100 72 C106 80 106 90 101 97 C98 90 99 82 100 72 Z" fill="{W}" {S(3)}/></g>
<g class="bd-breathe"><path d="M36 111 C30 92 38 74 60 74 C82 74 90 92 84 111 Z" fill="{F}" {S()}/><path d="M50 111 C46 98 52 88 60 88 C68 88 74 98 70 111 Z" fill="{W}"/></g>
<g class="bd-head"><path d="M33 42 L30 12 L55 30 Z" fill="{F}" {S()}/><path d="M87 42 L90 12 L65 30 Z" fill="{F}" {S()}/>
<path d="M33 22 L31 14 L38 19 Z" fill="{D}"/><path d="M87 22 L89 14 L82 19 Z" fill="{D}"/>
<path d="M30 48 C30 34 44 26 60 26 C76 26 90 34 90 48 C90 62 72 76 60 78 C48 76 30 62 30 48 Z" fill="{F}" {S()}/>
<path d="M31 54 C40 56 52 60 60 78 C68 60 80 56 89 54 C86 64 72 75 60 78 C48 75 34 64 31 54 Z" fill="{W}"/>
<path d="M30 48 C30 34 44 26 60 26 C76 26 90 34 90 48 C90 62 72 76 60 78 C48 76 30 62 30 48 Z" fill="none" {S()}/>
<g class="bd-blink"><path d="M41 51 q5.5 -5 11 0 q-5.5 3.4 -11 0 Z" fill="{I}"/><path d="M68 51 q5.5 -5 11 0 q-5.5 3.4 -11 0 Z" fill="{I}"/></g>
<path class="fox-brow" d="M67 44 q6 -4 12 -1" fill="none" {S(2.6)}/><path d="M41 44.5 q6 -2 12 0" fill="none" {S(2.6)}/>
<ellipse cx="60" cy="68" rx="3.6" ry="2.6" fill="{I}"/><path d="M52 71 q4 3 8 1" fill="none" {S(2.2)}/></g>
<g transform="translate(40 97) rotate(-8)"><rect x="-12" y="-13.5" width="24" height="27" rx="3" fill="#fff" {S(3.4)}/><path d="M-7 -5.5 h13 M-7 .5 h12 M-7 6.5 h7" stroke="#b5dcf7" stroke-width="2.6" stroke-linecap="round"/></g>
<ellipse cx="53" cy="99" rx="6" ry="7.5" fill="{F}" {S()}/>
<g class="fox-coin"><g class="fox-spin"><circle cx="80" cy="84" r="8.5" fill="#ffe59a" {S(3)}/><text x="80" y="87.6" text-anchor="middle" class="bd-baht" style="font-size:10px">฿</text></g></g>
<ellipse cx="80" cy="98" rx="6.5" ry="7" fill="{F}" {S()}/>'''
cast["fox"] = wrap("fox", fox, "จิ้งจอกฝ่ายยืม-คืน")
rule(".fox-tail", "transform-origin: 0% 100%; animation: bd-sway 2.2s ease-in-out infinite alternate")
rule(".fox-brow", "animation: fox-brow 3.2s ease-in-out infinite")
rule(".fox-coin", "animation: fox-coin 1.6s cubic-bezier(.3,.6,.5,1) infinite alternate")
rule(".fox-spin", "animation: fox-spin .8s linear infinite")
kf("fox-brow", [(0, "transform: none"), (60, "transform: none"), (70, "transform: translateY(-3px) rotate(-8deg)"), (88, "transform: translateY(-3px) rotate(-8deg)"), (100, "transform: none")])
kf("fox-coin", [(0, "transform: translateY(2px)"), (100, "transform: translateY(-30px)")])
kf("fox-spin", [(0, "transform: scaleX(1)"), (50, "transform: scaleX(.12)"), (100, "transform: scaleX(1)")])

# ───────── 8) เต่าผู้ดูแลปฏิทิน ─────────
G = "#bfe6b4"; SHL = "#86c59b"
turtle = f'''{shadow(34)}
<path d="M24 106 C20 68 40 46 60 46 C80 46 100 68 96 106 Z" fill="{SHL}" {S()}/>
<path d="M60 46 V60 M38 62 L50 70 M82 62 L70 70 M26 88 L40 88 M94 88 L80 88" stroke="#6aa983" stroke-width="3" stroke-linecap="round"/>
<ellipse cx="30" cy="108" rx="8" ry="5" fill="{G}" {S(3.4)}/><ellipse cx="90" cy="108" rx="8" ry="5" fill="{G}" {S(3.4)}/>
<g class="tur-head"><ellipse cx="60" cy="38" rx="19" ry="17" fill="{G}" {S()}/>{eyes(52, 68, 37, 3.4)}{blush(46, 74, 44)}<path d="M55 45 q5 4 10 0" fill="none" {S(2.4)}/></g>
<g class="bd-breathe"><rect x="38" y="66" width="44" height="42" rx="5" fill="#fff" {S(3.8)}/><path d="M38 71 a5 5 0 0 1 5 -5 h34 a5 5 0 0 1 5 5 v8 h-44 Z" fill="#ff8fa3" {S(3.8)}/>
<path d="M48 62 v8 M72 62 v8" {S(3.4)}/>
<text class="tur-n tur-n2" x="60" y="101" text-anchor="middle">25</text>
<g class="tur-page"><rect x="40" y="80" width="40" height="26" rx="2" fill="#fff"/><text class="tur-n" x="60" y="101" text-anchor="middle">24</text></g></g>
<ellipse cx="36" cy="88" rx="6" ry="7.5" fill="{G}" {S()}/><ellipse cx="84" cy="88" rx="6" ry="7.5" fill="{G}" {S()}/>
<g transform="translate(92 54)"><circle r="10" fill="#fff" {S(3)}/><path class="tur-hand" d="M0 0 V-6" {S(2.4)}/><path d="M0 0 H4" {S(2.4)}/></g>'''
cast["turtle"] = wrap("turtle", turtle, "เต่าผู้ดูแลปฏิทิน")
rule(".tur-n", "font: 700 20px var(--hand, sans-serif); fill: #3b3355")
rule(".tur-head", "transform-origin: 50% 100%; animation: tur-head 5s ease-in-out infinite")
rule(".tur-page", "transform-origin: 50% 0%; animation: tur-page 5s ease-in-out infinite")
rule(".tur-hand", "transform-origin: 50% 100%; animation: cat-swirl 5s linear infinite")
kf("tur-head", [(0, "transform: translateY(0)"), (30, "transform: translateY(3px) rotate(-4deg)"), (60, "transform: translateY(0) rotate(3deg)"), (100, "transform: translateY(0)")])
kf("tur-page", [(0, "transform: none; opacity: 1"), (55, "transform: none; opacity: 1"), (72, "transform: scaleY(.08) skewX(-14deg); opacity: 1"), (74, "transform: scaleY(.08) skewX(-14deg); opacity: 0"), (97, "transform: none; opacity: 0"), (100, "transform: none; opacity: 1")])

# ───────── 9) แรคคูนช่างภาพ (สแกนใบเสร็จ) ─────────
F = "#c3bfd3"; D = "#5a4f78"
raccoon = f'''{shadow(31)}
<g class="rac-tail"><path d="M38 108 C14 108 8 84 18 68 C26 72 30 86 44 96 Z" fill="{F}" {S()}/><path d="M13 82 q8 -1 14 4 M17 72 q7 1 11 6 M19 96 q7 -3 14 -1" fill="none" stroke="{D}" stroke-width="5" stroke-linecap="round"/></g>
<g class="bd-breathe"><path d="M36 111 C30 92 38 74 60 74 C82 74 90 92 84 111 Z" fill="{F}" {S()}/></g>
<g class="bd-head"><path d="M36 38 C32 24 38 16 48 20 L54 32 Z" fill="{F}" {S()}/><path d="M84 38 C88 24 82 16 72 20 L66 32 Z" fill="{F}" {S()}/>
<path d="M39 30 C38 25 41 22 45 24 L47 30 Z" fill="{D}"/><path d="M81 30 C82 25 79 22 75 24 L73 30 Z" fill="{D}"/>
<ellipse cx="60" cy="50" rx="30" ry="25" fill="{F}" {S()}/>
<path d="M31 50 C36 40 52 42 58 52 C52 62 38 62 31 50 Z" fill="{D}"/><path d="M89 50 C84 40 68 42 62 52 C68 62 82 62 89 50 Z" fill="{D}"/>
<ellipse cx="60" cy="63" rx="12" ry="9" fill="#fff6ea"/>
<ellipse cx="60" cy="50" rx="30" ry="25" fill="none" {S()}/>
<g class="bd-blink"><circle cx="46" cy="51.5" r="4.6" fill="#fff"/><circle cx="74" cy="51.5" r="4.6" fill="#fff"/><circle cx="46.6" cy="52" r="2.9" fill="{I}"/><circle cx="73.4" cy="52" r="2.9" fill="{I}"/></g>
<ellipse cx="60" cy="60" rx="3.6" ry="2.6" fill="{I}"/><path d="M60 62.6 q-3.5 4 -7 1.4 M60 62.6 q3.5 4 7 1.4" fill="none" {S(2.2)}/></g>
<g class="rac-paper"><path d="M49 100 h22 v17 l-3.7 -3 l-3.7 3 l-3.6 -3 l-3.7 3 l-3.7 -3 l-3.6 3 Z" fill="#fff" {S(3)}/><path d="M53 105 h14 M53 110 h9" stroke="#b5dcf7" stroke-width="2.4" stroke-linecap="round"/></g>
<g class="rac-cam"><rect x="38" y="80" width="44" height="26" rx="6" fill="#ffe59a" {S(3.8)}/><rect x="45" y="75" width="13" height="7" rx="2.5" fill="#ffc2d1" {S(3)}/>
<circle cx="60" cy="93" r="9" fill="#fff" {S(3.4)}/><circle cx="60" cy="93" r="4.6" fill="#8fd3f4" {S(2.4)}/><circle cx="61.6" cy="91.4" r="1.4" fill="#fff"/><circle cx="75" cy="86" r="2" fill="#ff8fa3"/></g>
<ellipse cx="35" cy="95" rx="6" ry="8" fill="{F}" {S()}/><ellipse cx="85" cy="95" rx="6" ry="8" fill="{F}" {S()}/>
<g transform="translate(86 72) scale(2)"><path class="rac-flash" d="{STAR}" fill="#fff" {S(1.4)}/></g>'''
cast["raccoon"] = wrap("raccoon", raccoon, "แรคคูนช่างภาพ")
rule(".rac-tail", "transform-origin: 100% 100%; animation: bd-sway 2.4s ease-in-out infinite alternate")
rule(".rac-cam", "animation: rac-cam 4s ease-in-out infinite")
rule(".rac-flash", "animation: rac-flash 4s ease-out infinite")
rule(".rac-paper", "transform-origin: 50% 0%; animation: rac-paper 4s ease-in-out infinite")
kf("rac-cam", [(0, "transform: none"), (16, "transform: none"), (20, "transform: translateY(1.5px) scale(.97)"), (24, "transform: none"), (100, "transform: none")])
kf("rac-flash", [(0, "transform: scale(0); opacity: 0"), (19, "transform: scale(0); opacity: 0"), (23, "transform: scale(1.5) rotate(20deg); opacity: 1"), (32, "transform: scale(.4) rotate(60deg); opacity: 0"), (100, "transform: scale(0); opacity: 0")])
kf("rac-paper", [(0, "transform: translateY(-16px) scaleY(.1); opacity: 0"), (30, "transform: translateY(-16px) scaleY(.1); opacity: 0"), (34, "transform: translateY(-12px) scaleY(.3); opacity: 1"), (58, "transform: none; opacity: 1"), (84, "transform: none; opacity: 1"), (94, "transform: translateY(6px); opacity: 0"), (100, "transform: translateY(-16px) scaleY(.1); opacity: 0")])

# ตำแหน่งเสียบสกิน: {BACK} หลังสุด, {HEAD} ในกลุ่มหัว (ขยับตามหัว), {FRONT} หน้าสุด — Rust แทนที่ใน skin.rs
HEADCLS = {"cat":"bd-head","fox":"bd-head","rabbit":"bd-head","raccoon":"bd-head","shiba":"bd-head","squirrel":"bd-head","sloth":"slo-head","turtle":"tur-head","owl":"owl-all"}
import re as _re
def _close_of(s, start):
    depth = 0
    for m in _re.finditer(r'<g\b[^>]*>|</g>', s[start:]):
        if m.group(0).startswith('</'):
            depth -= 1
            if depth == 0: return start + m.start()
        else: depth += 1
def skin_slots(who, svg):
    i = svg.index(f'<g class="{HEADCLS[who]}"'); j = _close_of(svg, i)
    svg = svg[:j] + '{HEAD}' + svg[j:]
    k = svg.index('>') + 1
    return (svg[:k] + '{BACK}' + svg[k:]).replace('</svg>', '{FRONT}</svg>')

if __name__ == "__main__":
    import os, xml.dom.minidom
    out, cssfile = sys.argv[1], sys.argv[2]
    os.makedirs(out, exist_ok=True)
    for who, svg in cast.items():
        xml.dom.minidom.parseString(svg)
        open(os.path.join(out, who + ".svg"), "w").write(skin_slots(who, svg.replace("\n", "")))
    open(cssfile, "w").write("\n".join(css) + "\n")
    print(len(cast), "characters;", sum(len(s) for s in cast.values()), "bytes svg;", len("\n".join(css)), "bytes css")
