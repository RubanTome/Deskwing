import { startEngine } from "./engine.js";
import { extract } from "./zip.js";

const RELEASES = "https://github.com/RubanTome/Deskwing/releases/latest";
const ITUNES = "https://www.apple.com/itunes/download/win64";
const QUALITIES = {
  light: { label: "Légère", fps: 30, megabits: 15 },
  balanced: { label: "Fluide", fps: 60, megabits: 30 },
  sharp: { label: "Maximale", fps: 60, megabits: 60 },
};
const RESTARTS = 4;

const $ = (id) => document.getElementById(id);
const settings = { monitor: null, quality: "balanced", paused: false, ...load() };
if (!QUALITIES[settings.quality]) settings.quality = "balanced";
settings.paused = false;

let desktop = null;
let send = null;
let monitors = [];
let streamed = null;
let restarts = 0;

// ---- Settings

function load() {
  try {
    return JSON.parse(localStorage.getItem("deskwing")) ?? {};
  } catch {
    return {};
  }
}

function save() {
  try {
    const { monitor, quality } = settings;
    localStorage.setItem("deskwing", JSON.stringify({ monitor, quality }));
  } catch {
    // Settings are then simply not remembered.
  }
}

function change(update) {
  Object.assign(settings, update);
  save();
  renderControls();
  sendSettings();
}

function sendSettings() {
  const { fps, megabits } = QUALITIES[settings.quality];
  send?.({ monitor: settings.monitor, fps, megabits, paused: settings.paused });
}

// ---- Display

/** `action` is a button ({label, run}), `link` a web page ({label, href}). */
function show(title, detail = "", { action, link, on = false } = {}) {
  $("title").textContent = title;
  $("detail").textContent = detail;
  $("action").hidden = !action;
  $("action").disabled = false;
  $("action").textContent = action?.label ?? "";
  $("action").onclick = action?.run ?? null;
  $("link").hidden = !link;
  $("link").textContent = link?.label ?? "";
  if (link) $("link").href = link.href;
  $("stats").hidden = !on;
  if (on) for (const id of ["fps", "latency", "megabits"]) $(id).textContent = "–";
  document.body.classList.toggle("on", on);
  updateTray(title);
}

function renderControls() {
  $("auto").setAttribute("aria-pressed", settings.monitor === null);
  $("single").hidden = monitors.length !== 1;
  $("quality").replaceChildren(
    ...Object.entries(QUALITIES).map(([id, { label, fps }]) => {
      const button = document.createElement("button");
      button.textContent = `${label}, ${fps} i/s`;
      button.setAttribute("aria-pressed", id === settings.quality);
      button.onclick = () => change({ quality: id });
      return button;
    }),
  );
  renderMap();
}

/** Draws the monitors as Windows arranges them. */
function renderMap() {
  const map = $("map");
  if (!monitors.length) return map.replaceChildren();
  const left = Math.min(...monitors.map((m) => m.left));
  const top = Math.min(...monitors.map((m) => m.top));
  const width = Math.max(...monitors.map((m) => m.left + m.width)) - left;
  const height = Math.max(...monitors.map((m) => m.top + m.height)) - top;
  const scale = Math.min(map.clientWidth / width, map.clientHeight / height);
  map.replaceChildren(
    ...monitors.map((monitor, index) => {
      const button = document.createElement("button");
      button.textContent = `${index + 1}${monitor.primary ? ", principal" : ""}`;
      button.title = `${monitor.width}×${monitor.height}`;
      // In automatic mode, show which one the program picked.
      const chosen = settings.monitor ?? streamed;
      button.setAttribute("aria-pressed", monitor.name === chosen);
      button.style.left = `${(monitor.left - left) * scale}px`;
      button.style.top = `${(monitor.top - top) * scale}px`;
      button.style.width = `${monitor.width * scale}px`;
      button.style.height = `${monitor.height * scale}px`;
      button.onclick = () => change({ monitor: monitor.name });
      return button;
    }),
  );
}

function drawIcon() {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 256;
  const context = canvas.getContext("2d");
  const box = (color, x, y, width, height, radius) => {
    context.fillStyle = color;
    context.beginPath();
    context.roundRect(x, y, width, height, radius);
    context.fill();
  };
  box("#1d4ed8", 10, 30, 205, 160, 18);
  box("#bfdbfe", 27, 47, 171, 126, 6);
  box("#1d4ed8", 55, 212, 115, 20, 9);
  box("#ffffff", 125, 100, 125, 140, 20);
  box("#0f172a", 133, 108, 109, 124, 15);
  box("#fb923c", 146, 121, 83, 98, 5);
  return canvas.toDataURL("image/png");
}

function updateTray(title) {
  if (!desktop?.tray || !send) return;
  const items = [
    { label: title, enabled: false },
    { type: "separator" },
    {
      label: settings.paused ? "Reprendre" : "Mettre en pause",
      click: () => change({ paused: !settings.paused }),
    },
    { label: "Réglages d'affichage", click: openDisplaySettings },
  ];
  desktop.tray
    .set({ icon: drawIcon(), iconIsTemplate: false, toolTip: title.slice(0, 100), menu: items })
    .catch((error) => console.warn("icône indisponible :", error.message));
}

// ---- Program

const pause = { label: "Mettre en pause", run: () => change({ paused: true }) };
const restart = { label: "Relancer", run: () => ((restarts = 0), start()) };

const WAITING = {
  service_missing: () =>
    show("Il manque iTunes", "Il contient le pilote USB d'Apple. Une fois installé, Deskwing le trouve tout seul.", {
      link: { label: "Télécharger iTunes", href: ITUNES },
    }),
  no_device: () =>
    show("Branche ton iPad", "Avec son câble USB, puis touche « Faire confiance » sur l'iPad."),
  app_closed: () =>
    show("Ouvre Deskwing sur l'iPad", "Il est bien branché. L'image arrivera dès que l'app sera ouverte."),
};

function receive(message) {
  switch (message.type) {
    case "monitors":
      monitors = message.monitors;
      // A monitor that is gone would leave the iPad waiting for it.
      if (settings.monitor && !monitors.some((m) => m.name === settings.monitor)) {
        change({ monitor: null });
      }
      renderControls();
      break;
    case "waiting":
      streamed = null;
      if (WAITING[message.cause]) WAITING[message.cause]();
      else show("Connexion interrompue", `${message.reason}. Nouvel essai en cours.`);
      break;
    case "paused":
      streamed = null;
      show("En pause", "L'iPad n'affiche plus ton PC.", {
        action: { label: "Reprendre", run: () => change({ paused: false }) },
      });
      break;
    case "started":
      streamed = message.monitor;
      restarts = 0;
      show("iPad connecté", `Image en ${message.width}×${message.height}, tactile actif.`, {
        action: pause,
        on: true,
      });
      renderMap();
      break;
    case "stats":
      $("fps").textContent = Math.round(message.fps);
      $("latency").textContent = `${Math.round(message.latency_ms)} ms`;
      $("megabits").textContent = `${Math.round(message.megabits)} Mbit/s`;
      break;
    case "fatal":
      fatal = message;
      break;
  }
}

let fatal = null;

async function start() {
  show("Démarrage…");
  $("action").hidden = true;
  fatal = null;
  try {
    send = await startEngine(desktop, receive, stopped);
    $("controls").hidden = false;
    renderControls();
    sendSettings();
  } catch (error) {
    refused(error);
  }
}

function stopped(reason) {
  send = null;
  if (fatal?.cause === "already_running") {
    // After a reload, the previous program needs a moment to end.
    if (restarts++ < RESTARTS) return setTimeout(start, 700);
    return show("Deskwing est déjà lancé", "Ferme l'autre copie avec son icône près de l'horloge, puis relance ici.", {
      action: restart,
    });
  }
  if (reason.startsWith("EPERM")) return refused(new Error(reason));
  show("Deskwing s'est arrêté", fatal?.reason ?? reason, { action: restart });
}

function refused(error) {
  console.error(error);
  if (!error.message.startsWith("EPERM")) {
    return show("Deskwing n'a pas pu démarrer", error.message, { action: restart });
  }
  show("Autorisation nécessaire", "Sans elle, Deskwing ne peut pas lire l'écran ni parler à l'iPad.", {
    action: { label: "Ouvrir les autorisations", run: () => desktop.permissions.manage().then(boot, console.error) },
  });
}

function openDisplaySettings() {
  desktop.childProcess.exec("start ms-settings:display").catch(console.error);
}

/** Once allowed, starts alone. Before that, asks only after a click. */
async function boot() {
  const state = await desktop.permissions.state("full-access").catch(() => "unavailable");
  if (state === "granted") return start();
  if (state === "denied") return refused(new Error("EPERM"));
  show("Prêt à relier ton iPad", "Claude va te demander d'autoriser Deskwing à lancer son programme sur ce PC.", {
    action: { label: "Démarrer", run: start },
  });
}

// ---- iPad app

$("ipa").onclick = async () => {
  $("ipa").disabled = true;
  $("ipa-status").textContent = "Enregistrement…";
  try {
    const path = "~/Downloads/Deskwing.ipa";
    await desktop.fs.writeFile(path, await extract("Deskwing-iPad.zip", "Deskwing.ipa"));
    $("ipa-status").textContent = "Deskwing.ipa est dans tes téléchargements.";
    await desktop.shell.showItemInFolder(path).catch(console.warn);
  } catch (error) {
    $("ipa-status").textContent = `Enregistrement impossible : ${error.message}`;
  }
  $("ipa").disabled = false;
};

// ---- Outside the installed app

async function offerInstall() {
  const install = desktop?.install;
  const state = (await install?.state().catch(() => null)) ?? "unavailable";
  $("setup").open = true;
  if (state === "unavailable") {
    return show("Deskwing s'installe sur ton PC", "Ouvre cette page dans l'app Claude pour Windows pour l'installer, ou prends la version classique sur GitHub.", {
      link: { label: "Télécharger sur GitHub", href: RELEASES },
    });
  }
  const installed = state === "installed";
  if (installed && !install.open) {
    return show("Deskwing est installé", "Ouvre-le depuis le menu Démarrer.");
  }
  show(
    installed ? "Deskwing est installé" : "Ton iPad, deuxième écran de ton PC",
    installed ? "Ouvre l'app pour relier ton iPad." : "Installe l'app pour qu'elle puisse utiliser le câble USB.",
    {
      action: {
        label: installed ? "Ouvrir Deskwing" : "Installer Deskwing",
        run: () =>
          install[installed ? "open" : "request"]().then((result) => {
            if (result === "installed") offerInstall();
            if (result === "failed" || result === "unavailable") {
              $("detail").textContent = "Ça n'a pas marché. Réessaie depuis le menu de l'artefact.";
            }
          }, console.error),
      },
    },
  );
}

$("auto").onclick = () => change({ monitor: null });
$("display").onclick = openDisplaySettings;
const resized = new ResizeObserver(renderMap);
resized.observe($("map"));

desktop = (await window.claude?.use?.("desktop")) ?? null;
if (!desktop?.childProcess) {
  offerInstall();
} else if ((await desktop.os.platform()) !== "win32") {
  show("Deskwing fonctionne sous Windows", "Ce programme ne peut pas démarrer sur cet ordinateur.");
} else {
  desktop.app.dock.setIcon(drawIcon()).catch(console.error);
  desktop.window
    .setOptions({ width: 1040, height: 700, minWidth: 420, minHeight: 480 })
    .catch(console.error);
  $("ipa").hidden = false;
  $("ipa-link").hidden = true;
  boot();
}
