
// ── The story. Times in seconds; the loop is LOOP long.
const S = "img/";
const LOOP = 39, HOLD = 3.5;               // the story waits 3.5 s, so the title is read first
const ACTS = [{ at: 0, word: "runs" }, { at: 14.6, word: "connects" }, { at: 25.0, word: "reshapes" }];
// Who has the focus from each time on: "term" (your agent) or "app" (factum).
const FOCUS = [[0, "term"], [7.2, "app"], [14.6, "term"], [21.2, "app"], [25.0, "term"], [30.8, "app"]];
// What you type in the agent's box: [start, end of typing, the text]; Enter right after.
const TYPING = [[0.6, 3.0, "invoice Fjord for October's hours"], [14.9, 16.1, "send it to Fjord"],
                [25.3, 27.0, "make factum show me a dashboard"]];
// The conversation: each line appears at `at`, goes grey at `old`, leaves at `gone`.
const L = (at, html, old, gone = LOOP) => ({ at, html, old, gone });
const LOG = [
  L(3.2, `<div class="u">invoice Fjord for October's hours</div>`, 7.2, 14.6),
  L(3.8, `<div class="t">Bash<i>(factum client list --json)</i></div>`, 7.2, 14.6),
  L(4.3, `<div class="o">Fjord Labs AB · SE · reverse charge</div>`, 7.2, 14.6),
  L(5.0, `<div class="t">Bash<i>(factum time list --unbilled --json)</i></div>`, 7.2, 14.6),
  L(5.5, `<div class="o">6 entries in October · 14.5 h</div>`, 7.2, 14.6),
  L(6.4, `<div class="t">Bash<i>(factum invoice new --client fjord)</i></div>`, 7.2, 14.6),
  L(6.8, `<div class="o">Draft D-53</div>`, 7.2, 14.6),
  L(8.8, `<div class="t">Bash<i>(factum invoice add-line D-53 --quantity 14.5 --unit HUR --price 110)</i></div>`, 8.8, 14.6),
  L(10.6, `<div class="t">Bash<i>(factum invoice issue D-53)</i></div>`, 10.6, 14.6),
  L(10.9, `<div class="o">2026-048 · issued</div>`, 10.9, 14.6),
  L(11.4, `<div class="s">Invoice 2026-048 issued to Fjord Labs AB: 1,595.00 EUR.</div>`, 11.4, 21.2),
  L(16.2, `<div class="u">send it to Fjord</div>`, 21.2, 25.0),
  L(16.8, `<div class="t">Bash<i>(factum invoice pdf 2026-048)</i></div>`, 21.2, 25.0),
  L(17.1, `<div class="o">2026-048.pdf</div>`, 21.2, 25.0),
  L(17.6, `<div class="t">Email<i>(ap@fjordlabs.example)</i></div>`, 21.2, 25.0),
  L(17.9, `<div class="mail"><b>Invoice 2026-048 from Studio Lumen</b><br>Hi Fjord team, attached is the invoice for October's work on the Payments API…<br>📎 2026-048.pdf</div>`, 21.2, 25.0),
  L(19.4, `<div class="t">Bash<i>(factum invoice mark-sent 2026-048)</i></div>`, 21.2, 25.0),
  L(19.8, `<div class="s">Sent from your email and noted in factum.</div>`, 21.2, 30.8),
  L(27.1, `<div class="u">make factum show me a dashboard</div>`, 30.8),
  L(27.6, `<div class="t">Read<i>(~/code/factum/crates/app/qml/QuarterView.qml)</i></div>`, 30.8),
  L(28.2, `<div class="t">Write<i>(~/code/factum/crates/app/qml/DashboardView.qml)</i></div>`, 30.8),
  L(28.5, `<div class="o"><span class="add">+ 62 lines: this quarter, who owes you, by month</span></div>`, 30.8),
  L(29.0, `<div class="t">Update<i>(~/code/factum/crates/app/qml/Sidebar.qml)</i></div>`, 30.8),
  L(29.3, `<div class="o"><span class="add">+ ["dashboard", "Dashboard", "", "9"]</span></div>`, 30.8),
  L(29.8, `<div class="t">Bash<i>(factum-app --qml-dir ~/code/factum/crates/app/qml)</i></div>`, 30.8),
  L(30.3, `<div class="s">Done: Dashboard is in the sidebar, on key 9.</div>`, 30.8),
];
// What factum shows: [from, image, full window?]. A new one fades in over 0.35 s.
const APP = [[0, "1-list", true], [7.2, "f-draft-empty"], [9.0, "f-draft-line"], [10.9, "f-issued"],
             [21.2, "f-sent"], [25.0, "1-list", "fit"], [30.8, "7-sidebar", "fit"], [33.8, "7-dashboard", "fit"]];
// Our notes: [from, to, text, x, y, target x, target y] in desk pixels. One at a time, ≥ 3 s each.
const NOTES = [
  [0.8, 3.2, "you ask your agent", 250, 360, 200, 468],
  [3.9, 6.9, "your agent reads factum", 230, 150, 150, 372],
  [7.5, 10.4, "the invoice fills in, live", 760, 330, 680, 220],
  [11.1, 14.4, "issued: 2026-048", 760, 330, 690, 198],
  [18.1, 21.0, "from your own email", 300, 150, 200, 300],
  [21.5, 24.7, "factum marks it as sent", 800, 470, 740, 404],
  [28.0, 30.7, "your agent changes factum's own code", 200, 130, 160, 360],
  [31.0, 33.6, "a new section, right there", 760, 300, 640, 226],
  [34.1, 37.6, "your dashboard, made by your agent", 700, 440, 760, 200],
];

// ── Drawing
const $ = id => document.getElementById(id);
const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
const ease = x => 1 - Math.pow(1 - clamp(x), 3);
const last = (list, t) => list.reduce((a, e) => e[0] <= t ? e : a, list[0]);
const wordW = {};
function measure(word) { const m = document.createElement("span"); m.style.cssText = "visibility:hidden;position:absolute;white-space:nowrap"; m.textContent = word; $("slot").parentNode.appendChild(m); const w = m.offsetWidth; m.remove(); return w; }
for (const a of ACTS) wordW[a.word] = measure(a.word);

let shownApp = "";
function render(t) {
  t = ((t % LOOP) + LOOP) % LOOP;
  // Headline word: the old one fades up and out, the new one comes in; the slot eases to its width.
  const ai = ACTS.reduce((a, e, i) => e.at <= t ? i : a, 0), act = ACTS[ai], prev = ACTS[(ai + ACTS.length - 1) % ACTS.length];
  const k = ease((t - act.at) / 0.5);
  $("w1").textContent = act.word; $("w0").textContent = prev.word;
  $("w1").style.cssText = `opacity:${k};transform:translateY(${(1 - k) * 0.35}em)`;
  $("w0").style.cssText = `opacity:${1 - k};transform:translateY(${-k * 0.35}em)`;
  $("slot").style.width = (wordW[prev.word] + (wordW[act.word] - wordW[prev.word]) * k) + "px";
  ACTS.forEach((_, i) => $("a" + i).classList.toggle("on", i === ai));
  // Focus: the other window dims, like Hyprland's inactive windows.
  const [ft, focus] = last(FOCUS, t), fk = ease((t - ft) / 0.35);
  const lit = (w, on) => { const b = on ? 0.42 + 0.58 * fk : 1 - 0.58 * fk;
    $(w).style.filter = `brightness(${b}) saturate(${0.5 + 0.5 * (b - 0.42) / 0.58})`;
    $(w).style.borderColor = on && fk > 0.5 ? "var(--accent)" : "rgba(65,72,104,.9)"; };
  lit("term", focus === "term"); lit("appwin", focus === "app");
  // The agent's box: what is being typed, with a blinking caret.
  const ty = TYPING.find(([a, b]) => t >= a && t < b + 0.15);
  const text = ty ? ty[2].slice(0, Math.round(ty[2].length * clamp((t - ty[0]) / (ty[1] - ty[0])))) : "";
  $("input").innerHTML = text + (Math.floor(t * 2) % 2 === 0 || ty ? `<span class="caret"></span>` : "");
  // The conversation.
  $("log").innerHTML = LOG.filter(l => t >= l.at && t < l.gone)
    .map(l => { const o = t >= l.old ? 0.4 : 1, a = ease((t - l.at) / 0.2);
      return `<div style="opacity:${o * a};transform:translateY(${(1 - a) * 6}px)">${l.html}</div>`; }).join("");
  // factum: the current screen, fading in over the previous one.
  const i = APP.reduce((a, e, j) => e[0] <= t ? j : a, 0), cur = APP[i], before = APP[Math.max(0, i - 1)];
  const ak = i === 0 ? 1 : ease((t - cur[0]) / 0.35), key = i + ":" + ak.toFixed(2);
  if (key !== shownApp) {
    shownApp = key;
    const cls = e => e[2] === "fit" ? "fit" : e[2] ? "full" : "";
    const img = (e, o, s) => `<img class="${cls(e)}" src="${S + e[1]}.webp" alt="" style="opacity:${o};${e[2] ? "" : `transform:translate(-50%,-50%) scale(${s})`}">`;
    $("appwin").innerHTML = (ak < 1 ? img(before, 1, 1) : "") + img(cur, ak, 0.985 + 0.015 * ak);
  }
  // Our note: it comes in, then the arrow is drawn to the thing it talks about.
  const n = NOTES.find(([a, b]) => t >= a && t < b);
  if (!n) { $("over").innerHTML = ""; return; }
  const [a, b, txt, x, y, tx, ty2] = n, nk = ease((t - a) / 0.25) * (1 - ease((t - (b - 0.25)) / 0.25));
  if ($("over").dataset.n !== txt) {
    $("over").dataset.n = txt;
    $("over").innerHTML = `<div class="ann" id="ann" style="left:${x}px;top:${y}px">${txt}</div><svg class="arrow" width="1280" height="560"><path id="ap"/><path id="ah"/></svg>`;
    const r = { width: $("ann").offsetWidth, height: $("ann").offsetHeight };
    const ax = Math.min(Math.max(tx, x + 24), x + r.width - 24), ay = ty2 < y ? y - 4 : y + r.height + 4;
    const mx = (ax + tx) / 2 + (ty2 < y ? -40 : 40), my = (ay + ty2) / 2;
    $("ap").setAttribute("d", `M${ax},${ay} Q${mx},${my} ${tx},${ty2}`);
    const ang = Math.atan2(ty2 - my, tx - mx), H = 13;
    $("ah").setAttribute("d", `M${tx - H * Math.cos(ang - .45)},${ty2 - H * Math.sin(ang - .45)} L${tx},${ty2} L${tx - H * Math.cos(ang + .45)},${ty2 - H * Math.sin(ang + .45)}`);
    $("over").dataset.len = $("ap").getTotalLength();
  }
  const len = +$("over").dataset.len, dk = ease((t - a - 0.2) / 0.4);
  $("ann").style.opacity = nk; $("ann").style.transform = `rotate(-2deg) translateY(${(1 - ease((t - a) / 0.25)) * 8}px)`;
  $("ap").style.cssText = `stroke-dasharray:${len};stroke-dashoffset:${len * (1 - dk)};opacity:${nk}`;
  $("ah").style.opacity = dk > 0.95 ? nk : 0;
}


// ── Omarchy-style pixels behind the page, and the wordmark.
const css = getComputedStyle(document.documentElement), acc = css.getPropertyValue("--accent").trim(), mut = css.getPropertyValue("--muted").trim();
// Omarchy-style pixel field: squares on a 10 px grid, denser at the sides (or at the top: flip), a few in the accent.
function pixels(c, H, flip) {
  const W = c.width = c.parentNode.offsetWidth; c.height = H; const x = c.getContext("2d");
  let seed = 7; const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  for (let gx = 0; gx < W; gx += 10) for (let gy = 0; gy < H; gy += 10) {
    const edge = Math.pow(Math.abs(gx - W / 2) / (W / 2), 2.2), top = flip ? gy / H : 1 - gy / H;
    if (rnd() < edge * 0.55 * (0.4 + top)) { x.globalAlpha = 0.25 + rnd() * 0.5; x.fillStyle = rnd() < 0.18 ? acc : mut; x.fillRect(gx, gy, 8, 8); } }
}
// The desk is 1280 px wide: on narrower screens it is scaled down as a whole.
function fit() {
  const s = Math.min(1, (document.documentElement.clientWidth - 24) / 1302), d = $("desk");
  d.style.transform = `scale(${s})`; d.style.marginLeft = `calc(50% - ${640 * s}px)`;
  $("scaler").style.height = (600 * s + 90) + "px";
  pixels($("pix"), $("stage").offsetHeight, false); if ($("pix2")) pixels($("pix2"), $("pix2").parentNode.offsetHeight, true);
}
addEventListener("resize", fit);
{
  // "factum" in 5×7 pixels, like Omarchy's own wordmark.
  const G = { f: ["..##.",".#...","####.",".#...",".#...",".#...",".#..."], a: [".....",".....",".###.","....#",".####","#...#",".####"],
              c: [".....",".....",".####","#....","#....","#....",".####"], t: [".#...",".#...","####.",".#...",".#...",".#...","..##."],
              u: [".....",".....","#...#","#...#","#...#","#...#",".####"], m: [".....",".....","##.#.","#.#.#","#.#.#","#.#.#","#.#.#"] };
  const m = $("mark"), P = innerWidth < 700 ? 7 : 11, word = "factum"; m.width = word.length * 6 * P; m.height = 7 * P + 12; const mx = m.getContext("2d");
  [...word].forEach((ch, i) => G[ch].forEach((row, r) => [...row].forEach((v, k) => { if (v === "#") {
    mx.fillStyle = acc; mx.globalAlpha = 0.55 + 0.45 * (r / 6); mx.fillRect((i * 6 + k) * P, r * P, P - 1, P - 1);
    mx.globalAlpha = 0.25; mx.fillRect((i * 6 + k) * P, r * P + 12, P - 1, P - 1); } })));
}

// ── Playing. ?t=12.3 draws that moment and stops (for recordings); otherwise it plays and loops.
// The bar's workspaces jump to an act. With "reduce motion", it stays on each act's key moment.
const q = new URLSearchParams(location.search);
if (q.has("card")) document.documentElement.classList.add("card");   // the share image: no top bar
const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
let origin = Infinity;                     // set when the desk is in view
ACTS.forEach((a, i) => $("a" + i).onclick = () => { origin = performance.now() / 1000 - a.at; if (still) render([9.6, 19.0, 35][i]); });
// The story's screens, fetched up front so none of them flashes in the first loop.
APP.forEach(e => { new Image().src = S + e[1] + ".webp"; });
document.fonts.ready.then(() => {
  fit();
  for (const a of ACTS) wordW[a.word] = measure(a.word);
  if (q.has("t")) { render(+q.get("t")); document.body.dataset.ready = 1; return; }
  if (still) { render(9.6); return; }
  render(0.5);
  new IntersectionObserver((es, o) => { if (es[0].isIntersecting) { origin = performance.now() / 1000 + HOLD; o.disconnect(); } },
                           { threshold: 0.5 }).observe($("desk"));
  const tick = () => { render(Math.max(0.5, performance.now() / 1000 - origin)); requestAnimationFrame(tick); };
  tick();
});

// ── The page: copy buttons, and the top bar's line once you scroll.
document.querySelectorAll("[data-copy]").forEach(b => b.onclick = () => {
  navigator.clipboard.writeText(b.dataset.copy).then(() => { b.textContent = "copied"; setTimeout(() => b.textContent = "copy", 1400); });
});
addEventListener("scroll", () => document.querySelector("nav.top").classList.toggle("scrolled", scrollY > 10), { passive: true });
// "Also a real app": the section takes the Omarchy theme you pick.
document.querySelectorAll(".themes button").forEach(b => b.onclick = () => {
  document.querySelectorAll(".themes button").forEach(o => o.setAttribute("aria-pressed", o === b));
  $("app").dataset.theme = b.dataset.t; $("appshot").src = `img/app-${b.dataset.t}.webp`;
  $("appshot").alt = `factum's window in the ${b.textContent.trim()} theme`;
});

// ── Built in: one screen at a time, at real size, with one note. It moves on by itself every
// 6 s while you look at it, until you pick one (and never with "reduce motion").
const TOUR = [  // [image, note, note x, note y, arrow target x, y] in the 730×480 crop
  ["invoices", "reverse charge, filled in for you", 70, 330, 420, 132],
  ["quotes", "accepted, then converted", 330, 320, 395, 222],
  ["owed", "who is late, and by how much", 330, 425, 420, 165],
  ["expenses", "no receipt? it tells you", 330, 420, 690, 358],
  ["hours", "billed once, never twice", 260, 14, 620, 176],
  ["quarter", "your VAT, worked out", 440, 330, 420, 112],
  ["activity", "every step your agent took", 400, 300, 150, 380],
];
const tabs = [...document.querySelectorAll(".tabs button")];
let tourAt = 0, tourAuto = !still, tourTimer = null;
function tour(i) {
  tourAt = i; const [img, note, x, y, tx, ty] = TOUR[i];
  tabs.forEach((b, j) => { b.setAttribute("aria-selected", j === i); b.tabIndex = j === i ? 0 : -1; });
  const f = $("tourframe");
  f.innerHTML = `<img src="img/b-${img}.webp" alt="factum: ${tabs[i].querySelector("b").textContent}"><svg><path id="tp"/><path id="th"/></svg><span class="hand" id="tn" style="left:${x}px;top:${y}px">${note}</span>`;
  const n = $("tn"), w = n.offsetWidth, h = n.offsetHeight;
  const ax = Math.min(Math.max(tx, x + 24), x + w - 24), ay = ty < y ? y - 2 : y + h + 2;
  const mx = (ax + tx) / 2 + (ty < y ? -40 : 40), my = (ay + ty) / 2, ang = Math.atan2(ty - my, tx - mx), H = 13;
  $("tp").setAttribute("d", `M${ax},${ay} Q${mx},${my} ${tx},${ty}`);
  $("th").setAttribute("d", `M${tx - H * Math.cos(ang - .45)},${ty - H * Math.sin(ang - .45)} L${tx},${ty} L${tx - H * Math.cos(ang + .45)},${ty - H * Math.sin(ang + .45)}`);
  // The arrow is drawn after the note appears (frame by frame, like the hero's).
  const len = $("tp").getTotalLength(), t0 = performance.now(), my0 = i;
  const draw = () => { if (tourAt !== my0 || !$("tp")) return;
    const k = still ? 1 : ease((performance.now() - t0 - 150) / 450);
    $("tp").style.strokeDasharray = len; $("tp").style.strokeDashoffset = len * (1 - k); $("th").style.opacity = k > 0.95 ? 1 : 0;
    if (k < 1) requestAnimationFrame(draw); };
  draw();
}
tabs.forEach((b, i) => {
  b.onclick = () => { tourAuto = false; tour(i); };
  b.onkeydown = e => { const d = { ArrowDown: 1, ArrowUp: -1 }[e.key]; if (d) { e.preventDefault(); tourAuto = false; const j = (tourAt + d + tabs.length) % tabs.length; tour(j); tabs[j].focus(); } };
});
new IntersectionObserver(es => { clearInterval(tourTimer);
  if (es[0].isIntersecting) tourTimer = setInterval(() => { if (tourAuto) tour((tourAt + 1) % TOUR.length); }, 6000); }, { threshold: 0.6 }).observe($("ask"));
document.fonts.ready.then(() => tour(0));
