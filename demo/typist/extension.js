// Types the next step of a Uxide demo into the app's files, one character at
// a time, then saves them.
//
// A demo is a folder beside this one, named in ../.demo (JSON, for example
// {"name": "gallery", "pace": 7}). Its steps are the entries of its `steps`
// folder, in name order: a `.rs` file is the app's src/lib.rs after that
// step; a folder holds every file the step writes, by its path in the app
// (src/lib.rs is typed last). The next step is the one after the step whose
// src/lib.rs the app's equals now (the first one when it equals none).
//
// It is driven by changes of files beside this folder, which is how a script
// plays the demo; each holds the path of the folder the window should have
// open, so that only that window reacts:
//
//   ../.next      types the next step (or press Ctrl+Alt+N)
//   ../.terminal  types the next line of the demo's commands.txt into a
//                 terminal and runs it
//   ../.open      opens the folder here; if it is open already, starts over
//   ../.reset     stops the terminal and closes the files, for another take
//
// What happens is noted in ../.log.

const fs = require("fs");
const path = require("path");
const vscode = require("vscode");

const home = path.dirname(fs.realpathSync(__dirname));
const beside = (name) => path.join(home, name);

let typing = false;
let terminal = null;
let commandsRun = 0;
/** The step typed last, for when the file no longer equals it exactly (a formatter ran). */
let lastStep = -1;

const pause = (milliseconds) => new Promise((done) => setTimeout(done, milliseconds));

function note(message) {
  try {
    fs.appendFileSync(beside(".log"), `${new Date().toISOString()} ${message}\n`);
  } catch {}
}

/** Which demo plays, and how fast it types (milliseconds per character). */
function demo() {
  let chosen = {};
  try {
    chosen = JSON.parse(fs.readFileSync(beside(".demo"), "utf8"));
  } catch {}
  const name = chosen.name || "gallery";
  return { name, folder: beside(name), pace: Number(chosen.pace || 12) };
}

/** Every file under `folder`, as paths relative to it. */
function filesUnder(folder, prefix = "") {
  return fs.readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
    const relative = prefix ? `${prefix}/${entry.name}` : entry.name;
    return entry.isDirectory() ? filesUnder(path.join(folder, entry.name), relative) : [relative];
  });
}

/** The demo's steps: each a name and the files it writes, src/lib.rs last. */
function steps() {
  const folder = path.join(demo().folder, "steps");
  return fs
    .readdirSync(folder, { withFileTypes: true })
    .filter(({ name }) => !name.startsWith("."))
    .sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }))
    .map((found) => {
      const name = found.name;
      const entry = path.join(folder, name);
      if (!found.isDirectory()) {
        return { name, files: [{ file: "src/lib.rs", text: fs.readFileSync(entry, "utf8") }] };
      }
      const files = filesUnder(entry)
        .sort((a, b) => (a === "src/lib.rs") - (b === "src/lib.rs") || a.localeCompare(b))
        .map((file) => ({ file, text: fs.readFileSync(path.join(entry, file), "utf8") }));
      return { name, files };
    });
}

const source = (step) => (step.files.find((entry) => entry.file === "src/lib.rs") || {}).text;

/** The first run of lines that differs: where it starts, how many lines go, which come. */
function firstChange(current, target) {
  const a = current.split("\n");
  const b = target.split("\n");
  // Longest common subsequence of lines, filled from the end.
  const common = Array.from({ length: a.length + 1 }, () => new Uint16Array(b.length + 1));
  for (let i = a.length - 1; i >= 0; i--) {
    for (let j = b.length - 1; j >= 0; j--) {
      common[i][j] = a[i] === b[j] ? common[i + 1][j + 1] + 1 : Math.max(common[i + 1][j], common[i][j + 1]);
    }
  }
  let i = 0;
  let j = 0;
  while (i < a.length && j < b.length && a[i] === b[j]) {
    i++;
    j++;
  }
  if (i === a.length && j === b.length) return null;
  const start = i;
  const added = [];
  let removed = 0;
  while (i < a.length || j < b.length) {
    if (i < a.length && j < b.length && a[i] === b[j]) break;
    if (j < b.length && (i === a.length || common[i][j + 1] >= common[i + 1][j])) {
      added.push(b[j++]);
    } else {
      removed++;
      i++;
    }
  }
  return { start, removed, added };
}

async function type(editor, position, text, pace) {
  let at = position;
  // Indentation arrives at once, as an editor's auto-indent would give it.
  const pieces = text.match(/\n *|[^\n]/g) || [];
  for (const piece of pieces) {
    await editor.edit((edit) => edit.insert(at, piece), { undoStopBefore: false, undoStopAfter: false });
    at = piece.startsWith("\n") ? new vscode.Position(at.line + 1, piece.length - 1) : at.translate(0, piece.length);
    editor.selection = new vscode.Selection(at, at);
    editor.revealRange(new vscode.Range(at, at), vscode.TextEditorRevealType.InCenterIfOutsideViewport);
    const breath = piece.startsWith("\n") ? pace * 4 : /[,.;{]/.test(piece) ? pace * 2.5 : pace;
    await pause(breath * (0.6 + Math.random() * 0.8));
  }
}

/** Types what is missing between a file as it is and `text`, then saves it. */
async function write(file, text, pace) {
  fs.mkdirSync(path.dirname(file.fsPath), { recursive: true });
  try {
    fs.writeFileSync(file.fsPath, "", { flag: "wx" });
  } catch (error) {
    // The file is already there.
    if (error.code !== "EEXIST") throw error;
  }
  const document = await vscode.workspace.openTextDocument(file);
  const editor = await vscode.window.showTextDocument(document, { preview: false });
  // One changed run of lines at a time, top to bottom.
  for (let round = 0; round < 400; round++) {
    const change = firstChange(document.getText(), text);
    if (!change) break;
    const start = new vscode.Position(Math.min(change.start, document.lineCount - 1), 0);
    editor.selection = new vscode.Selection(start, start);
    editor.revealRange(new vscode.Range(start, start), vscode.TextEditorRevealType.InCenterIfOutsideViewport);
    await pause(300);
    if (change.removed > 0) {
      const last = change.start + change.removed;
      const whole = last < document.lineCount;
      // Select what goes, so the viewer sees it, then delete it.
      const end = whole ? new vscode.Position(last, 0) : document.lineAt(document.lineCount - 1).range.end;
      const from = whole || change.start === 0 ? start : document.lineAt(change.start - 1).range.end;
      editor.selection = new vscode.Selection(from, end);
      await pause(250);
      await editor.edit((edit) => edit.delete(new vscode.Range(from, end)));
      await pause(120);
    }
    if (change.added.length > 0) {
      const added = change.added.join("\n");
      if (change.start < document.lineCount) {
        // Open an empty line, then type into it.
        await editor.edit((edit) => edit.insert(new vscode.Position(change.start, 0), "\n"));
        await type(editor, new vscode.Position(change.start, 0), added, pace);
      } else {
        await type(editor, document.lineAt(document.lineCount - 1).range.end, "\n" + added, pace);
      }
    }
  }
  // Back to the left edge, if a long line scrolled the editor sideways.
  const lineStart = new vscode.Position(editor.selection.active.line, 0);
  editor.selection = new vscode.Selection(lineStart, lineStart);
  editor.revealRange(new vscode.Range(lineStart, lineStart));
  await pause(250);
  await document.save();
}

/** The app's folder: the open folder, or a project inside it. */
function appFolder(folder) {
  const candidates = [folder, ...fs.readdirSync(folder).map((name) => path.join(folder, name))];
  return candidates.find((candidate) => fs.existsSync(path.join(candidate, "src", "lib.rs")));
}

async function next() {
  if (typing) return;
  const folder = vscode.workspace.workspaceFolders && vscode.workspace.workspaceFolders[0];
  const app = folder && appFolder(folder.uri.fsPath);
  if (!app) return;
  typing = true;
  try {
    const all = steps();
    const current = fs.readFileSync(path.join(app, "src", "lib.rs"), "utf8");
    const equal = all.findIndex((step) => source(step) === current);
    const now = equal >= 0 ? equal : lastStep;
    const step = all[now + 1];
    if (!step) {
      vscode.window.setStatusBarMessage("Uxide demo: that was the last step", 4000);
      return;
    }
    await vscode.commands.executeCommand("workbench.view.explorer");
    note(`typing ${step.name}`);
    for (const entry of step.files) {
      await write(vscode.Uri.file(path.join(app, entry.file)), entry.text, demo().pace);
    }
    lastStep = now + 1;
    note(`saved ${step.name}`);
  } catch (error) {
    note(`failed: ${error.message}`);
    vscode.window.showErrorMessage(`Uxide demo: ${error.message}`);
  } finally {
    typing = false;
  }
}

/** Types the next command of the demo's commands.txt into the terminal and runs it. */
async function runNextCommand() {
  const { folder, pace } = demo();
  const lines = fs.readFileSync(path.join(folder, "commands.txt"), "utf8").split("\n");
  const command = lines.filter((line) => line.trim() && !line.startsWith("#"))[commandsRun];
  note(`terminal: ${command || "no command left"}`);
  if (!command) return;
  commandsRun++;
  await vscode.commands.executeCommand("workbench.view.explorer");
  if (!terminal) {
    terminal = vscode.window.createTerminal("uxide");
    terminal.show(true);
    await pause(1500);
  }
  for (const letter of command) {
    terminal.sendText(letter, false);
    await pause(Math.max(pace, 12) * 2.5 * (0.6 + Math.random() * 0.8));
  }
  await pause(400);
  terminal.sendText("", true);
}

/** Back to the start, for another take: stops what the terminal runs and closes the files. */
async function reset() {
  // Also a terminal of an earlier take that the window brought back.
  for (const old of vscode.window.terminals) {
    if (old.name === "uxide") old.dispose();
  }
  terminal = null;
  commandsRun = 0;
  lastStep = -1;
  await vscode.commands.executeCommand("workbench.action.closeAllEditors");
  await vscode.commands.executeCommand("workbench.action.closePanel");
  note("reset");
}

/** Opens the folder named in ../.open here, or starts over if it is open already. */
async function openFolder() {
  const wanted = fs.readFileSync(beside(".open"), "utf8").trim();
  if (!wanted) return;
  const folder = vscode.workspace.workspaceFolders && vscode.workspace.workspaceFolders[0];
  if (folder && fs.realpathSync(folder.uri.fsPath) === fs.realpathSync(wanted)) return reset();
  note(`opening ${wanted}`);
  await vscode.commands.executeCommand("vscode.openFolder", vscode.Uri.file(wanted), { forceReuseWindow: true });
}

/** Whether a trigger file is for this window: it is empty, or names this window's folder. */
function meant(file) {
  const folder = vscode.workspace.workspaceFolders && vscode.workspace.workspaceFolders[0];
  if (!folder) return false;
  let wanted = "";
  try {
    wanted = fs.readFileSync(file, "utf8").trim();
  } catch {}
  if (!wanted) return true;
  try {
    return fs.realpathSync(wanted) === fs.realpathSync(folder.uri.fsPath);
  } catch {
    return false;
  }
}

function activate(context) {
  const opened = vscode.workspace.workspaceFolders && vscode.workspace.workspaceFolders[0];
  // The file list stays open: the app's few files are part of the story.
  vscode.commands.executeCommand("workbench.view.explorer");
  // No welcome page either: it lists the projects opened lately.
  setTimeout(() => vscode.commands.executeCommand("workbench.action.closeAllEditors"), 1500);
  note(`ready in ${opened ? opened.uri.fsPath : "a window without a folder"}`);
  context.subscriptions.push(vscode.commands.registerCommand("uxideDemo.next", next));

  // A change of a trigger file starts its action.
  const stamp = (file) => {
    try {
      return fs.statSync(file).mtimeMs;
    } catch {
      return 0;
    }
  };
  const triggers = [
    { file: beside(".open"), run: openFolder, always: true },
    { file: beside(".reset"), run: reset },
    { file: beside(".next"), run: next },
    { file: beside(".terminal"), run: runNextCommand },
  ].map((trigger) => ({ ...trigger, seen: stamp(trigger.file) }));
  const timer = setInterval(() => {
    for (const trigger of triggers) {
      const current = stamp(trigger.file);
      if (current === trigger.seen) continue;
      trigger.seen = current;
      if (trigger.always || meant(trigger.file)) trigger.run();
    }
  }, 150);
  context.subscriptions.push({ dispose: () => clearInterval(timer) });
}

module.exports = { activate, deactivate() {} };
