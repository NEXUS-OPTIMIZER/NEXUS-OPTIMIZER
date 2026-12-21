document.documentElement.classList.add("js");
// Download links, version, language and the small motions of the page.
const REPO = "NEXUS-OPTIMIZER/NEXUS-OPTIMIZER";
const SETUP = `https://github.com/${REPO}/releases/latest/download/NEXUS-Optimizer-Setup.exe`;
document.querySelectorAll("a.dl").forEach(a => a.href = SETUP);
let release = null;

// Donation pages. Put the project's real links here and the buttons appear by themselves,
// for example { name: "Buy Me a Coffee", url: "https://buymeacoffee.com/..." }.
const DONATE = [
];

// ── language: Polish in the page, English in data-en ──
const texts = [...document.querySelectorAll("[data-en]")];
texts.forEach(e => e.dataset.pl = e.innerHTML);
let en = false;
function setLang(toEn) {
  en = toEn;
  document.documentElement.lang = en ? "en" : "pl";
  texts.forEach(e => e.innerHTML = en ? e.dataset.en : e.dataset.pl);
  document.getElementById("lang").textContent = en ? "PL" : "EN";
  document.title = en ? "NEXUS Optimizer – a faster Windows, no placebo" : "NEXUS Optimizer – szybszy Windows bez placebo";
  showRelease();
}
const saved = localStorage.getItem("lang");
setLang(saved ? saved === "en" : !(navigator.language || "pl").toLowerCase().startsWith("pl"));
document.getElementById("lang").onclick = () => { setLang(!en); localStorage.setItem("lang", en ? "en" : "pl"); };

// ── the newest release, from GitHub ──
function showRelease() {
  if (!release) return;
  const date = new Date(release.published_at).toLocaleDateString(en ? "en-GB" : "pl-PL", { day: "numeric", month: "long", year: "numeric" });
  document.getElementById("pill-text").textContent = `${release.tag_name} · ${date}`;
  const setup = (release.assets || []).find(a => a.name === "NEXUS-Optimizer-Setup.exe");
  if (setup) document.getElementById("size").textContent = ` · ${(setup.size / 1048576).toFixed(1).replace(".", en ? "." : ",")} MB`;
}
fetch(`https://api.github.com/repos/${REPO}/releases/latest`).then(r => r.ok ? r.json() : null).then(r => { release = r; showRelease(); }).catch(() => {});

// ── appearing on scroll ──
const io = new IntersectionObserver(es => es.forEach(e => { if (e.isIntersecting) { e.target.classList.add("in"); io.unobserve(e.target); } }), { threshold: .12 });
document.querySelectorAll(".rise").forEach(e => io.observe(e));

// ── the hero picture straightens as it comes up ──
const hero = document.getElementById("hero-shot");
const flat = () => hero.classList.toggle("flat", scrollY > 60);
addEventListener("scroll", flat, { passive: true }); setTimeout(() => scrollY > 60 && flat(), 0);

// ── light under the pointer ──
document.querySelectorAll(".glass.lit").forEach(g => g.addEventListener("pointermove", e => {
  const r = g.getBoundingClientRect();
  g.style.setProperty("--mx", `${e.clientX - r.left}px`); g.style.setProperty("--my", `${e.clientY - r.top}px`);
}));

// ── screens ──
const screen = document.getElementById("screen");
// loaded ahead, so that switching is instant
addEventListener("load", () => document.querySelectorAll(".tabs button").forEach(b => { new Image().src = b.dataset.img; }));
document.querySelectorAll(".tabs button").forEach(b => b.onclick = () => {
  document.querySelectorAll(".tabs button").forEach(x => x.classList.toggle("on", x === b));
  screen.style.opacity = 0;
  setTimeout(() => { screen.src = b.dataset.img; screen.decode().catch(() => {}).then(() => screen.style.opacity = 1); }, 220);
});

// ── support ──
const donate = document.getElementById("donate-links");
DONATE.forEach(d => {
  const a = document.createElement("a");
  a.className = "btn heart"; a.href = d.url; a.target = "_blank"; a.rel = "noopener";
  a.innerHTML = `<svg><use href="#i-heart"/></svg><span></span>`; a.lastChild.textContent = d.name;
  donate.append(a);
});
if (DONATE.length) document.getElementById("donate-soon").hidden = true;
const share = document.getElementById("share");
share.onclick = e => {
  e.preventDefault();
  const url = location.href.split("#")[0];
  if (navigator.share) navigator.share({ title: "NEXUS Optimizer", url }).catch(() => {});
  else navigator.clipboard.writeText(url).then(() => { share.lastChild.textContent = en ? "Link copied" : "Skopiowano link"; });
};
