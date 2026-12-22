// Runs the Windows program and talks to it: see `control.rs` for the messages.
import { extract } from "./zip.js";

const FOLDER = "~/.deskwing";

/** Copies the program to the person's folder, once per version. */
async function install(fs) {
  const program = await extract("Deskwing-PC.zip", "Deskwing.exe");
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", program));
  const id = [...digest.subarray(0, 6)].map((b) => b.toString(16).padStart(2, "0")).join("");
  const name = `deskwing-${id}.exe`;
  const path = `${FOLDER}/${name}`;

  await fs.mkdir(FOLDER, { recursive: true });
  const present = (await fs.exists(path)) && (await fs.stat(path)).size === program.length;
  if (!present) await fs.writeFile(path, program);
  // Earlier versions of this same program. One still running cannot be removed.
  for (const file of await fs.readdir(FOLDER)) {
    if (/^deskwing-[0-9a-f]{12}\.exe$/.test(file.name) && file.name !== name) {
      await fs.rm(`${FOLDER}/${file.name}`).catch(() => {});
    }
  }
  return fs.realpath(path);
}

/**
 * Starts the program. `onMessage` gets each of its messages, `onExit` runs once
 * when it stops. Returns a function that sends it settings.
 */
export async function startEngine(desktop, onMessage, onExit) {
  const child = desktop.childProcess.spawn(await install(desktop.fs), ["--control"]);
  let pending = "";
  let stopped = false;
  const stop = (reason) => {
    if (stopped) return;
    stopped = true;
    onExit(reason);
  };
  child.stdout.on("data", (chunk) => {
    const lines = (pending + chunk).split("\n");
    pending = lines.pop();
    for (const line of lines) {
      if (!line.trim()) continue;
      try {
        onMessage(JSON.parse(line));
      } catch (error) {
        console.error("message illisible", line, error);
      }
    }
  });
  child.stderr.on("data", (text) => console.warn(text));
  child.on("error", (error) => stop(error.message));
  child.on("exit", (code) => stop(`code ${code}`));
  return (settings) => child.stdin.write(JSON.stringify(settings) + "\n").catch(console.error);
}
