'use strict';

const vscode = require('vscode');
const cp = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');

/** @type {vscode.OutputChannel | undefined} */
let outputChannel;
/** @type {vscode.OutputChannel | undefined} */
let lspOutputChannel;
/** @type {vscode.Terminal | undefined} */
let runTerminal;
/** @type {vscode.StatusBarItem | undefined} */
let statusBarItem;
/** @type {DemantoidLspClient | undefined} */
let lspClient;

const LANGUAGE_ID = 'demantoid';

/**
 * Resolve the Demantoid compiler (`dm`) binary path.
 * Priority:
 *   1. `demantoid.compilerPath` setting
 *   2. `<workspace>/target/release/dm`
 *   3. `<workspace>/target/debug/dm`
 *   4. Ancestor `target/{release,debug}/dm` of active document
 *   5. `dm` on `PATH`
 * @param {vscode.Uri | undefined} fileUri
 * @returns {string | null}
 */
function resolveCompilerPath(fileUri) {
  const cfg = vscode.workspace.getConfiguration('demantoid');
  const configured = (cfg.get('compilerPath') || '').trim();
  const exeName = process.platform === 'win32' ? 'dm.exe' : 'dm';

  if (configured) {
    let expanded = configured;
    if (expanded.startsWith('~/')) {
      expanded = path.join(os.homedir(), expanded.slice(2));
    }
    const wsFolder = getWorkspaceRoot(fileUri);
    if (wsFolder) {
      expanded = expanded.replace(/\$\{workspaceFolder\}/g, wsFolder);
    }
    if (isExecutable(expanded)) {
      return expanded;
    }
    // Allow bare command names configured by the user (resolved via PATH)
    if (!configured.includes(path.sep) && !configured.includes('/')) {
      const fromPath = findOnPath(configured);
      if (fromPath) {
        return fromPath;
      }
    }
    return expanded;
  }

  const candidateRoots = [];
  const primaryRoot = getWorkspaceRoot(fileUri);
  if (primaryRoot) {
    candidateRoots.push(primaryRoot);
  }
  for (const folder of vscode.workspace.workspaceFolders || []) {
    if (!candidateRoots.includes(folder.uri.fsPath)) {
      candidateRoots.push(folder.uri.fsPath);
    }
  }

  // Also walk up from the current file's directory (useful when opening a single file)
  if (fileUri && fileUri.scheme === 'file') {
    let dir = path.dirname(fileUri.fsPath);
    for (let depth = 0; depth < 6; depth++) {
      if (!candidateRoots.includes(dir)) {
        candidateRoots.push(dir);
      }
      const parent = path.dirname(dir);
      if (parent === dir) break;
      dir = parent;
    }
  }

  for (const root of candidateRoots) {
    const releaseBin = path.join(root, 'target', 'release', exeName);
    if (isExecutable(releaseBin)) return releaseBin;
    const debugBin = path.join(root, 'target', 'debug', exeName);
    if (isExecutable(debugBin)) return debugBin;
  }

  return findOnPath(exeName);
}

/**
 * @param {vscode.Uri | undefined} fileUri
 * @returns {string | undefined}
 */
function getWorkspaceRoot(fileUri) {
  if (fileUri) {
    const folder = vscode.workspace.getWorkspaceFolder(fileUri);
    if (folder) return folder.uri.fsPath;
  }
  const folders = vscode.workspace.workspaceFolders;
  if (folders && folders.length > 0) {
    return folders[0].uri.fsPath;
  }
  return undefined;
}

/**
 * @param {string} p
 * @returns {boolean}
 */
function isExecutable(p) {
  try {
    const stat = fs.statSync(p);
    if (!stat.isFile()) return false;
    fs.accessSync(p, fs.constants.X_OK);
    return true;
  } catch {
    return false;
  }
}

/**
 * @param {string} cmd
 * @returns {string | null}
 */
function findOnPath(cmd) {
  const pathEnv = process.env.PATH || '';
  const dirs = pathEnv.split(path.delimiter);
  for (const dir of dirs) {
    if (!dir) continue;
    const candidate = path.join(dir, cmd);
    if (isExecutable(candidate)) {
      return candidate;
    }
  }
  return null;
}

/**
 * Quote a shell argument safely for an integrated terminal.
 * @param {string} arg
 * @returns {string}
 */
function shellQuote(arg) {
  if (process.platform === 'win32') {
    const shell = (vscode.env.shell || '').toLowerCase();
    if (shell.includes('cmd')) {
      return `"${arg.replace(/"/g, '""')}"`;
    }
    // PowerShell single-quoted literal string (no variable or backtick expansion)
    return `'${arg.replace(/'/g, "''")}'`;
  }
  return `'${arg.replace(/'/g, `'\\''`)}'`;
}

/**
 * Ensure an active `.dm` document is available and saved.
 * @returns {Promise<vscode.TextDocument | null>}
 */
async function getActiveDemantoidDocument() {
  const editor = vscode.window.activeTextEditor;
  if (!editor) {
    vscode.window.showWarningMessage('Demantoid: Open a .dm file first.');
    return null;
  }
  const doc = editor.document;
  if (doc.languageId !== LANGUAGE_ID && !doc.fileName.endsWith('.dm')) {
    vscode.window.showWarningMessage('Demantoid: Active file is not a Demantoid (.dm) file.');
    return null;
  }
  if (doc.isDirty) {
    await doc.save();
  }
  return doc;
}

/**
 * Run a `dm` subcommand and stream results to the Demantoid OutputChannel.
 * @param {string} subcommand
 * @param {string} label
 */
async function runOutputCommand(subcommand, label) {
  const doc = await getActiveDemantoidDocument();
  if (!doc) return;

  const dmPath = resolveCompilerPath(doc.uri);
  if (!dmPath) {
    vscode.window.showErrorMessage(
      'Demantoid: Could not find `dm` compiler. Build it with `cargo build --release --bin dm` or set `demantoid.compilerPath`.'
    );
    return;
  }

  const cwd = getWorkspaceRoot(doc.uri) || path.dirname(doc.fileName);
  outputChannel.show(true);
  outputChannel.appendLine('');
  outputChannel.appendLine(`=== ${label}: ${path.basename(doc.fileName)} ===`);
  outputChannel.appendLine(`$ ${dmPath} ${subcommand} ${doc.fileName}`);

  await vscode.window.withProgress(
    {
      location: vscode.ProgressLocation.Notification,
      title: `Demantoid: ${label}...`,
      cancellable: true,
    },
    (_progress, token) =>
      new Promise((resolve) => {
        const child = cp.spawn(dmPath, [subcommand, doc.fileName], { cwd });
        let stdout = '';
        let stderr = '';
        let cancelled = false;

        token.onCancellationRequested(() => {
          cancelled = true;
          child.kill();
          outputChannel.appendLine('[cancelled]');
          resolve();
        });

        child.stdout.on('data', (chunk) => {
          const text = chunk.toString('utf8');
          stdout += text;
          outputChannel.append(text);
        });

        child.stderr.on('data', (chunk) => {
          const text = chunk.toString('utf8');
          stderr += text;
          outputChannel.append(text);
        });

        child.on('error', (err) => {
          if (cancelled) {
            resolve();
            return;
          }
          outputChannel.appendLine(`error: failed to launch ${dmPath}: ${err.message}`);
          vscode.window.showErrorMessage(`Demantoid: Failed to launch \`dm\`: ${err.message}`);
          resolve();
        });

        child.on('close', (code) => {
          outputChannel.appendLine(`[exit code ${code}]`);
          if (cancelled) {
            resolve();
            return;
          }
          if (code === 0) {
            const firstLine = (stdout.trim().split('\n')[0] || `${label} succeeded`).slice(0, 140);
            vscode.window.showInformationMessage(`Demantoid: ${firstLine}`);
          } else {
            const errHint = (stderr.trim().split('\n')[0] || `${label} failed (exit ${code})`).slice(0, 140);
            vscode.window.showErrorMessage(`Demantoid: ${errHint}`);
          }
          resolve();
        });
      })
  );
}

/**
 * Run the current `.dm` file inside an integrated terminal.
 */
async function cmdRunFile() {
  const doc = await getActiveDemantoidDocument();
  if (!doc) return;

  const dmPath = resolveCompilerPath(doc.uri);
  if (!dmPath) {
    vscode.window.showErrorMessage(
      'Demantoid: Could not find `dm` compiler. Build it with `cargo build --release --bin dm` or set `demantoid.compilerPath`.'
    );
    return;
  }

  const cwd = getWorkspaceRoot(doc.uri) || path.dirname(doc.fileName);
  if (!runTerminal || runTerminal.exitStatus !== undefined) {
    runTerminal = vscode.window.createTerminal({ name: 'Demantoid', cwd });
  }
  runTerminal.show(true);
  const cmdPrefix = process.platform === 'win32' && !(vscode.env.shell || '').toLowerCase().includes('cmd') ? '& ' : '';
  runTerminal.sendText(`${cmdPrefix}${shellQuote(dmPath)} run ${shellQuote(doc.fileName)}`);
}

// ---------------------------------------------------------------------------
// Zero-Dependency Stdio JSON-RPC 2.0 Language Server Protocol (LSP) Client
// ---------------------------------------------------------------------------

class DemantoidLspClient {
  /**
   * @param {string} dmPath
   * @param {string | undefined} workspaceRoot
   * @param {vscode.DiagnosticCollection} diagnostics
   * @param {vscode.OutputChannel} logChannel
   * @param {(state: string, tooltip?: string) => void} onStateChange
   */
  constructor(dmPath, workspaceRoot, diagnostics, logChannel, onStateChange) {
    this.dmPath = dmPath;
    this.workspaceRoot = workspaceRoot;
    this.diagnostics = diagnostics;
    this.logChannel = logChannel;
    this.onStateChange = onStateChange;

    /** @type {cp.ChildProcess | null} */
    this.proc = null;
    /** @type {Buffer} */
    this.recvBuf = Buffer.alloc(0);
    this.nextId = 1;
    /** @type {Map<number, { resolve: Function, reject: Function, method: string, timer: NodeJS.Timeout }>} */
    this.pending = new Map();
    /** @type {Set<string>} */
    this.openedUris = new Set();
    this.ready = false;
    this.stopping = false;
    this.serverCapabilities = {};
    this.stderrTail = '';
  }

  /**
   * @param {string} msg
   */
  log(msg) {
    this.logChannel.appendLine(`[${new Date().toISOString()}] ${msg}`);
  }

  async start() {
    if (this.proc) return;
    this.stopping = false;
    this.ready = false;
    this.stderrTail = '';
    this.onStateChange('starting', `Starting ${this.dmPath} lsp...`);
    this.log(`Spawning: ${this.dmPath} lsp (cwd=${this.workspaceRoot || process.cwd()})`);

    try {
      this.proc = cp.spawn(this.dmPath, ['lsp'], {
        cwd: this.workspaceRoot || process.cwd(),
        stdio: ['pipe', 'pipe', 'pipe'],
      });
    } catch (err) {
      this.log(`Spawn failed: ${err.message}`);
      this.onStateChange('error', `Failed to start dm lsp: ${err.message}`);
      return;
    }

    this.proc.stdout.on('data', (chunk) => this._onStdoutData(chunk));
    this.proc.stderr.on('data', (chunk) => {
      const text = chunk.toString('utf8');
      this.stderrTail = (this.stderrTail + text).slice(-2048);
      this.log(`[stderr] ${text.trimEnd()}`);
    });

    this.proc.on('error', (err) => {
      this.log(`Process error: ${err.message}`);
      this._handleExit(-1, err.message);
    });

    this.proc.on('exit', (code, signal) => {
      this.log(`Process exited (code=${code}, signal=${signal})`);
      this._handleExit(code, signal);
    });

    const rootUri = this.workspaceRoot ? vscode.Uri.file(this.workspaceRoot).toString() : null;
    const workspaceFolders = (vscode.workspace.workspaceFolders || []).map((f) => ({
      uri: f.uri.toString(),
      name: f.name,
    }));

    try {
      const initResult = await this.sendRequest('initialize', {
        processId: process.pid,
        clientInfo: { name: 'demantoid-vscode', version: '0.1.0' },
        rootPath: this.workspaceRoot || null,
        rootUri,
        workspaceFolders: workspaceFolders.length > 0 ? workspaceFolders : null,
        capabilities: {
          workspace: {
            workspaceFolders: true,
          },
          textDocument: {
            synchronization: {
              dynamicRegistration: false,
              willSave: false,
              willSaveWaitUntil: false,
              didSave: true,
            },
            publishDiagnostics: {
              relatedInformation: true,
            },
            hover: {
              dynamicRegistration: false,
              contentFormat: ['markdown', 'plaintext'],
            },
            completion: {
              dynamicRegistration: false,
              completionItem: {
                snippetSupport: true,
                documentationFormat: ['markdown', 'plaintext'],
              },
            },
            definition: {
              dynamicRegistration: false,
              linkSupport: true,
            },
          },
        },
      }, 10000);

      if (this.stopping || !this.proc) return;

      this.serverCapabilities = (initResult && initResult.capabilities) || {};
      this.sendNotification('initialized', {});
      this.ready = true;
      this.onStateChange('ready', `Demantoid LSP active (${this.dmPath} lsp)`);
      this.log(`LSP initialized. Server capabilities: ${JSON.stringify(this.serverCapabilities)}`);

      // Synchronize all currently open Demantoid documents
      for (const doc of vscode.workspace.textDocuments) {
        if (isDemantoidDocument(doc)) {
          this.didOpen(doc);
        }
      }
    } catch (err) {
      if (!this.stopping) {
        const unsupported = this.stderrTail.includes('unknown subcommand');
        if (unsupported) {
          this.log('Current `dm` binary does not implement `dm lsp` yet; LSP features standby.');
          this.onStateChange('standby', '`dm lsp` not available in current compiler binary');
        } else {
          this.log(`LSP initialize failed: ${err.message}`);
          this.onStateChange('error', `LSP init failed: ${err.message}`);
        }
      }
    }
  }

  async stop() {
    this.stopping = true;
    this.ready = false;
    this.openedUris.clear();
    this.diagnostics.clear();

    if (this.proc) {
      const p = this.proc;
      try {
        await this.sendRequest('shutdown', null, 1500).catch(() => {});
        this.sendNotification('exit', null);
      } catch {
        // Ignore shutdown errors
      }
      setTimeout(() => {
        try {
          if (!p.killed) p.kill();
        } catch {
          // Ignore
        }
      }, 300);
      this.proc = null;
    }

    for (const [, entry] of this.pending) {
      clearTimeout(entry.timer);
      entry.reject(new Error('LSP client stopped'));
    }
    this.pending.clear();
    this.recvBuf = Buffer.alloc(0);
    this.onStateChange('stopped', 'Demantoid LSP stopped');
  }

  /**
   * @param {number | null} code
   * @param {string | null} signal
   */
  _handleExit(code, signal) {
    this.proc = null;
    this.ready = false;
    this.openedUris.clear();
    for (const [, entry] of this.pending) {
      clearTimeout(entry.timer);
      entry.reject(new Error(`LSP server exited (code=${code}, signal=${signal})`));
    }
    this.pending.clear();

    if (!this.stopping) {
      const unsupported = this.stderrTail.includes('unknown subcommand');
      if (unsupported) {
        this.onStateChange('standby', '`dm lsp` not available in current compiler binary');
      } else {
        this.onStateChange('stopped', `Demantoid LSP exited (code=${code})`);
      }
    }
  }

  /**
   * Write a JSON-RPC 2.0 message with byte-accurate Content-Length header.
   * @param {object} payload
   */
  _writeMessage(payload) {
    if (!this.proc || !this.proc.stdin || !this.proc.stdin.writable) return;
    const json = JSON.stringify(payload);
    const bodyBytes = Buffer.from(json, 'utf8');
    const header = Buffer.from(`Content-Length: ${bodyBytes.length}\r\n\r\n`, 'ascii');
    try {
      this.proc.stdin.write(Buffer.concat([header, bodyBytes]));
    } catch (err) {
      this.log(`Write error: ${err.message}`);
    }
  }

  /**
   * @param {string} method
   * @param {any} params
   * @param {number} [timeoutMs]
   * @returns {Promise<any>}
   */
  sendRequest(method, params, timeoutMs = 5000) {
    if (!this.proc) {
      return Promise.reject(new Error('LSP server not running'));
    }
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`LSP request '${method}' timed out after ${timeoutMs}ms`));
      }, timeoutMs);

      this.pending.set(id, { resolve, reject, method, timer });
      this._writeMessage({ jsonrpc: '2.0', id, method, params });
    });
  }

  /**
   * @param {string} method
   * @param {any} params
   */
  sendNotification(method, params) {
    if (!this.proc) return;
    this._writeMessage({ jsonrpc: '2.0', method, params });
  }

  /**
   * Byte-accurate JSON-RPC Content-Length stream framing parser.
   * @param {Buffer} chunk
   */
  _onStdoutData(chunk) {
    this.recvBuf = Buffer.concat([this.recvBuf, chunk]);

    while (true) {
      const headerEnd = this.recvBuf.indexOf('\r\n\r\n');
      if (headerEnd === -1) return;

      const headerStr = this.recvBuf.slice(0, headerEnd).toString('ascii');
      let contentLength = -1;
      for (const line of headerStr.split('\r\n')) {
        const match = /^content-length:\s*(\d+)$/i.exec(line.trim());
        if (match) {
          contentLength = parseInt(match[1], 10);
          break;
        }
      }

      if (contentLength < 0) {
        this.log(`Malformed LSP header (missing Content-Length): ${headerStr}`);
        this.recvBuf = this.recvBuf.slice(headerEnd + 4);
        continue;
      }

      const messageEnd = headerEnd + 4 + contentLength;
      if (this.recvBuf.length < messageEnd) {
        return; // Wait for more bytes
      }

      const bodyStr = this.recvBuf.slice(headerEnd + 4, messageEnd).toString('utf8');
      this.recvBuf = this.recvBuf.slice(messageEnd);

      try {
        const msg = JSON.parse(bodyStr);
        this._handleMessage(msg);
      } catch (err) {
        this.log(`JSON parse error: ${err.message}`);
      }
    }
  }

  /**
   * @param {any} msg
   */
  _handleMessage(msg) {
    // Response to a client request
    if (msg.id !== undefined && msg.method === undefined) {
      const pending = this.pending.get(msg.id);
      if (!pending) return;
      this.pending.delete(msg.id);
      clearTimeout(pending.timer);
      if (msg.error) {
        pending.reject(new Error(msg.error.message || JSON.stringify(msg.error)));
      } else {
        pending.resolve(msg.result);
      }
      return;
    }

    // Server-to-client request (respond cleanly so server doesn't stall)
    if (msg.id !== undefined && msg.method !== undefined) {
      this._writeMessage({ jsonrpc: '2.0', id: msg.id, result: null });
      return;
    }

    // Server notification
    if (msg.method === 'textDocument/publishDiagnostics' && msg.params) {
      this._handlePublishDiagnostics(msg.params);
    } else if (msg.method === 'window/logMessage' && msg.params) {
      this.log(`[server] ${msg.params.message}`);
    } else if (msg.method === 'window/showMessage' && msg.params) {
      const text = msg.params.message || '';
      if (msg.params.type === 1) vscode.window.showErrorMessage(`Demantoid: ${text}`);
      else if (msg.params.type === 2) vscode.window.showWarningMessage(`Demantoid: ${text}`);
      else vscode.window.showInformationMessage(`Demantoid: ${text}`);
    }
  }

  /**
   * @param {{ uri: string, diagnostics: Array<any> }} params
   */
  _handlePublishDiagnostics(params) {
    if (!params || !params.uri) return;
    const uri = vscode.Uri.parse(params.uri);
    const items = (params.diagnostics || []).map((d) => {
      const range = lspRangeToVsCode(d.range);
      const severity = lspSeverityToVsCode(d.severity);
      const diag = new vscode.Diagnostic(range, d.message || '', severity);
      if (d.source) diag.source = d.source;
      else diag.source = 'demantoid';
      if (d.code !== undefined) diag.code = d.code;
      return diag;
    });
    this.diagnostics.set(uri, items);
  }

  // --- Document Synchronization ---

  /** @param {vscode.TextDocument} doc */
  didOpen(doc) {
    if (!this.ready || !isDemantoidDocument(doc)) return;
    const uri = doc.uri.toString();
    if (this.openedUris.has(uri)) return;
    this.openedUris.add(uri);
    this.sendNotification('textDocument/didOpen', {
      textDocument: {
        uri,
        languageId: LANGUAGE_ID,
        version: doc.version,
        text: doc.getText(),
      },
    });
  }

  /** @param {vscode.TextDocumentChangeEvent} event */
  didChange(event) {
    const doc = event.document;
    if (!this.ready || !isDemantoidDocument(doc)) return;
    const uri = doc.uri.toString();
    if (!this.openedUris.has(uri)) {
      this.didOpen(doc);
      return;
    }
    this.sendNotification('textDocument/didChange', {
      textDocument: { uri, version: doc.version },
      contentChanges: [{ text: doc.getText() }],
    });
  }

  /** @param {vscode.TextDocument} doc */
  didSave(doc) {
    if (!this.ready || !isDemantoidDocument(doc)) return;
    this.sendNotification('textDocument/didSave', {
      textDocument: { uri: doc.uri.toString() },
      text: doc.getText(),
    });
  }

  /** @param {vscode.TextDocument} doc */
  didClose(doc) {
    if (!isDemantoidDocument(doc)) return;
    const uri = doc.uri.toString();
    this.diagnostics.delete(doc.uri);
    if (!this.ready || !this.openedUris.has(uri)) return;
    this.openedUris.delete(uri);
    this.sendNotification('textDocument/didClose', {
      textDocument: { uri },
    });
  }

  // --- LSP Feature Requests ---

  /**
   * @param {vscode.TextDocument} doc
   * @param {vscode.Position} pos
   * @returns {Promise<vscode.Hover | null>}
   */
  async provideHover(doc, pos) {
    if (!this.ready) return null;
    try {
      const res = await this.sendRequest('textDocument/hover', {
        textDocument: { uri: doc.uri.toString() },
        position: { line: pos.line, character: pos.character },
      });
      if (!res || !res.contents) return null;
      const contents = convertHoverContents(res.contents);
      if (contents.length === 0) return null;
      const range = res.range ? lspRangeToVsCode(res.range) : undefined;
      return new vscode.Hover(contents, range);
    } catch {
      return null;
    }
  }

  /**
   * @param {vscode.TextDocument} doc
   * @param {vscode.Position} pos
   * @returns {Promise<vscode.CompletionItem[] | null>}
   */
  async provideCompletionItems(doc, pos) {
    if (!this.ready) return null;
    try {
      const res = await this.sendRequest('textDocument/completion', {
        textDocument: { uri: doc.uri.toString() },
        position: { line: pos.line, character: pos.character },
      });
      if (!res) return null;
      const rawItems = Array.isArray(res) ? res : Array.isArray(res.items) ? res.items : [];
      return rawItems.map((item) => {
        const ci = new vscode.CompletionItem(item.label, lspCompletionKindToVsCode(item.kind));
        if (item.detail) ci.detail = item.detail;
        if (item.documentation) {
          ci.documentation =
            typeof item.documentation === 'string'
              ? item.documentation
              : new vscode.MarkdownString(item.documentation.value || '');
        }
        if (item.insertText) {
          ci.insertText =
            item.insertTextFormat === 2
              ? new vscode.SnippetString(item.insertText)
              : item.insertText;
        }
        if (item.sortText) ci.sortText = item.sortText;
        if (item.filterText) ci.filterText = item.filterText;
        return ci;
      });
    } catch {
      return null;
    }
  }

  /**
   * @param {vscode.TextDocument} doc
   * @param {vscode.Position} pos
   * @returns {Promise<vscode.Location | vscode.Location[] | vscode.LocationLink[] | null>}
   */
  async provideDefinition(doc, pos) {
    if (!this.ready) return null;
    try {
      const res = await this.sendRequest('textDocument/definition', {
        textDocument: { uri: doc.uri.toString() },
        position: { line: pos.line, character: pos.character },
      });
      if (!res) return null;
      const list = Array.isArray(res) ? res : [res];
      const locations = [];
      for (const item of list) {
        if (item && item.targetUri) {
          locations.push({
            originSelectionRange: item.originSelectionRange
              ? lspRangeToVsCode(item.originSelectionRange)
              : undefined,
            targetUri: vscode.Uri.parse(item.targetUri),
            targetRange: lspRangeToVsCode(item.targetRange),
            targetSelectionRange: item.targetSelectionRange
              ? lspRangeToVsCode(item.targetSelectionRange)
              : undefined,
          });
        } else if (item && item.uri && item.range) {
          locations.push(new vscode.Location(vscode.Uri.parse(item.uri), lspRangeToVsCode(item.range)));
        }
      }
      return locations.length > 0 ? locations : null;
    } catch {
      return null;
    }
  }
}

// ---------------------------------------------------------------------------
// LSP <-> VS Code Conversion Helpers
// ---------------------------------------------------------------------------

/** @param {vscode.TextDocument} doc */
function isDemantoidDocument(doc) {
  return doc && doc.languageId === LANGUAGE_ID && (doc.uri.scheme === 'file' || doc.uri.scheme === 'untitled');
}

/** @param {any} r */
function lspRangeToVsCode(r) {
  if (!r || !r.start || !r.end) {
    return new vscode.Range(0, 0, 0, 0);
  }
  return new vscode.Range(
    new vscode.Position(Math.max(0, r.start.line || 0), Math.max(0, r.start.character || 0)),
    new vscode.Position(Math.max(0, r.end.line || 0), Math.max(0, r.end.character || 0))
  );
}

/** @param {number | undefined} sev */
function lspSeverityToVsCode(sev) {
  switch (sev) {
    case 1: return vscode.DiagnosticSeverity.Error;
    case 2: return vscode.DiagnosticSeverity.Warning;
    case 3: return vscode.DiagnosticSeverity.Information;
    case 4: return vscode.DiagnosticSeverity.Hint;
    default: return vscode.DiagnosticSeverity.Error;
  }
}

/** @param {number | undefined} kind */
function lspCompletionKindToVsCode(kind) {
  const map = {
    1: vscode.CompletionItemKind.Text,
    2: vscode.CompletionItemKind.Method,
    3: vscode.CompletionItemKind.Function,
    4: vscode.CompletionItemKind.Constructor,
    5: vscode.CompletionItemKind.Field,
    6: vscode.CompletionItemKind.Variable,
    7: vscode.CompletionItemKind.Class,
    8: vscode.CompletionItemKind.Interface,
    9: vscode.CompletionItemKind.Module,
    10: vscode.CompletionItemKind.Property,
    11: vscode.CompletionItemKind.Unit,
    12: vscode.CompletionItemKind.Value,
    13: vscode.CompletionItemKind.Enum,
    14: vscode.CompletionItemKind.Keyword,
    15: vscode.CompletionItemKind.Snippet,
    16: vscode.CompletionItemKind.Color,
    17: vscode.CompletionItemKind.File,
    18: vscode.CompletionItemKind.Reference,
    19: vscode.CompletionItemKind.Folder,
    20: vscode.CompletionItemKind.EnumMember,
    21: vscode.CompletionItemKind.Constant,
    22: vscode.CompletionItemKind.Struct,
    23: vscode.CompletionItemKind.Event,
    24: vscode.CompletionItemKind.Operator,
    25: vscode.CompletionItemKind.TypeParameter,
  };
  return map[kind] ?? vscode.CompletionItemKind.Text;
}

/**
 * @param {any} contents
 * @returns {vscode.MarkdownString[]}
 */
function convertHoverContents(contents) {
  const out = [];
  const list = Array.isArray(contents) ? contents : [contents];
  for (const item of list) {
    if (!item) continue;
    if (typeof item === 'string') {
      out.push(new vscode.MarkdownString(item));
    } else if (typeof item.value === 'string' && item.kind) {
      out.push(new vscode.MarkdownString(item.value));
    } else if (typeof item.value === 'string' && item.language) {
      const md = new vscode.MarkdownString();
      md.appendCodeblock(item.value, item.language);
      out.push(md);
    }
  }
  return out;
}

/**
 * @param {string} state
 * @param {string} [tooltip]
 */
function updateStatusBar(state, tooltip) {
  if (!statusBarItem) return;
  switch (state) {
    case 'ready':
      statusBarItem.text = '$(sparkle) Demantoid LSP';
      break;
    case 'starting':
      statusBarItem.text = '$(sync~spin) Demantoid LSP';
      break;
    case 'standby':
      statusBarItem.text = '$(circle-outline) Demantoid';
      break;
    case 'error':
      statusBarItem.text = '$(warning) Demantoid LSP';
      break;
    default:
      statusBarItem.text = '$(circle-slash) Demantoid';
      break;
  }
  statusBarItem.tooltip = tooltip || 'Demantoid Language Extension';
  statusBarItem.show();
}

// ---------------------------------------------------------------------------
// Extension Lifecycle
// ---------------------------------------------------------------------------

/**
 * @param {vscode.ExtensionContext} context
 */
async function activate(context) {
  outputChannel = vscode.window.createOutputChannel('Demantoid');
  lspOutputChannel = vscode.window.createOutputChannel('Demantoid LSP');
  const diagnostics = vscode.languages.createDiagnosticCollection('demantoid');

  statusBarItem = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Right, 100);
  statusBarItem.command = 'demantoid.restartLsp';
  updateStatusBar('stopped', 'Demantoid Language Extension');

  context.subscriptions.push(outputChannel, lspOutputChannel, diagnostics, statusBarItem);

  let lspTransition = Promise.resolve();
  const startOrRestartLsp = () => {
    const run = async () => {
      if (lspClient) {
        const old = lspClient;
        lspClient = undefined;
        await old.stop();
      }

      const cfg = vscode.workspace.getConfiguration('demantoid');
      if (!cfg.get('enableLsp', true)) {
        updateStatusBar('stopped', 'Demantoid LSP disabled in settings');
        return;
      }

      const activeUri = vscode.window.activeTextEditor?.document?.uri;
      const dmPath = resolveCompilerPath(activeUri);
      if (!dmPath) {
        lspOutputChannel.appendLine(
          'Demantoid LSP: `dm` executable not found. Build with `cargo build --release --bin dm` or configure `demantoid.compilerPath`.'
        );
        updateStatusBar('standby', 'dm compiler not found (click to retry)');
        return;
      }

      const wsRoot = getWorkspaceRoot(activeUri);
      const nextClient = new DemantoidLspClient(dmPath, wsRoot, diagnostics, lspOutputChannel, updateStatusBar);
      lspClient = nextClient;
      await nextClient.start();
    };
    lspTransition = lspTransition.then(run, run);
    return lspTransition;
  };

  // Commands
  context.subscriptions.push(
    vscode.commands.registerCommand('demantoid.runFile', () => cmdRunFile()),
    vscode.commands.registerCommand('demantoid.verifyFile', () => runOutputCommand('verify', 'Verify Contracts')),
    vscode.commands.registerCommand('demantoid.auditFile', () => runOutputCommand('audit', 'Audit TCB')),
    vscode.commands.registerCommand('demantoid.restartLsp', () => startOrRestartLsp())
  );

  // LSP Providers (Hover, Completion, Go-to-Definition)
  const selector = { language: LANGUAGE_ID };
  context.subscriptions.push(
    vscode.languages.registerHoverProvider(selector, {
      provideHover(doc, pos) {
        return lspClient ? lspClient.provideHover(doc, pos) : null;
      },
    }),
    vscode.languages.registerCompletionItemProvider(
      selector,
      {
        provideCompletionItems(doc, pos) {
          return lspClient ? lspClient.provideCompletionItems(doc, pos) : null;
        },
      },
      '.',
      ':',
      '@'
    ),
    vscode.languages.registerDefinitionProvider(selector, {
      provideDefinition(doc, pos) {
        return lspClient ? lspClient.provideDefinition(doc, pos) : null;
      },
    })
  );

  // Document Sync Listeners
  context.subscriptions.push(
    vscode.workspace.onDidOpenTextDocument((doc) => lspClient && lspClient.didOpen(doc)),
    vscode.workspace.onDidChangeTextDocument((ev) => lspClient && lspClient.didChange(ev)),
    vscode.workspace.onDidSaveTextDocument((doc) => lspClient && lspClient.didSave(doc)),
    vscode.workspace.onDidCloseTextDocument((doc) => lspClient && lspClient.didClose(doc)),
    vscode.workspace.onDidChangeConfiguration((ev) => {
      if (
        ev.affectsConfiguration('demantoid.compilerPath') ||
        ev.affectsConfiguration('demantoid.enableLsp')
      ) {
        startOrRestartLsp();
      }
    }),
    vscode.window.onDidCloseTerminal((term) => {
      if (term === runTerminal) runTerminal = undefined;
    })
  );

  await startOrRestartLsp();
}

async function deactivate() {
  if (lspClient) {
    await lspClient.stop();
    lspClient = undefined;
  }
}

module.exports = {
  activate,
  deactivate,
};
