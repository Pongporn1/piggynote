# สร้าง SVG + CSS ของแอนิเมชันน้องหมู (วนรอบละ 10 วินาที)
# NOTE: SVG ใน frontend/src/mascot.rs ต้องมีช่อง {BACK}, {HEAD}, และ {FRONT} ครบทั้ง 3 จุด
# สำหรับ piggy_frontend::skin::dress และ skin::tests::every_skin_fits_every_member
INK="#3b3355"; PINK="#ffc2d1"; DPINK="#f5a6bd"; SNOUT="#ffb1c5"; BLUSH="#ff8fae"; GOLD="#ffe59a"
B=[18,36,54]      # จังหวะ "งับ" ขนม 3 ชิ้น (% ของรอบ)
C=[72,80,88]      # จังหวะเหรียญลงกระปุก 3 เหรียญ

def food(i, inner): return f'<g class="mz-food mz-food{i}" transform="translate(226 104)"><g class="mz-fd{i}">{inner}</g></g>'
donut = (f'<circle r="10" fill="none" stroke="#e8b678" stroke-width="11"/>'
         f'<path d="M-13 -3 A13.5 13.5 0 0 1 13 -3 q-2 6 -6 3 q-3 5 -7 1 q-4 4 -7 -1 q-4 2 -6 -3 Z" fill="#ff9fc0"/>'
         f'<circle r="15.5" fill="none" stroke="{INK}" stroke-width="3.5"/><circle r="4.5" fill="none" stroke="{INK}" stroke-width="3"/>'
         f'<path d="M-8 -9 l3 -2 M2 -11 l3 2 M9 -6 l2 -3" stroke="#fff" stroke-width="2.4" stroke-linecap="round"/>'
         f'<path d="M-3 -9 l2 2 M7 -10 l-2 2" stroke="#7fd1ae" stroke-width="2.4" stroke-linecap="round"/>')
boba = (f'<path d="M4 -14 L10 -31" stroke="{INK}" stroke-width="7" stroke-linecap="round"/><path d="M4 -14 L10 -31" stroke="#8fd3f4" stroke-width="3.2" stroke-linecap="round"/>'
        f'<path d="M-12 -12 L12 -12 L8.5 17 Q0 20 -8.5 17 Z" fill="#f6dcba" stroke="{INK}" stroke-width="3.5" stroke-linejoin="round"/>'
        f'<path d="M-11 -3 L11 -3 L8.5 17 Q0 20 -8.5 17 Z" fill="#d9a877"/>'
        f'<path d="M-12 -12 L12 -12 L8.5 17 Q0 20 -8.5 17 Z" fill="none" stroke="{INK}" stroke-width="3.5" stroke-linejoin="round"/>'
        f'<rect x="-14.5" y="-16" width="29" height="6" rx="3" fill="#fff" stroke="{INK}" stroke-width="3"/>'
        f'<circle cx="-4" cy="11" r="2.6" fill="{INK}"/><circle cx="3" cy="13" r="2.6" fill="{INK}"/><circle cx="0" cy="6" r="2.6" fill="{INK}"/><circle cx="6" cy="7" r="2.3" fill="{INK}"/>')
cake = (f'<path d="M-16 12 L-16 -2 L14 -12 L16 12 Z" fill="#fff3d6" stroke="{INK}" stroke-width="3.5" stroke-linejoin="round"/>'
        f'<path d="M-16 4 L16 2" stroke="#ff9fc0" stroke-width="4"/>'
        f'<path d="M-16 -2 L14 -12 q3 4 -2 6 q-4 5 -9 1 q-5 6 -10 1 q-5 4 -9 -1 Z" fill="#ff9fc0" stroke="{INK}" stroke-width="3" stroke-linejoin="round"/>'
        f'<circle cx="0" cy="-13" r="5" fill="#ff5f7e" stroke="{INK}" stroke-width="3"/><path d="M1 -17 q3 -5 7 -4" fill="none" stroke="{INK}" stroke-width="2.4" stroke-linecap="round"/>')
star='M0 -8 L2.2 -2.2 L8 0 L2.2 2.2 L0 8 L-2.2 2.2 L-8 0 L-2.2 -2.2 Z'
heart='M0 5 C-9 -2 -5 -9 0 -4 C5 -9 9 -2 0 5 Z'
def coin(i): return (f'<g class="mz-coin mz-coin{i}" transform="translate(104 72)"><g class="mz-cn{i}"><circle r="11.5" fill="{GOLD}" stroke="{INK}" stroke-width="3.5"/>'
                     f'<circle r="7.5" fill="none" stroke="#e9c75a" stroke-width="2"/><text y="4.6" text-anchor="middle" class="mz-baht">฿</text></g></g>')
crumbs=''.join(f'<circle class="mz-cr mz-cr{b}{k}" cx="176" cy="150" r="{r}" fill="{col}"/>' for b in range(3) for k,(r,col) in enumerate([(2.6,"#e8b678"),(2,"#ff9fc0"),(2.3,"#d9a877")]))
svg=f'''<svg class="mascot" viewBox="0 0 260 214" role="img" aria-label="{{ALT}}">
<ellipse class="mz-shadow" cx="124" cy="198" rx="64" ry="7.5" fill="{INK}" opacity=".13"/>
<g class="mz-hop"><g class="mz-fat"><g class="mz-breathe">
 <rect x="100" y="166" width="16" height="27" rx="7" fill="{DPINK}" stroke="{INK}" stroke-width="4"/>
 <rect x="156" y="166" width="16" height="27" rx="7" fill="{DPINK}" stroke="{INK}" stroke-width="4"/>
 <path class="mz-tail" d="M65 128 c-13 -1 -18 -12 -10 -18 c8 -5 13 5 6 9" fill="none" stroke="{INK}" stroke-width="4.2" stroke-linecap="round"/>
 <path d="M152 88 C153 70 163 61 174 63 C177 76 171 88 161 94 Z" fill="{DPINK}" stroke="{INK}" stroke-width="4" stroke-linejoin="round"/>
 <rect x="80" y="168" width="17" height="27" rx="7" fill="{PINK}" stroke="{INK}" stroke-width="4"/>
 <rect x="136" y="168" width="17" height="27" rx="7" fill="{PINK}" stroke="{INK}" stroke-width="4"/>
 <path d="M62 133 C59 99 91 82 124 82 C161 82 187 101 187 135 C187 167 159 183 122 183 C87 183 64 165 62 133 Z" fill="{PINK}" stroke="{INK}" stroke-width="4.2" stroke-linejoin="round"/>
 <path d="M80 150 q13 19 38 21" fill="none" stroke="#ffdbe5" stroke-width="6" stroke-linecap="round" opacity=".95"/>
 <path d="M96 100 q11 -8 26 -8" fill="none" stroke="#fff" stroke-width="5" stroke-linecap="round" opacity=".75"/>
 <path d="M92 97 L117 91" stroke="{INK}" stroke-width="5.5" stroke-linecap="round"/>
 <path class="mz-ear" d="M127 90 C124 68 135 55 152 55 C157 70 153 85 142 94 Z" fill="#ff9db8" stroke="{INK}" stroke-width="4" stroke-linejoin="round"/>
 <ellipse cx="146" cy="140" rx="9.5" ry="5.5" fill="{BLUSH}" opacity=".55"/>
 <g class="mz-eye"><g class="mz-blink"><circle cx="156" cy="121" r="5.2" fill="{INK}"/><circle cx="157.8" cy="119" r="1.7" fill="#fff"/></g></g>
 <path class="mz-eye-happy" d="M148 123 q8 -10 16 0" fill="none" stroke="{INK}" stroke-width="4.2" stroke-linecap="round"/>
 <path class="mz-mouth" d="M165 151 q9 7 18 1" fill="none" stroke="{INK}" stroke-width="3.6" stroke-linecap="round"/>
 <g class="mz-mouth-open"><ellipse cx="175" cy="153" rx="9" ry="8" fill="#8a3f58" stroke="{INK}" stroke-width="3.6"/><ellipse cx="176" cy="157.5" rx="4.6" ry="2.8" fill="{BLUSH}"/></g>
 <g class="mz-snout"><ellipse cx="187" cy="134" rx="15.5" ry="13" fill="{SNOUT}" stroke="{INK}" stroke-width="4"/>
  <ellipse cx="182.5" cy="133" rx="2.1" ry="3.4" fill="{INK}"/><ellipse cx="191.5" cy="133" rx="2.1" ry="3.4" fill="{INK}"/></g>
</g></g></g>
{crumbs}
{food(1,donut)}{food(2,boba)}{food(3,cake)}
{coin(1)}{coin(2)}{coin(3)}
<g transform="translate(80 74)"><path class="mz-spark mz-spark1" d="{star}" fill="{GOLD}" stroke="{INK}" stroke-width="2.4" stroke-linejoin="round"/></g>
<g transform="translate(128 66) scale(.8)"><path class="mz-spark mz-spark2" d="{star}" fill="#fff" stroke="{INK}" stroke-width="2.6" stroke-linejoin="round"/></g>
<g transform="translate(104 50) scale(.65)"><path class="mz-spark mz-spark3" d="{star}" fill="{GOLD}" stroke="{INK}" stroke-width="3" stroke-linejoin="round"/></g>
<g transform="translate(48 96) scale(1.5)"><path class="mz-heart mz-heart1" d="{heart}" fill="{BLUSH}" stroke="{INK}" stroke-width="2" stroke-linejoin="round"/></g>
<g transform="translate(214 78) scale(1.2)"><path class="mz-heart mz-heart2" d="{heart}" fill="{BLUSH}" stroke="{INK}" stroke-width="2.3" stroke-linejoin="round"/></g>
<text class="mz-txt mz-nom mz-nom1" x="212" y="176">{{NOM}}</text><text class="mz-txt mz-nom mz-nom2" x="212" y="176">{{NOM}}</text><text class="mz-txt mz-nom mz-nom3" x="212" y="176">{{NOM}}</text>
<text class="mz-txt mz-full" x="214" y="62">{{FULL}}</text>
<text class="mz-txt mz-plus mz-plus1" x="58" y="78">+฿</text><text class="mz-txt mz-plus mz-plus2" x="58" y="78">+฿</text><text class="mz-txt mz-plus mz-plus3" x="58" y="78">+฿</text>
</svg>'''
open('mascot.svg','w').write(svg)

css=[]
def kf(name, frames):
    ps=[p for p,_ in frames]; assert ps==sorted(ps) and ps[0]>=0 and ps[-1]<=100, (name, ps)
    css.append("@keyframes %s { %s }" % (name, " ".join("%s%% { %s }" % (("%.2f"%p).rstrip('0').rstrip('.'), v) for p,v in frames)))
T="var(--mz-t, 10s)"
css.append(f'''.mascot {{ width: min(260px, 70vw); height: auto; display: block; overflow: visible; margin: 0 auto -6px; }}
.mascot * {{ transform-box: fill-box; transform-origin: 50% 50%; }}
.mz-txt {{ font-family: var(--hand); font-size: 19px; fill: var(--ink); text-anchor: middle; paint-order: stroke; stroke: var(--paper); stroke-width: 5px; stroke-linejoin: round; }}
.mz-baht {{ font: 700 13px var(--body, sans-serif); fill: #3b3355; }}
.mz-plus {{ fill: #c98a00; font-size: 21px; }}
.mz-food > g, .mz-coin > g, .mz-cr, .mz-spark, .mz-heart, .mz-nom, .mz-full, .mz-plus, .mz-eye-happy, .mz-mouth-open {{ opacity: 0; }}
.mz-hop {{ transform-origin: 50% 100%; animation: mz-hop {T} ease-in-out infinite; }}
.mz-shadow {{ animation: mz-shadow {T} ease-in-out infinite; }}
.mz-fat {{ transform-origin: 45% 100%; animation: mz-fat {T} cubic-bezier(.34,1.56,.64,1) infinite; }}
.mz-breathe {{ transform-origin: 50% 100%; animation: mz-breathe 2.6s ease-in-out infinite alternate; }}
.mz-tail {{ transform-origin: 100% 100%; animation: mz-tail .5s ease-in-out infinite alternate; }}
.mz-ear {{ transform-origin: 40% 100%; animation: mz-ear {T} ease-in-out infinite; }}
.mz-blink {{ animation: mz-blink {T} ease-in-out infinite; }}
.mz-eye {{ animation: mz-eye {T} steps(1, end) infinite; }}
.mz-eye-happy {{ animation: mz-eye-happy {T} steps(1, end) infinite; }}
.mz-mouth {{ animation: mz-mouth {T} steps(1, end) infinite; }}
.mz-mouth-open {{ animation: mz-mouth-open {T} steps(1, end) infinite; }}
.mz-snout {{ animation: mz-snout {T} ease-in-out infinite; }}
.mz-full {{ animation: mz-full {T} ease-out infinite; }}
.mz-heart1 {{ animation: mz-heart {T} ease-out infinite; }}
.mz-heart2 {{ animation: mz-heart {T} ease-out .25s infinite; }}''')
kf("mz-breathe",[(0,"transform: scale(1, 1)"),(100,"transform: scale(1.012, 1.022)")])
kf("mz-tail",[(0,"transform: rotate(-14deg)"),(100,"transform: rotate(16deg)")])
kf("mz-ear",[(0,"transform: none"),(6,"transform: none"),(7.5,"transform: rotate(-12deg)"),(9,"transform: rotate(3deg)"),(10.5,"transform: none"),(63,"transform: none"),(64.5,"transform: rotate(-12deg)"),(66,"transform: none"),(100,"transform: none")])
kf("mz-blink",[(0,"transform: none"),(3.2,"transform: none"),(4,"transform: scaleY(.1)"),(4.8,"transform: none"),(26,"transform: none"),(26.8,"transform: scaleY(.1)"),(27.6,"transform: none"),(44,"transform: none"),(44.8,"transform: scaleY(.1)"),(45.6,"transform: none"),(100,"transform: none")])
kf("mz-eye",[(0,"opacity: 1"),(55,"opacity: 0"),(66,"opacity: 1"),(89.5,"opacity: 0"),(97.5,"opacity: 1"),(100,"opacity: 1")])
kf("mz-eye-happy",[(0,"opacity: 0"),(55,"opacity: 1"),(66,"opacity: 0"),(89.5,"opacity: 1"),(97.5,"opacity: 0"),(100,"opacity: 0")])
mo=[(0,0)]; sn=[(0,"transform: none")]
for b in B:
    mo+=[(b-4.5,1),(b,0),(b+1.6,1),(b+3.2,0),(b+4.8,1),(b+6.4,0)]
    sn+=[(b-4.5,"transform: translateY(-2px)"),(b,"transform: translateY(1.5px)"),(b+1.6,"transform: translateY(-1.5px)"),(b+3.2,"transform: translateY(1.5px)"),(b+4.8,"transform: translateY(-1.5px)"),(b+6.4,"transform: none")]
kf("mz-mouth-open",[(p,f"opacity: {v}") for p,v in mo]+[(100,"opacity: 0")])
kf("mz-mouth",[(p,f"opacity: {1-v}") for p,v in mo]+[(100,"opacity: 1")])
kf("mz-snout",sn+[(100,"transform: none")])
# อ้วนขึ้นทีละขั้นเมื่อกิน แล้วค่อยๆ กลับตอนกระโดดดีใจ
L=[(1,1),(1.07,1.03),(1.14,1.06),(1.22,1.09)]
fat=[(0,"transform: scale(1, 1)")]
for i,b in enumerate(B):
    fat+=[(b,"transform: scale(%s, %s)"%L[i]),(b+3,"transform: scale(%s, %s)"%L[i+1])]
fat+=[(88,"transform: scale(%s, %s)"%L[3]),(96,"transform: scale(1, 1)"),(100,"transform: scale(1, 1)")]
kf("mz-fat",fat)
hop=[(0,"transform: none")]
for b in B: hop+=[(b-4.5,"transform: none"),(b-0.6,"transform: translateX(6px) rotate(4deg)"),(b+1.2,"transform: translateX(0) rotate(-1deg) scale(1.02, .98)"),(b+3,"transform: none")]
for c in C: hop+=[(c-0.4,"transform: none"),(c+0.6,"transform: scale(1.05, .93)"),(c+2.2,"transform: none")]
hop+=[(89.3,"transform: scale(1.06, .9)"),(91,"transform: translateY(-22px) scale(.97, 1.04)"),(92.8,"transform: scale(1.06, .92)"),(94.6,"transform: translateY(-13px) scale(.98, 1.03)"),(96.4,"transform: scale(1.03, .96)"),(97.6,"transform: none"),(100,"transform: none")]
hop.sort(key=lambda x:x[0]); kf("mz-hop",hop)
kf("mz-shadow",[(0,"transform: scaleX(1); opacity: .13"),(18,"transform: scaleX(1); opacity: .13"),(57,"transform: scaleX(1.16); opacity: .13"),(89.3,"transform: scaleX(1.18); opacity: .13"),(91,"transform: scaleX(.78); opacity: .08"),(92.8,"transform: scaleX(1.1); opacity: .13"),(94.6,"transform: scaleX(.86); opacity: .09"),(96.4,"transform: scaleX(1); opacity: .13"),(100,"transform: scaleX(1); opacity: .13")])
vec=[(34,-22),(40,6),(24,22)]
for i,b in enumerate(B):
    n=i+1
    kf(f"mz-food{n}",[(0,"opacity: 0; transform: translate(26px, -22px) scale(.2) rotate(-40deg)"),(b-10,"opacity: 0; transform: translate(26px, -22px) scale(.2) rotate(-40deg)"),(b-8.2,"opacity: 1; transform: scale(1.15) rotate(10deg)"),(b-7.2,"opacity: 1; transform: scale(1) rotate(0deg)"),(b-5.6,"opacity: 1; transform: translateY(-6px) rotate(-7deg)"),(b-4.2,"opacity: 1; transform: translateY(0) rotate(5deg); animation-timing-function: cubic-bezier(.5,0,.9,.6)"),(b-0.4,"opacity: 1; transform: translate(-48px, 44px) scale(.5) rotate(-28deg)"),(b,"opacity: 0; transform: translate(-52px, 48px) scale(.15) rotate(-30deg)"),(100,"opacity: 0; transform: translate(-52px, 48px) scale(.15)")])
    css.append(f".mz-fd{n} {{ animation: mz-food{n} {T} ease-in-out infinite; }}")
    for k,(dx,dy) in enumerate(vec):
        kf(f"mz-cr{i}{k}",[(0,"opacity: 0; transform: none"),(b-0.1,"opacity: 0; transform: none"),(b,"opacity: 1; transform: none"),(b+2.5,f"opacity: 1; transform: translate({dx*0.7:.0f}px, {dy*0.7-8:.0f}px)"),(b+5.5,f"opacity: 0; transform: translate({dx}px, {dy+14}px)"),(100,"opacity: 0; transform: none")])
        css.append(f".mz-cr{i}{k} {{ animation: mz-cr{i}{k} {T} ease-out infinite; }}")
    kf(f"mz-nom{n}",[(0,"opacity: 0; transform: scale(.3) rotate(-10deg)"),(b-0.2,"opacity: 0; transform: scale(.3) rotate(-10deg)"),(b+1.2,"opacity: 1; transform: scale(1.25) rotate(8deg)"),(b+2.4,"opacity: 1; transform: scale(1) rotate(4deg)"),(b+5.5,"opacity: 1; transform: translateY(-4px) rotate(6deg)"),(b+7.5,"opacity: 0; transform: translateY(-12px) rotate(8deg)"),(100,"opacity: 0; transform: scale(.3)")])
    css.append(f".mz-nom{n} {{ animation: mz-nom{n} {T} ease-out infinite; }}")
kf("mz-full",[(0,"opacity: 0; transform: translateY(6px) scale(.6)"),(56,"opacity: 0; transform: translateY(6px) scale(.6)"),(58,"opacity: 1; transform: scale(1.1)"),(59.2,"opacity: 1; transform: scale(1)"),(64,"opacity: 1; transform: translateY(-6px)"),(66.5,"opacity: 0; transform: translateY(-14px)"),(100,"opacity: 0; transform: translateY(6px) scale(.6)")])
sp=[(0,"opacity: 0; transform: scale(0) rotate(0deg)")]
for i,c in enumerate(C):
    n=i+1
    kf(f"mz-coin{n}",[(0,"opacity: 0; transform: translateY(-96px) rotate(-50deg)"),(c-7,"opacity: 0; transform: translateY(-96px) rotate(-50deg)"),(c-6.4,"opacity: 1; transform: translateY(-92px) rotate(-45deg); animation-timing-function: cubic-bezier(.55,0,.9,.55)"),(c-1,"opacity: 1; transform: translateY(0) rotate(0deg)"),(c,"opacity: 0; transform: translateY(17px) scale(.9, .12)"),(100,"opacity: 0; transform: translateY(17px) scale(.9, .12)")])
    css.append(f".mz-cn{n} {{ animation: mz-coin{n} {T} linear infinite; }}")
    kf(f"mz-plus{n}",[(0,"opacity: 0; transform: translateY(8px) scale(.5)"),(c-0.2,"opacity: 0; transform: translateY(8px) scale(.5)"),(c+1.2,"opacity: 1; transform: scale(1.2)"),(c+2.2,"opacity: 1; transform: scale(1)"),(c+4.5,"opacity: 1; transform: translateY(-14px)"),(c+6.5,"opacity: 0; transform: translateY(-26px)"),(100,"opacity: 0; transform: translateY(8px) scale(.5)")])
    css.append(f".mz-plus{n} {{ animation: mz-plus{n} {T} ease-out infinite; }}")
    sp+=[(c-0.3,"opacity: 0; transform: scale(0) rotate(0deg)"),(c+1,"opacity: 1; transform: scale(1.25) rotate(40deg)")]+([(c+3.6,"opacity: 0; transform: scale(.2) rotate(90deg)")] if c<88 else [])
sp+=[(91.5,"opacity: 1; transform: scale(1.3) rotate(45deg)"),(94,"opacity: 1; transform: scale(.8) rotate(100deg)"),(97.5,"opacity: 0; transform: scale(.1) rotate(160deg)"),(100,"opacity: 0; transform: scale(0)")]
kf("mz-spark",sp)
css.append(f".mz-spark1 {{ animation: mz-spark {T} ease-out infinite; }} .mz-spark2 {{ animation: mz-spark {T} ease-out .12s infinite; }} .mz-spark3 {{ animation: mz-spark {T} ease-out .22s infinite; }}")
kf("mz-heart",[(0,"opacity: 0; transform: scale(0)"),(89.6,"opacity: 0; transform: scale(0)"),(91.4,"opacity: 1; transform: scale(1.3) translateY(-4px)"),(92.6,"opacity: 1; transform: scale(1) translateY(-6px)"),(96,"opacity: 1; transform: translateY(-16px)"),(98.5,"opacity: 0; transform: translateY(-24px) scale(.7)"),(100,"opacity: 0; transform: scale(0)")])
open('mascot.css','w').write("\n".join(css)+"\n")
