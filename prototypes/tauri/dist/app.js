const invoke = window.__TAURI__.core.invoke;

const shortcuts = [
  { name: "Left half / thirds", key: "←", kind: "snap" },
  { name: "Right half / thirds", key: "→", kind: "snap" },
  { name: "Maximise", key: "Space", kind: "snap" },
  { name: "Centre", key: "↓", kind: "snap" },
  { name: "Restore", key: "↑", kind: "snap" },
  { name: "Previous display", key: "[", kind: "display" },
  { name: "Next display", key: "]", kind: "display" },
];

const rows = document.getElementById("rows");
shortcuts.forEach((s, i) => {
  const li = document.createElement("li");
  li.className = `row kind-${s.kind}` + (i === 0 ? " selected" : "");
  li.innerHTML = `
    <span class="name"><span class="dot-kind"></span>${s.name}</span>
    <span class="keys"><span class="key hyper">✦</span><span class="key">${s.key}</span></span>`;
  li.addEventListener("click", () => {
    rows.querySelectorAll(".selected").forEach((r) => r.classList.remove("selected"));
    li.classList.add("selected");
  });
  rows.appendChild(li);
});
document.getElementById("count").textContent = `${shortcuts.length} shortcuts`;

document.querySelectorAll("[data-hud]").forEach((b) =>
  b.addEventListener("click", () => invoke("preview_hud", { kind: b.dataset.hud }))
);
document.getElementById("delayed").addEventListener("click", () =>
  invoke("preview_hud_delayed", { kind: "left-third", ms: 3000 })
);
document.getElementById("open-settings").addEventListener("click", () => invoke("open_system_settings"));

const login = document.getElementById("login");
const flip = () => login.setAttribute("aria-checked", login.getAttribute("aria-checked") !== "true");
login.addEventListener("click", flip);
login.addEventListener("keydown", (e) => (e.key === " " || e.key === "Enter") && flip());

const seg = document.getElementById("theme");
function applyTheme(mode) {
  seg.querySelectorAll("button").forEach((b) => b.setAttribute("aria-pressed", b.dataset.mode === mode));
  if (mode === "system") document.documentElement.removeAttribute("data-theme");
  else document.documentElement.dataset.theme = mode;
  invoke("set_theme", { mode }); // also flips the native titlebar
}
seg.querySelectorAll("button").forEach((b) => b.addEventListener("click", () => applyTheme(b.dataset.mode)));
