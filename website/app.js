/* ============================================================================
 * Demantoid Interactive Documentation & Tutorial Engine
 * Zero-dependency SPA reading window.DEMANTOID_GUIDE & window.DEMANTOID_STDLIB
 * ============================================================================ */
(function (global) {
  "use strict";

  var STORAGE_PROGRESS = "demantoid_docs_progress_v1";
  var STORAGE_THEME = "demantoid_docs_theme";

  var HL = global.DemantoidHighlighter || {
    highlight: function (s) { return escapeHtml(s); },
    escapeHtml: escapeHtml
  };

  function escapeHtml(str) {
    return String(str == null ? "" : str)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function normalizeText(str) {
    return String(str || "")
      .toLowerCase()
      .normalize("NFD")
      .replace(/[\u0300-\u036f]/g, "");
  }

  /* ==========================================================================
   * Graceful Fallback Data (used ONLY if data/guide.js or data/stdlib.js is absent)
   * ========================================================================== */
  var FALLBACK_CLI = [
    { cmd: "dm parse", usage: "dm parse <archivo.dm>...", summary: "Lexing, parsing y resumen del AST.", chapterSlug: "introduccion" },
    { cmd: "dm check", usage: "dm check <archivo.dm>...", summary: "Comprueba tipos, MVS, vistas, traits y reglas no_alloc.", chapterSlug: "introduccion" },
    { cmd: "dm verify", usage: "dm verify <archivo.dm> [--emit-cert dir] [--lock-specs f] [--check-lock f]", summary: "Demuestra contratos matemáticos con el verificador formal nativo (0 dependencias SMT).", chapterSlug: "verificacion" },
    { cmd: "dm build", usage: "dm build <archivo.dm> [-o out] [--verified] [-O0..-O3] [--opt-report] [--target ...]", summary: "Compila binario nativo vía LLVM 23 aprovechando pruebas formales.", chapterSlug: "optimizacion" },
    { cmd: "dm run", usage: "dm run <archivo.dm> [--verified] [-O0..-O3] [-- <args>...]", summary: "Compila nativamente con LLVM 23 y ejecuta de inmediato.", chapterSlug: "introduccion" },
    { cmd: "dm bench", usage: "dm bench <archivo.dm> [-O3] [--verified]", summary: "Ejecuta benchmarks nativos comparando perfiles de optimización.", chapterSlug: "optimizacion" },
    { cmd: "dm audit", usage: "dm audit <archivo.dm> [--json]", summary: "Genera el reporte TCB de bloques trusted, extern_spec y hashes SHA-256.", chapterSlug: "ffi" },
    { cmd: "dm fmt", usage: "dm fmt <archivo.dm>... [--check]", summary: "Formateador canónico estilo Ruby de 2 espacios.", chapterSlug: "tooling" },
    { cmd: "dm init", usage: "dm init <dir>", summary: "Inicializa un nuevo proyecto Demantoid (demantoid.toml, src/, tests/, specs/).", chapterSlug: "introduccion" },
    { cmd: "dm test", usage: "dm test [ruta]", summary: "Descubre y ejecuta nativamente los archivos *_test.dm.", chapterSlug: "tooling" },
    { cmd: "dm lsp", usage: "dm lsp", summary: "Inicia el Language Server stdio JSON-RPC 2.0 para editores e IDEs.", chapterSlug: "tooling" }
  ];

  var FALLBACK_GUIDE = {
    meta: {
      version: "0.2.0",
      title: "Demantoid",
      tagline: "Ergonomía Ruby + TypeScript, memoria determinista sin GC, verificación formal nativa y rendimiento LLVM 23.",
      stats: [
        { value: "62", label: "Módulos std/" },
        { value: "319+", label: "Teoremas nativos" },
        { value: "0", label: "Dependencias SMT" },
        { value: "6", label: "Targets LLVM 23" }
      ]
    },
    cliCommands: FALLBACK_CLI,
    parts: [
      { id: "fundamentos", title: "Parte I · Fundamentos" }
    ],
    chapters: [
      {
        slug: "introduccion",
        part: "fundamentos",
        number: 1,
        title: "Vista Previa del Tutorial de Demantoid",
        shortTitle: "Introducción",
        level: "Básico",
        readMinutes: 3,
        summary: "El archivo `website/data/guide.js` aún no está cargado en esta rama. La interfaz funciona en modo vista previa y cargará automáticamente el contenido completo al fusionarse.",
        badges: ["Preview", "LLVM 23"],
        sections: [
          {
            id: "hola-demantoid",
            title: "Primer vistazo a Demantoid",
            blocks: [
              { type: "p", text: "Demantoid combina **ergonomía expresiva** (`def ... end`, `@campo`, `|>`, `match`) con **seguridad de memoria MVS + RAII** y **verificación formal nativa**." },
              {
                type: "code",
                lang: "dm",
                title: "transfer.dm",
                code: "type PositiveU64 = UInt64 where self > 0\n\nverified total def transfer!(mut from: Account, mut to: Account, amount: PositiveU64) -> Bool\n  requires from.balance >= amount\n  ensures  from.balance + to.balance == old(from.balance) + old(to.balance)\n\n  from.balance -= amount\n  to.balance   += amount\n  true\nend"
              },
              { type: "pipeline", title: "Pipeline: Verificador Formal → Optimizador LLVM 23" }
            ]
          }
        ],
        quiz: [
          {
            question: "¿Qué rango excluye el límite superior `n` en Demantoid?",
            options: ["0..n", "0..=n", "0...n", "0..<n"],
            answerIndex: 2,
            explanation: "En Demantoid, `0...n` es exclusivo `[0, n)` (estilo Ruby), mientras que `0..n` y `0..=n` son inclusivos `[0, n]`."
          }
        ]
      }
    ]
  };

  var FALLBACK_STDLIB = {
    domains: [
      { id: "root", label: "Root", prefix: "std", description: "Módulos raíz y preludio" },
      { id: "core", label: "std.core.*", prefix: "std.core", description: "Núcleo bare-metal no_alloc", noAlloc: true },
      { id: "col", label: "std.col.*", prefix: "std.col", description: "Colecciones genéricas" },
      { id: "text", label: "std.text.*", prefix: "std.text", description: "Texto, formato y Unicode" },
      { id: "io", label: "std.io.*", prefix: "std.io", description: "Entrada/salida y streams" },
      { id: "os", label: "std.os.*", prefix: "std.os", description: "Sistema operativo y procesos" },
      { id: "sync", label: "std.sync.*", prefix: "std.sync", description: "Concurrencia estructurada" },
      { id: "crypto", label: "std.crypto.*", prefix: "std.crypto", description: "Criptografía y TLS" },
      { id: "net", label: "std.net.*", prefix: "std.net", description: "Red, HTTP y sockets" },
      { id: "data", label: "std.data.*", prefix: "std.data", description: "JSON, CSV, TOML y SQLite" },
      { id: "math", label: "std.math.*", prefix: "std.math", description: "Matemática y estadística" }
    ],
    modules: [
      {
        name: "std.core.bits",
        domain: "core",
        sourceFile: "std/core/bits.dm",
        noAlloc: true,
        verified: true,
        summary: "Módulo de ejemplo en modo vista previa (`website/data/stdlib.js` pendiente de fusión).",
        types: [],
        functions: ["popcount_u64", "clz_u64", "rotl_u64"],
        snippet: "import std.core.bits\n\nval = bits.popcount_u64(0xFF_u64)"
      }
    ]
  };

  var hasRealGuide = Boolean(global.DEMANTOID_GUIDE && Array.isArray(global.DEMANTOID_GUIDE.chapters) && global.DEMANTOID_GUIDE.chapters.length > 0);
  var hasRealStdlib = Boolean(global.DEMANTOID_STDLIB && Array.isArray(global.DEMANTOID_STDLIB.modules) && global.DEMANTOID_STDLIB.modules.length > 0);

  var GUIDE = hasRealGuide ? global.DEMANTOID_GUIDE : FALLBACK_GUIDE;
  var STDLIB = hasRealStdlib ? global.DEMANTOID_STDLIB : FALLBACK_STDLIB;

  var CLI_COMMANDS = (GUIDE.cliCommands && GUIDE.cliCommands.length) ? GUIDE.cliCommands : FALLBACK_CLI;

  /* ==========================================================================
   * Interactive Verifier -> LLVM 23 Optimizer Pipeline Data
   * ========================================================================== */
  var PIPELINE_PRESETS = [
    {
      id: "all",
      label: "Flujo completo",
      stages: [
        {
          step: "01 · Fuente .dm",
          name: "Contratos & MVS",
          sub: "requires, ensures, invariant, total, mut exclusivo, no_alloc",
          detailTitle: "Propiedades declaradas en Demantoid",
          detailText: "El código expresa pre/post-condiciones matemáticas, invariantes de struct/bucle, terminación garantizada (`total`), exclusividad mutable (`mut`) y ausencia de heap (`no_alloc`).",
          tags: ["requires", "ensures", "total", "mut (MVS)", "no_alloc"],
          lang: "dm",
          code: "verified total def clamp_pct(x: Int64) -> res: Int64\n  requires 0 <= x && x <= 10_000\n  ensures  0 <= res && res <= 100\n\n  x / 100\nend"
        },
        {
          step: "02 · Verificación",
          name: "demantoid-verify",
          sub: "LIA/GMI, arrays ROW, ADTs, while/forall en Rust puro",
          detailTitle: "Pruebas matemáticas sin solver externo",
          detailText: "El verificador nativo traduce el cuerpo a VIR funcional puro y demuestra cada obligación (división segura, rangos, invariantes y terminación). Si falla, emite un contraejemplo concreto.",
          tags: ["0 deps SMT", "LIA + GMI", "ROW Arrays", "Contraejemplos"],
          lang: "bash",
          code: "$ dm verify clamp.dm --emit-cert certs/\n✓ clamp_pct [verified, total] (1.4 ms)\n  proved: divisor != 0, 0 <= res <= 100"
        },
        {
          step: "03 · LLVM 23 IR",
          name: "demantoid-opt → IR",
          sub: "@llvm.assume, range, willreturn, noalias, nofree, nsw/nuw",
          detailTitle: "Hechos probados inyectados como metadatos LLVM 23",
          detailText: "Solo sobre funciones verificadas y expresiones puras sin traps, el compilador baja los hechos demostrados a atributos estándar de LLVM 23 para desbloquear pases agresivos sin UB.",
          tags: ["@llvm.assume", "range(i64 0, 101)", "willreturn", "noalias", "nofree"],
          lang: "llvm",
          code: "define i64 @clamp_pct(i64 range(i64 0, 10001) %x)\n       local_unnamed_addr #0 { ; willreturn nofree memory(none)\n  %ok = icmp ule i64 %x, 10000\n  call void @llvm.assume(i1 %ok)\n  %q = udiv i64 %x, 100\n  ret i64 %q\n}"
        },
        {
          step: "04 · Binario Nativo",
          name: "Código Máquina -O3",
          sub: "Sin bounds checks redundantes, SIMD y branches muertos borrados",
          detailTitle: "Rendimiento C/Rust con garantías matemáticas",
          detailText: "Con `--verified -O3`, LLVM elimina comprobaciones imposibles, reemplaza divisiones por multiplicación recíproca, vectoriza bucles con `noalias` y genera binarios nativos para 6 arquitecturas.",
          tags: ["x86_64 / arm64", "SIMD", "Zero bounds-checks", "--opt-report"],
          lang: "bash",
          code: "$ dm build clamp.dm --verified -O3 --opt-report\n[opt] clamp_pct: +assume(1) +range(2) +willreturn +nofree\n[opt] runtime contract checks elided: 2/2"
        }
      ]
    },
    {
      id: "requires",
      label: "requires / where",
      focusStage: 2,
      override: {
        detailTitle: "requires + tipos where → @llvm.assume + range(iN lo, hi)",
        detailText: "Las precondiciones puras y tipos de refinamiento (`where self > 0`) alimentan `range(...)` y `@llvm.assume` en LLVM 23, permitiendo podar ramas muertas y comprobaciones de desbordamiento.",
        tags: ["@llvm.assume", "range(i64 1, ...)", "nsw / nuw", "Dead Branch Elision"],
        lang: "llvm",
        code: "; Desde: requires 1 <= n && n <= 1024\n%c1 = icmp sge i64 %n, 1\n%c2 = icmp sle i64 %n, 1024\n%ok = and i1 %c1, %c2\ncall void @llvm.assume(i1 %ok)"
      }
    },
    {
      id: "total",
      label: "total + pure",
      focusStage: 2,
      override: {
        detailTitle: "total / pure → willreturn + memory(none) / memory(read)",
        detailText: "Una función `verified total` garantiza terminación sin traps (`willreturn`). Si además es pura, LLVM recibe `memory(none)` o `memory(read)` para hoisting, CSE y licm en bucles.",
        tags: ["willreturn", "nounwind", "memory(none)", "Loop Hoisting"],
        lang: "llvm",
        code: "define i64 @compute_fee(i64 %amt, i64 range(i64 0, 10001) %bps)\n       #0 ; willreturn nounwind memory(none)\n{\n  ; seguro para mover fuera de bucles y eliminar si no se usa\n}"
      }
    },
    {
      id: "mvs",
      label: "MVS (mut)",
      focusStage: 2,
      override: {
        detailTitle: "MVS exclusivo → noalias + nonnull + dereferenceable + readonly",
        detailText: "Mutable Value Semantics prohíbe en compilación el aliasing entre parámetros `mut` y referencias inmutables. LLVM recibe `noalias` y `readonly`, habilitando vectorización SIMD automática.",
        tags: ["noalias", "nonnull", "dereferenceable(N)", "readonly", "SIMD"],
        lang: "llvm",
        code: "define void @transfer(ptr noalias nonnull dereferenceable(24) %from,\n                      ptr noalias nonnull dereferenceable(24) %to,\n                      i64 range(i64 1, 0) %amount)"
      }
    },
    {
      id: "no_alloc",
      label: "no_alloc",
      focusStage: 2,
      override: {
        detailTitle: "no_alloc → nofree + ejecución bare-metal determinista",
        detailText: "Los módulos y funciones `no_alloc` garantizan cero asignaciones dinámicas ni `free`. LLVM aprovecha `nofree` para mantener punteros válidos a través de llamadas sin recargar memoria.",
        tags: ["nofree", "Bare-metal", "std.core.*", "Zero heap"],
        lang: "llvm",
        code: "define void @uart_push(ptr noalias nonnull %ring, i8 %byte)\n       #1 ; nofree willreturn nounwind"
      }
    }
  ];

  /* ==========================================================================
   * State & LocalStorage Persistence
   * ========================================================================== */
  var state = {
    route: { view: "home", param: "", anchor: "" },
    progress: loadProgress(),
    stdlibFilter: {
      query: "",
      domain: "all",
      onlyNoAlloc: false,
      onlyVerified: false,
      expanded: new Set()
    },
    pipeline: {
      preset: "all",
      stageIdx: 0
    },
    search: {
      open: false,
      query: "",
      selectedIndex: 0,
      results: []
    },
    drawerOpen: false
  };

  function loadProgress() {
    var empty = { completed: [], quizzes: {} };
    try {
      var raw = localStorage.getItem(STORAGE_PROGRESS);
      if (!raw) return empty;
      var parsed = JSON.parse(raw);
      return {
        completed: Array.isArray(parsed.completed) ? parsed.completed : [],
        quizzes: parsed.quizzes && typeof parsed.quizzes === "object" ? parsed.quizzes : {}
      };
    } catch (e) {
      return empty;
    }
  }

  function saveProgress() {
    try {
      localStorage.setItem(STORAGE_PROGRESS, JSON.stringify(state.progress));
    } catch (e) {}
    updateProgressUI();
  }

  function isChapterCompleted(slug) {
    return state.progress.completed.indexOf(slug) !== -1;
  }

  function toggleChapterCompleted(slug) {
    var idx = state.progress.completed.indexOf(slug);
    if (idx === -1) {
      state.progress.completed.push(slug);
      showToast("Capítulo marcado como completado");
    } else {
      state.progress.completed.splice(idx, 1);
      showToast("Capítulo marcado como pendiente");
    }
    saveProgress();
  }

  function getProgressStats() {
    var chapters = GUIDE.chapters || [];
    var total = chapters.length;
    var validSet = new Set(chapters.map(function (c) { return c.slug; }));
    var done = state.progress.completed.filter(function (s) { return validSet.has(s); }).length;
    var pct = total > 0 ? Math.round((done / total) * 100) : 0;
    return { done: done, total: total, pct: pct };
  }

  function updateProgressUI() {
    var stats = getProgressStats();
    var pillText = document.getElementById("header-progress-text");
    if (pillText) {
      pillText.textContent = stats.done + "/" + stats.total + " lecciones";
    }
    var fill = document.getElementById("sidebar-progress-fill");
    var pctEl = document.getElementById("sidebar-progress-pct");
    if (fill) fill.style.width = stats.pct + "%";
    if (pctEl) pctEl.textContent = stats.pct + "%";
  }

  /* ==========================================================================
   * Theme Management
   * ========================================================================== */
  function syncThemeIcons() {
    var theme = document.documentElement.getAttribute("data-theme") || "dark";
    var sun = document.getElementById("theme-icon-sun");
    var moon = document.getElementById("theme-icon-moon");
    if (sun && moon) {
      sun.style.display = theme === "dark" ? "block" : "none";
      moon.style.display = theme === "light" ? "block" : "none";
    }
  }

  function toggleTheme() {
    var current = document.documentElement.getAttribute("data-theme") || "dark";
    var next = current === "dark" ? "light" : "dark";
    document.documentElement.setAttribute("data-theme", next);
    try { localStorage.setItem(STORAGE_THEME, next); } catch (e) {}
    syncThemeIcons();
  }

  /* ==========================================================================
   * Safe Inline Markdown & Block Renderers
   * ========================================================================== */
  function stripInlineMarkdown(text) {
    return String(text == null ? "" : text)
      .replace(/`([^`]+)`/g, "$1")
      .replace(/\[([^\]]+)\]\(([^)]+)\)/g, "$1")
      .replace(/\*\*([^*]+)\*\*/g, "$1")
      .replace(/(^|[^*])\*([^*\n]+)\*/g, "$1$2");
  }

  function renderInlineMarkdown(text, opts) {
    if (text == null) return "";
    var noLinks = Boolean(opts && opts.noLinks);
    // Protect inline code spans first so bold/italic don't alter code inside backticks
    var codeSlots = [];
    var escaped = escapeHtml(String(text));
    escaped = escaped.replace(/`([^`]+)`/g, function (_, code) {
      var token = "@@CODE" + codeSlots.length + "@@";
      codeSlots.push('<code class="inline-code">' + code + "</code>");
      return token;
    });
    // Links: [label](href) — allow only safe hash/http/https URLs (strip link wrapper if inside <a>/<button>)
    escaped = escaped.replace(/\[([^\]]+)\]\(([^)]+)\)/g, function (_, label, href) {
      if (noLinks) return label;
      var trimmed = href.trim();
      var isSafe = trimmed.startsWith("#") || trimmed.startsWith("https://") || trimmed.startsWith("http://");
      if (!isSafe) return label;
      var external = trimmed.startsWith("http") ? ' target="_blank" rel="noopener noreferrer"' : "";
      return '<a href="' + trimmed + '"' + external + ">" + label + "</a>";
    });
    // Bold **text**
    escaped = escaped.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
    // Italic *text*
    escaped = escaped.replace(/(^|[^*])\*([^*\n]+)\*/g, "$1<em>$2</em>");
    // Restore inline code
    escaped = escaped.replace(/@@CODE(\d+)@@/g, function (_, idx) {
      return codeSlots[Number(idx)] || "";
    });
    return escaped;
  }

  function encodeCopyPayload(code) {
    return encodeURIComponent(String(code || ""));
  }

  function renderCodeBlock(opts) {
    var lang = (opts.lang || "dm").toLowerCase();
    var title = opts.title || (lang === "dm" ? "ejemplo.dm" : lang);
    var highlighted = HL.highlight(opts.code || "", lang);
    var langLabel = lang === "dm" ? "Demantoid" : lang.toUpperCase();
    var html = '<div class="code-card">';
    html += '<div class="code-header">';
    html += '<div class="code-header-left">';
    html += '<span class="code-dots" aria-hidden="true"><span></span><span></span><span></span></span>';
    html += '<span class="code-title">' + renderInlineMarkdown(title, { noLinks: true }) + "</span>";
    html += '<span class="code-lang-tag">' + escapeHtml(langLabel) + "</span>";
    html += "</div>";
    html += '<button type="button" class="copy-btn" data-copy="' + encodeCopyPayload(opts.code) + '">';
    html += '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="9" y="9" width="13" height="13" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>';
    html += "<span>Copiar</span></button>";
    html += "</div>";
    html += '<pre class="code-pre"><code>' + highlighted + "</code></pre>";
    if (opts.caption) {
      html += '<div class="code-caption">' + renderInlineMarkdown(opts.caption) + "</div>";
    }
    html += "</div>";
    return html;
  }

  function renderCallout(block) {
    var kind = block.kind || "info";
    var icons = {
      tip: "💡",
      verified: "✓",
      warning: "⚠",
      no_alloc: "◆",
      info: "ℹ"
    };
    var defaultTitles = {
      tip: "Consejo práctico",
      verified: "Garantía del Verificador Formal",
      warning: "Importante",
      no_alloc: "Modo Bare-Metal (no_alloc)",
      info: "Nota"
    };
    var icon = icons[kind] || "ℹ";
    var title = block.title || defaultTitles[kind] || "Nota";
    return (
      '<div class="callout callout-' + escapeHtml(kind) + '">' +
      '<div class="callout-header"><span>' + icon + "</span><span>" + renderInlineMarkdown(title, { noLinks: true }) + "</span></div>" +
      '<div class="callout-body">' + renderInlineMarkdown(block.text || "") + "</div>" +
      "</div>"
    );
  }

  function renderTable(block) {
    var headers = Array.isArray(block.headers) ? block.headers : [];
    var rows = Array.isArray(block.rows) ? block.rows : [];
    var html = '<div class="table-wrap">';
    if (block.caption) {
      html += '<div class="table-caption">' + renderInlineMarkdown(block.caption) + "</div>";
    }
    html += '<table class="doc-table">';
    if (headers.length) {
      html += "<thead><tr>" + headers.map(function (h) {
        return "<th>" + renderInlineMarkdown(h) + "</th>";
      }).join("") + "</tr></thead>";
    }
    html += "<tbody>";
    rows.forEach(function (row) {
      html += "<tr>" + (Array.isArray(row) ? row : []).map(function (cell) {
        return "<td>" + renderInlineMarkdown(cell) + "</td>";
      }).join("") + "</tr>";
    });
    html += "</tbody></table></div>";
    return html;
  }

  function renderPipelineWidget(title) {
    var preset = PIPELINE_PRESETS.find(function (p) { return p.id === state.pipeline.preset; }) || PIPELINE_PRESETS[0];
    var stages = PIPELINE_PRESETS[0].stages;
    var activeIdx = preset.id === "all" ? state.pipeline.stageIdx : (preset.focusStage != null ? preset.focusStage : 2);
    var activeStage = stages[activeIdx] || stages[0];
    var detail = preset.override || activeStage;

    var pipeTitle = title || "Pipeline Interactivo: Verificador Formal → Optimizador LLVM 23";
    var html = '<div class="pipeline-card" data-pipeline-root="true" data-pipeline-title="' + escapeHtml(pipeTitle) + '">';
    html += '<div class="pipeline-top">';
    html += '<h3 class="pipeline-title">';
    html += '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="var(--emerald-400)" stroke-width="2"><polygon points="12 2 22 8.5 18 22 6 22 2 8.5 12 2"/></svg>';
    html += "<span>" + renderInlineMarkdown(pipeTitle, { noLinks: true }) + "</span></h3>";
    html += '<div class="pipeline-filters">';
    PIPELINE_PRESETS.forEach(function (p) {
      html += '<button type="button" class="pipe-chip' + (p.id === state.pipeline.preset ? " active" : "") + '" data-pipe-preset="' + p.id + '">' + escapeHtml(p.label) + "</button>";
    });
    html += "</div></div>";

    html += '<div class="pipeline-stages">';
    stages.forEach(function (st, idx) {
      var isAct = idx === activeIdx;
      html += '<button type="button" class="pipe-stage' + (isAct ? " active" : "") + '" data-pipe-stage="' + idx + '">';
      html += '<div class="pipe-stage-step"><span>' + escapeHtml(st.step) + "</span><span>" + (idx < 3 ? "→" : "⚡") + "</span></div>";
      html += '<div class="pipe-stage-name">' + escapeHtml(st.name) + "</div>";
      html += '<div class="pipe-stage-sub">' + escapeHtml(st.sub) + "</div>";
      html += "</button>";
    });
    html += "</div>";

    html += '<div class="pipeline-detail">';
    html += '<div class="pipeline-detail-meta">';
    html += "<h4>" + escapeHtml(detail.detailTitle) + "</h4>";
    html += "<p>" + renderInlineMarkdown(detail.detailText) + "</p>";
    html += '<div class="pipeline-tags">' + (detail.tags || []).map(function (t) {
      return '<span class="badge badge-emerald">' + escapeHtml(t) + "</span>";
    }).join("") + "</div>";
    html += "</div>";
    html += '<pre class="pipeline-code-mini"><code>' + HL.highlight(detail.code, detail.lang || "dm") + "</code></pre>";
    html += "</div>";
    html += "</div>";
    return html;
  }

  function renderBlock(block) {
    if (!block || typeof block !== "object") return "";
    switch (block.type) {
      case "p":
        return "<p>" + renderInlineMarkdown(block.text) + "</p>";
      case "h3":
      case "subheading":
        return "<h3>" + renderInlineMarkdown(block.text || block.title || "") + "</h3>";
      case "list": {
        var tag = block.ordered ? "ol" : "ul";
        var items = Array.isArray(block.items) ? block.items : [];
        return "<" + tag + ">" + items.map(function (it) {
          return "<li>" + renderInlineMarkdown(it) + "</li>";
        }).join("") + "</" + tag + ">";
      }
      case "code":
        return renderCodeBlock(block);
      case "callout":
        return renderCallout(block);
      case "table":
        return renderTable(block);
      case "compare":
        return (
          '<div class="compare-grid">' +
          renderCodeBlock({ lang: block.leftLang || "dm", title: block.leftTitle || "Antes", code: block.leftCode || "" }) +
          renderCodeBlock({ lang: block.rightLang || "llvm", title: block.rightTitle || "Después", code: block.rightCode || "" }) +
          "</div>"
        );
      case "pipeline":
        return renderPipelineWidget(block.title);
      default:
        return block.text ? "<p>" + renderInlineMarkdown(block.text) + "</p>" : "";
    }
  }

  /* ==========================================================================
   * Quiz Renderer
   * ========================================================================== */
  function renderQuiz(chapter) {
    var items = Array.isArray(chapter.quiz) ? chapter.quiz : [];
    if (!items.length) return "";
    var letters = ["A", "B", "C", "D", "E"];
    var solvedCount = 0;
    items.forEach(function (q, idx) {
      var key = chapter.slug + ":" + idx;
      if (state.progress.quizzes[key] === q.answerIndex) solvedCount++;
    });

    var html = '<section class="quiz-box" id="mini-retos">';
    html += '<div class="quiz-header">';
    html += "<h3><span>✦</span><span>Mini-retos de comprobación</span></h3>";
    html += '<span class="quiz-score">' + solvedCount + "/" + items.length + " acertados</span>";
    html += "</div>";

    items.forEach(function (q, qIdx) {
      var key = chapter.slug + ":" + qIdx;
      var chosen = state.progress.quizzes[key];
      var hasAnswered = typeof chosen === "number";
      var isCorrect = hasAnswered && chosen === q.answerIndex;

      html += '<div class="quiz-item">';
      html += '<div class="quiz-question">' + (qIdx + 1) + ". " + renderInlineMarkdown(q.question) + "</div>";
      html += '<div class="quiz-options">';
      (q.options || []).forEach(function (opt, oIdx) {
        var cls = "quiz-opt";
        if (hasAnswered) {
          if (oIdx === q.answerIndex && (isCorrect || oIdx === chosen)) cls += " correct";
          else if (oIdx === chosen && !isCorrect) cls += " wrong";
          else if (oIdx === q.answerIndex && !isCorrect) cls += " correct";
        }
        html += '<button type="button" class="' + cls + '" data-quiz-slug="' + escapeHtml(chapter.slug) + '" data-quiz-idx="' + qIdx + '" data-quiz-opt="' + oIdx + '">';
        html += '<span class="quiz-opt-letter">' + (letters[oIdx] || String(oIdx + 1)) + "</span>";
        html += "<span>" + renderInlineMarkdown(opt) + "</span>";
        html += "</button>";
      });
      html += "</div>";

      if (hasAnswered) {
        html += '<div class="quiz-feedback' + (isCorrect ? " is-ok" : "") + '">';
        html += "<strong>" + (isCorrect ? "✓ ¡Correcto! " : "✕ Casi — revisa el detalle: ") + "</strong>";
        html += renderInlineMarkdown(q.explanation || "");
        html += "</div>";
      }
      html += "</div>";
    });

    html += "</section>";
    return html;
  }

  /* ==========================================================================
   * Sidebar Renderer (used in Guide view and Mobile Drawer)
   * ========================================================================== */
  function renderSidebarHtml(activeSlug) {
    var stats = getProgressStats();
    var parts = Array.isArray(GUIDE.parts) && GUIDE.parts.length
      ? GUIDE.parts
      : [{ id: "__all__", title: "Tutorial" }];
    var chapters = GUIDE.chapters || [];

    var html = '<aside class="sidebar' + (state.drawerOpen ? " open" : "") + '" id="site-sidebar" aria-label="Capítulos del tutorial">';
    html += '<div class="sidebar-progress">';
    html += '<div class="sidebar-progress-top"><span>Progreso del tutorial</span><span class="sidebar-progress-pct" id="sidebar-progress-pct">' + stats.pct + "%</span></div>";
    html += '<div class="progress-track"><div class="progress-fill" id="sidebar-progress-fill" style="width:' + stats.pct + '%"></div></div>';
    html += "</div>";

    // Mobile quick nav links inside drawer
    html += '<div class="sidebar-group">';
    html += '<div class="sidebar-group-title">Secciones</div>';
    html += '<ul class="sidebar-list">';
    html += '<li><a href="#home" class="sidebar-item' + (state.route.view === "home" ? " active" : "") + '"><span class="sidebar-num">◆</span><span class="sidebar-label">Inicio</span></a></li>';
    html += '<li><a href="#stdlib" class="sidebar-item' + (state.route.view === "stdlib" ? " active" : "") + '"><span class="sidebar-num">62</span><span class="sidebar-label">Librería Estándar (std/)</span></a></li>';
    html += '<li><a href="#cli" class="sidebar-item' + (state.route.view === "cli" ? " active" : "") + '"><span class="sidebar-num">$</span><span class="sidebar-label">CLI y Optimizador LLVM</span></a></li>';
    html += "</ul></div>";

    var assigned = new Set();
    parts.forEach(function (part) {
      var list = chapters.filter(function (c) {
        if (part.id === "__all__") return true;
        return c.part === part.id;
      });
      if (!list.length) return;
      list.forEach(function (c) { assigned.add(c.slug); });
      html += '<div class="sidebar-group">';
      html += '<div class="sidebar-group-title">' + renderInlineMarkdown(part.title, { noLinks: true }) + "</div>";
      html += '<ul class="sidebar-list">';
      list.forEach(function (ch) {
        var done = isChapterCompleted(ch.slug);
        var active = activeSlug === ch.slug;
        var cls = "sidebar-item" + (active ? " active" : "") + (done ? " done" : "");
        html += '<li><a href="#guide/' + encodeURIComponent(ch.slug) + '" class="' + cls + '">';
        html += '<span class="sidebar-num">' + (done ? "✓" : escapeHtml(String(ch.number || "•"))) + "</span>";
        html += '<span class="sidebar-label">' + renderInlineMarkdown(ch.shortTitle || ch.title, { noLinks: true }) + "</span>";
        html += "</a></li>";
      });
      html += "</ul></div>";
    });

    // Any ungrouped chapters fallback
    var ungrouped = chapters.filter(function (c) { return !assigned.has(c.slug); });
    if (ungrouped.length) {
      html += '<div class="sidebar-group"><div class="sidebar-group-title">Más capítulos</div><ul class="sidebar-list">';
      ungrouped.forEach(function (ch) {
        var done = isChapterCompleted(ch.slug);
        var active = activeSlug === ch.slug;
        html += '<li><a href="#guide/' + encodeURIComponent(ch.slug) + '" class="sidebar-item' + (active ? " active" : "") + (done ? " done" : "") + '">';
        html += '<span class="sidebar-num">' + (done ? "✓" : escapeHtml(String(ch.number || "•"))) + "</span>";
        html += '<span class="sidebar-label">' + renderInlineMarkdown(ch.shortTitle || ch.title, { noLinks: true }) + "</span></a></li>";
      });
      html += "</ul></div>";
    }

    html += "</aside>";
    return html;
  }

  /* ==========================================================================
   * View Renderers: Home, Guide, Stdlib, CLI
   * ========================================================================== */
  function getNextChapterForUser() {
    var chapters = GUIDE.chapters || [];
    for (var i = 0; i < chapters.length; i++) {
      if (!isChapterCompleted(chapters[i].slug)) return chapters[i];
    }
    return chapters[0] || null;
  }

  function renderHomeView() {
    var meta = GUIDE.meta || FALLBACK_GUIDE.meta;
    var stats = Array.isArray(meta.stats) && meta.stats.length ? meta.stats : FALLBACK_GUIDE.meta.stats;
    var nextCh = getNextChapterForUser();
    var prog = getProgressStats();
    var ctaLabel = prog.done > 0 && nextCh
      ? "Continuar Cap. " + (nextCh.number || "") + " →"
      : "Empezar Tutorial →";
    var ctaHref = nextCh ? "#guide/" + encodeURIComponent(nextCh.slug) : "#guide";

    var heroSnippet = [
      "# Transferencia verificada sin aliasing (MVS + Verificador Nativo)",
      "type PositiveU64 = UInt64 where self > 0",
      "",
      "verified total def transfer!(",
      "  mut from: Account,",
      "  mut to: Account,",
      "  amount: PositiveU64",
      ") -> res: Result[Unit, TransferError]",
      "  ensures match res",
      "    when Ok(_)",
      "      from.balance + to.balance ==",
      "        old(from.balance) + old(to.balance)",
      "    when Err(_)",
      "      from == old(from) && to == old(to)",
      "  end",
      "",
      "  return Err(TransferError::InsufficientFunds) if from.balance < amount",
      "  from.balance -= amount",
      "  to.balance   += amount",
      "  Ok(Unit)",
      "end"
    ].join("\n");

    var html = '<div class="wide-layout">';
    if (!hasRealGuide || !hasRealStdlib) {
      html += '<div class="fallback-banner"><strong>Modo vista previa:</strong> algunos archivos de datos (<code>website/data/guide.js</code> o <code>website/data/stdlib.js</code>) no están presentes todavía en esta rama. La interfaz cargará el contenido completo automáticamente al combinarse.</div>';
    }

    html += '<section class="hero-grid">';
    html += '<div>';
    html += '<div class="hero-eyebrow"><span>◆</span><span>Compilado Nativo LLVM 23 · Verificación Formal Sin Dependencias</span></div>';
    html += '<h1 class="hero-title">Escribe como Ruby.<br><span class="gradient-text">Demuestra y corre como metal.</span></h1>';
    html += '<p class="hero-lead">' + renderInlineMarkdown(meta.tagline || FALLBACK_GUIDE.meta.tagline) + "</p>";
    html += '<div class="hero-ctas">';
    html += '<a href="' + ctaHref + '" class="btn btn-primary">' + escapeHtml(ctaLabel) + "</a>";
    html += '<a href="#stdlib" class="btn btn-secondary">Explorar ' + (STDLIB.modules ? STDLIB.modules.length : 62) + " módulos std/</a>";
    html += '<a href="#cli" class="btn btn-secondary">Referencia CLI</a>';
    html += "</div>";
    html += "</div>";
    html += "<div>" + renderCodeBlock({
      lang: "dm",
      title: "examples/02_verified_ledger.dm",
      code: heroSnippet,
      caption: "MVS garantiza que `mut from` y `mut to` nunca hacen aliasing: `dm verify` prueba la conservación y `dm build --verified -O3` emite `noalias` + `willreturn`."
    }) + "</div>";
    html += "</section>";

    html += '<section class="stats-strip">';
    stats.forEach(function (st) {
      html += '<div class="stat-card"><div class="stat-value">' + escapeHtml(st.value) + '</div><div class="stat-label">' + escapeHtml(st.label) + "</div></div>";
    });
    html += "</section>";

    html += renderPipelineWidget("Cómo tus pruebas formales aceleran LLVM 23");

    html += '<div class="section-heading">';
    html += '<div><h2>Ruta de Aprendizaje Interactiva</h2><p>Avanza paso a paso, resuelve mini-retos y guarda tu progreso localmente en el navegador.</p></div>';
    html += '<span class="badge badge-emerald">' + prog.done + "/" + prog.total + " completados (" + prog.pct + "%)</span>";
    html += "</div>";

    html += '<section class="chapters-grid">';
    (GUIDE.chapters || []).forEach(function (ch) {
      var done = isChapterCompleted(ch.slug);
      html += '<a href="#guide/' + encodeURIComponent(ch.slug) + '" class="chapter-card' + (done ? " is-done" : "") + '">';
      html += '<div class="chapter-card-top">';
      html += '<span class="chapter-card-num">CAPÍTULO ' + String(ch.number || "").padStart(2, "0") + "</span>";
      html += '<span class="badge' + (done ? " badge-emerald" : "") + '">' + (done ? "✓ Completado" : escapeHtml(ch.level || "Guía")) + "</span>";
      html += "</div>";
      html += "<h3>" + renderInlineMarkdown(ch.title, { noLinks: true }) + "</h3>";
      html += "<p>" + renderInlineMarkdown(ch.summary || "", { noLinks: true }) + "</p>";
      html += '<div class="chapter-card-foot">';
      html += "<span>" + (ch.readMinutes || 5) + " min de lectura</span>";
      html += "<span>" + ((ch.quiz && ch.quiz.length) ? ch.quiz.length + " mini-retos →" : "Leer →") + "</span>";
      html += "</div></a>";
    });
    html += "</section>";

    html += "</div>";
    // Include hidden mobile sidebar so mobile drawer works from Home too
    html += '<div class="mobile-only-sidebar">' + renderSidebarHtml("") + "</div>";
    return html;
  }

  function renderGuideView(slug) {
    var chapters = GUIDE.chapters || [];
    var idx = chapters.findIndex(function (c) { return c.slug === slug; });
    if (idx === -1) idx = 0;
    var ch = chapters[idx];
    if (!ch) return renderHomeView();

    var prev = idx > 0 ? chapters[idx - 1] : null;
    var next = idx < chapters.length - 1 ? chapters[idx + 1] : null;
    var done = isChapterCompleted(ch.slug);
    var partObj = (GUIDE.parts || []).find(function (p) { return p.id === ch.part; });

    var html = '<div class="guide-layout">';
    html += renderSidebarHtml(ch.slug);

    html += '<article class="article-wrap">';
    if (!hasRealGuide) {
      html += '<div class="fallback-banner"><strong>Vista previa:</strong> <code>website/data/guide.js</code> aún no está presente en esta rama.</div>';
    }
    html += '<div class="breadcrumbs"><a href="#home">Inicio</a><span>/</span><span>' + renderInlineMarkdown(partObj ? partObj.title : "Tutorial", { noLinks: true }) + "</span></div>";

    html += '<header class="chapter-header">';
    html += '<div class="chapter-meta-row">';
    html += '<span class="badge badge-emerald">Capítulo ' + escapeHtml(String(ch.number || idx + 1)) + "</span>";
    if (ch.level) html += '<span class="badge">' + escapeHtml(ch.level) + "</span>";
    if (ch.readMinutes) html += '<span class="badge">' + escapeHtml(String(ch.readMinutes)) + " min</span>";
    (ch.badges || []).forEach(function (b) {
      html += '<span class="badge badge-cyan">' + escapeHtml(b) + "</span>";
    });
    html += "</div>";
    html += '<h1 class="chapter-title">' + renderInlineMarkdown(ch.title, { noLinks: true }) + "</h1>";
    if (ch.summary) {
      html += '<p class="chapter-summary">' + renderInlineMarkdown(ch.summary) + "</p>";
    }
    html += '<div class="chapter-actions">';
    html += '<button type="button" class="btn btn-secondary btn-sm btn-complete' + (done ? " is-done" : "") + '" id="toggle-complete-btn" data-slug="' + escapeHtml(ch.slug) + '">';
    html += (done ? "✓ Capítulo completado" : "○ Marcar como completado") + "</button>";
    if (ch.quiz && ch.quiz.length) {
      html += '<a href="#guide/' + encodeURIComponent(ch.slug) + '/mini-retos" class="btn btn-secondary btn-sm">✦ Ir a mini-retos (' + ch.quiz.length + ")</a>";
    }
    html += "</div></header>";

    (ch.sections || []).forEach(function (sec, sIdx) {
      var secId = sec.id || ("sec-" + sIdx);
      html += '<section class="doc-section" id="' + escapeHtml(secId) + '">';
      html += '<h2><span>' + renderInlineMarkdown(sec.title, { noLinks: true }) + '</span><a class="section-anchor" href="#guide/' + encodeURIComponent(ch.slug) + "/" + encodeURIComponent(secId) + '" aria-label="Enlace a sección">#</a></h2>';
      (sec.blocks || []).forEach(function (block) {
        html += renderBlock(block);
      });
      html += "</section>";
    });

    html += renderQuiz(ch);

    html += '<nav class="chapter-pager" aria-label="Navegación entre capítulos">';
    if (prev) {
      html += '<a href="#guide/' + encodeURIComponent(prev.slug) + '" class="pager-card prev">';
      html += '<span class="pager-dir">← Anterior</span>';
      html += '<span class="pager-title">' + renderInlineMarkdown(prev.title, { noLinks: true }) + "</span></a>";
    }
    if (next) {
      html += '<a href="#guide/' + encodeURIComponent(next.slug) + '" class="pager-card next">';
      html += '<span class="pager-dir">Siguiente →</span>';
      html += '<span class="pager-title">' + renderInlineMarkdown(next.title, { noLinks: true }) + "</span></a>";
    }
    html += "</nav>";
    html += "</article>";

    // Right-side "On This Page" TOC
    html += '<aside class="toc-aside" aria-label="En esta página">';
    html += '<h2 class="toc-title">En esta página</h2>';
    html += '<ul class="toc-list" id="toc-list">';
    (ch.sections || []).forEach(function (sec, sIdx) {
      var secId = sec.id || ("sec-" + sIdx);
      html += '<li><a href="#guide/' + encodeURIComponent(ch.slug) + "/" + encodeURIComponent(secId) + '" class="toc-link' + (sIdx === 0 ? " active" : "") + '" data-toc-target="' + escapeHtml(secId) + '">' + renderInlineMarkdown(sec.title, { noLinks: true }) + "</a></li>";
    });
    if (ch.quiz && ch.quiz.length) {
      html += '<li><a href="#guide/' + encodeURIComponent(ch.slug) + '/mini-retos" class="toc-link" data-toc-target="mini-retos">✦ Mini-retos (' + ch.quiz.length + ")</a></li>";
    }
    html += "</ul></aside>";

    html += "</div>";
    return html;
  }

  function getFilteredModules() {
    var modules = STDLIB.modules || [];
    var q = normalizeText(state.stdlibFilter.query.trim());
    return modules.filter(function (mod) {
      if (state.stdlibFilter.domain !== "all" && mod.domain !== state.stdlibFilter.domain) return false;
      if (state.stdlibFilter.onlyNoAlloc && !mod.noAlloc) return false;
      if (state.stdlibFilter.onlyVerified && !mod.verified) return false;
      if (!q) return true;
      var haystack = normalizeText([
        mod.name,
        mod.domain,
        mod.sourceFile,
        mod.summary,
        (mod.types || []).join(" "),
        (mod.functions || []).join(" ")
      ].join(" "));
      return haystack.indexOf(q) !== -1;
    });
  }

  function renderStdlibGridHtml() {
    var filtered = getFilteredModules();
    if (!filtered.length) {
      return '<div class="callout callout-info"><div class="callout-header">Sin resultados</div><div class="callout-body">Ningún módulo coincide con los filtros actuales. Prueba limpiando la búsqueda o cambiando de dominio.</div></div>';
    }
    var html = '<div class="stdlib-grid">';
    filtered.forEach(function (mod) {
      var isExp = state.stdlibFilter.expanded.has(mod.name);
      html += '<article class="module-card' + (isExp ? " expanded" : "") + '" id="mod-' + escapeHtml(mod.name.replace(/[^a-zA-Z0-9_-]/g, "-")) + '">';
      html += '<button type="button" class="module-card-head" data-toggle-mod="' + escapeHtml(mod.name) + '" aria-expanded="' + (isExp ? "true" : "false") + '">';
      html += '<div class="module-head-top">';
      html += '<span class="module-name">' + escapeHtml(mod.name) + "</span>";
      html += '<div class="module-badges">';
      if (mod.noAlloc) html += '<span class="badge badge-gold">no_alloc</span>';
      if (mod.verified) html += '<span class="badge badge-emerald">✓ verified</span>';
      html += '<span class="badge">' + (isExp ? "−" : "+") + "</span>";
      html += "</div></div>";
      html += '<div class="module-summary">' + renderInlineMarkdown(mod.summary || "", { noLinks: true }) + "</div>";
      html += "</button>";

      if (isExp) {
        html += '<div class="module-body">';
        html += '<div class="module-meta-bar">';
        html += '<span>Archivo fuente: <code class="inline-code">' + escapeHtml(mod.sourceFile || "") + "</code></span>";
        html += '<button type="button" class="copy-btn" data-copy="' + encodeCopyPayload("import " + mod.name) + '">Copiar import</button>';
        html += "</div>";

        if (mod.types && mod.types.length) {
          html += '<div class="api-chips-group"><div class="api-chips-label">Tipos y Traits clave</div><div class="api-chips">';
          mod.types.forEach(function (t) { html += '<span class="api-chip">' + escapeHtml(t) + "</span>"; });
          html += "</div></div>";
        }

        if (mod.functions && mod.functions.length) {
          html += '<div class="api-chips-group"><div class="api-chips-label">Funciones y métodos</div><div class="api-chips">';
          mod.functions.forEach(function (fn) { html += '<span class="api-chip fn-chip">' + escapeHtml(fn) + "</span>"; });
          html += "</div></div>";
        }

        if (mod.snippet) {
          html += renderCodeBlock({
            lang: "dm",
            title: mod.name + " — ejemplo de uso",
            code: mod.snippet
          });
        }
        html += "</div>";
      }
      html += "</article>";
    });
    html += "</div>";
    return html;
  }

  function renderStdlibView() {
    var modules = STDLIB.modules || [];
    var domains = STDLIB.domains || FALLBACK_STDLIB.domains;
    var filtered = getFilteredModules();

    var countsByDomain = {};
    modules.forEach(function (m) {
      countsByDomain[m.domain] = (countsByDomain[m.domain] || 0) + 1;
    });

    var html = '<div class="wide-layout">';
    if (!hasRealStdlib) {
      html += '<div class="fallback-banner"><strong>Vista previa:</strong> <code>website/data/stdlib.js</code> aún no está presente en esta rama.</div>';
    }

    html += '<div class="section-heading" style="margin-top:0">';
    html += '<div><h1 class="chapter-title" style="margin-bottom:6px">Explorador de la Librería Estándar</h1><p>Catálogo interactivo de los <strong>' + modules.length + ' módulos</strong> oficiales de <code>std/</code> organizados en 11 dominios.</p></div>';
    html += '<span class="badge badge-emerald" id="stdlib-result-count">Mostrando ' + filtered.length + " de " + modules.length + "</span>";
    html += "</div>";

    html += '<div class="stdlib-controls">';
    html += '<div class="stdlib-search-row">';
    html += '<input type="search" id="stdlib-search-input" class="input-search" value="' + escapeHtml(state.stdlibFilter.query) + '" placeholder="Filtrar por módulo, tipo o función (ej. Channel, sha256, checked_add, http, json)...">';
    html += '<button type="button" class="filter-toggle' + (state.stdlibFilter.onlyNoAlloc ? " active" : "") + '" id="filter-noalloc">◆ Solo no_alloc</button>';
    html += '<button type="button" class="filter-toggle' + (state.stdlibFilter.onlyVerified ? " active" : "") + '" id="filter-verified">✓ Solo verified</button>';
    html += "</div>";

    html += '<div class="domain-pills">';
    html += '<button type="button" class="domain-pill' + (state.stdlibFilter.domain === "all" ? " active" : "") + '" data-domain="all">Todos <span class="domain-count">' + modules.length + "</span></button>";
    domains.forEach(function (dom) {
      var cnt = countsByDomain[dom.id] || 0;
      html += '<button type="button" class="domain-pill' + (state.stdlibFilter.domain === dom.id ? " active" : "") + '" data-domain="' + escapeHtml(dom.id) + '">' + escapeHtml(dom.label) + ' <span class="domain-count">' + cnt + "</span></button>";
    });
    html += "</div></div>";

    html += '<div id="stdlib-grid-host">' + renderStdlibGridHtml() + "</div>";
    html += "</div>";
    html += '<div class="mobile-only-sidebar">' + renderSidebarHtml("") + "</div>";
    return html;
  }

  function renderCliView() {
    var html = '<div class="wide-layout">';
    html += '<div class="section-heading" style="margin-top:0">';
    html += '<div><h1 class="chapter-title" style="margin-bottom:6px">CLI de Demantoid (<code>dm</code>) y Optimizador LLVM 23</h1><p>Todos los subcomandos del compilador, verificador formal, auditor TCB y pipeline de optimización guiada por pruebas.</p></div>';
    html += '<span class="badge badge-emerald">' + CLI_COMMANDS.length + " comandos</span>";
    html += "</div>";

    html += '<section class="cli-grid">';
    CLI_COMMANDS.forEach(function (item) {
      html += '<div class="cli-card">';
      html += '<div class="cli-card-top">';
      html += '<span class="cli-cmd-name">' + escapeHtml(item.cmd) + "</span>";
      html += '<button type="button" class="copy-btn" data-copy="' + encodeCopyPayload(item.usage) + '">Copiar</button>';
      html += "</div>";
      html += '<div class="cli-usage">' + escapeHtml(item.usage) + "</div>";
      html += '<p style="margin:0;font-size:0.88rem;color:var(--text-secondary)">' + renderInlineMarkdown(item.summary) + "</p>";
      if (item.chapterSlug) {
        var exists = (GUIDE.chapters || []).some(function (c) { return c.slug === item.chapterSlug; });
        if (exists) {
          html += '<a href="#guide/' + encodeURIComponent(item.chapterSlug) + '" style="font-size:0.82rem;font-weight:600">Ver explicación en el tutorial →</a>';
        }
      }
      html += "</div>";
    });
    html += "</section>";

    html += '<div style="margin-top:34px">' + renderPipelineWidget("Pipeline Interactivo: Verificador Formal → LLVM 23") + "</div>";
    html += "</div>";
    html += '<div class="mobile-only-sidebar">' + renderSidebarHtml("") + "</div>";
    return html;
  }

  /* ==========================================================================
   * Search Index & Fuzzy/Substring Scoring (Ctrl+K)
   * ========================================================================== */
  var searchIndex = [];

  function buildSearchIndex() {
    searchIndex = [];
    (GUIDE.chapters || []).forEach(function (ch) {
      searchIndex.push({
        kind: "Capítulo",
        title: "Cap. " + (ch.number || "") + ": " + ch.title,
        subtitle: ch.summary || "",
        href: "#guide/" + encodeURIComponent(ch.slug),
        haystack: normalizeText(stripInlineMarkdown([ch.title, ch.shortTitle, ch.summary, (ch.badges || []).join(" ")].join(" ")))
      });
      (ch.sections || []).forEach(function (sec) {
        searchIndex.push({
          kind: "Sección",
          title: sec.title,
          subtitle: "Cap. " + (ch.number || "") + " · " + ch.title,
          href: "#guide/" + encodeURIComponent(ch.slug) + "/" + encodeURIComponent(sec.id),
          haystack: normalizeText(stripInlineMarkdown(sec.title + " " + ch.title))
        });
      });
    });

    CLI_COMMANDS.forEach(function (c) {
      searchIndex.push({
        kind: "CLI",
        title: c.cmd,
        subtitle: c.summary + " — " + c.usage,
        href: "#cli",
        haystack: normalizeText(c.cmd + " " + c.usage + " " + c.summary)
      });
    });

    (STDLIB.modules || []).forEach(function (mod) {
      searchIndex.push({
        kind: "std/",
        title: mod.name,
        subtitle: mod.summary || "",
        href: "#stdlib/" + encodeURIComponent(mod.name),
        haystack: normalizeText([
          mod.name,
          mod.domain,
          mod.summary,
          mod.noAlloc ? "no_alloc bare-metal" : "",
          mod.verified ? "verified formal" : "",
          (mod.types || []).join(" "),
          (mod.functions || []).join(" ")
        ].join(" "))
      });
    });
  }

  function scoreSearch(item, qNorm) {
    if (!qNorm) return 1;
    var titleNorm = normalizeText(stripInlineMarkdown(item.title));
    if (titleNorm === qNorm) return 120;
    if (titleNorm.startsWith(qNorm)) return 95;
    if (titleNorm.indexOf(qNorm) !== -1) return 75;
    var words = qNorm.split(/\s+/).filter(Boolean);
    var allWords = words.every(function (w) { return item.haystack.indexOf(w) !== -1; });
    if (allWords) return 55 + Math.min(words.length * 5, 15);
    // Fuzzy subsequence on title
    var ti = 0;
    for (var qi = 0; qi < qNorm.length; qi++) {
      var pos = titleNorm.indexOf(qNorm[qi], ti);
      if (pos === -1) return 0;
      ti = pos + 1;
    }
    return 20;
  }

  function renderSearchResults() {
    var qNorm = normalizeText(state.search.query.trim());
    var scored = [];
    for (var i = 0; i < searchIndex.length; i++) {
      var s = scoreSearch(searchIndex[i], qNorm);
      if (s > 0) scored.push({ item: searchIndex[i], score: s });
    }
    scored.sort(function (a, b) { return b.score - a.score; });
    var top = scored.slice(0, 24).map(function (x) { return x.item; });
    state.search.results = top;
    if (state.search.selectedIndex >= top.length) state.search.selectedIndex = 0;

    var host = document.getElementById("search-results");
    var countEl = document.getElementById("search-count-label");
    if (countEl) countEl.textContent = scored.length + " resultados";
    if (!host) return;

    if (!top.length) {
      host.innerHTML = '<div style="padding:26px;text-align:center;color:var(--text-muted)">No se encontraron coincidencias para "' + escapeHtml(state.search.query) + '".</div>';
      return;
    }

    host.innerHTML = top.map(function (res, idx) {
      var sel = idx === state.search.selectedIndex ? " selected" : "";
      return (
        '<button type="button" class="search-result-item' + sel + '" data-search-idx="' + idx + '">' +
        '<div class="search-result-top">' +
        '<span class="search-result-title">' + renderInlineMarkdown(res.title, { noLinks: true }) + "</span>" +
        '<span class="search-result-kind">' + escapeHtml(res.kind) + "</span>" +
        "</div>" +
        '<div class="search-result-sub">' + renderInlineMarkdown(res.subtitle, { noLinks: true }) + "</div>" +
        "</button>"
      );
    }).join("");
  }

  function openSearchModal() {
    state.search.open = true;
    state.search.selectedIndex = 0;
    var modal = document.getElementById("search-modal");
    var input = document.getElementById("search-modal-input");
    if (modal) modal.classList.add("open");
    renderSearchResults();
    if (input) {
      input.focus();
      input.select();
    }
  }

  function closeSearchModal() {
    state.search.open = false;
    var modal = document.getElementById("search-modal");
    if (modal) modal.classList.remove("open");
  }

  function activateSearchResult(idx) {
    var item = state.search.results[idx];
    if (!item) return;
    closeSearchModal();
    global.location.hash = item.href;
  }

  /* ==========================================================================
   * Toast & Clipboard
   * ========================================================================== */
  function showToast(msg) {
    var host = document.getElementById("toast-container");
    if (!host) return;
    var el = document.createElement("div");
    el.className = "toast";
    el.textContent = msg;
    host.appendChild(el);
    setTimeout(function () {
      if (el.parentNode) el.parentNode.removeChild(el);
    }, 2200);
  }

  function copyToClipboard(text, btnEl) {
    function markCopied() {
      if (btnEl) {
        if (!btnEl._origCopyHtml) {
          btnEl._origCopyHtml = btnEl.innerHTML;
        }
        if (btnEl._copyTimer) {
          clearTimeout(btnEl._copyTimer);
        }
        btnEl.classList.add("copied");
        btnEl.textContent = "✓ Copiado";
        btnEl._copyTimer = setTimeout(function () {
          btnEl.classList.remove("copied");
          if (btnEl._origCopyHtml) {
            btnEl.innerHTML = btnEl._origCopyHtml;
          }
          btnEl._copyTimer = null;
        }, 1400);
      }
      showToast("Copiado al portapapeles");
    }

    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(markCopied).catch(fallbackCopy);
    } else {
      fallbackCopy();
    }

    function fallbackCopy() {
      try {
        var ta = document.createElement("textarea");
        ta.value = text;
        ta.style.position = "fixed";
        ta.style.opacity = "0";
        document.body.appendChild(ta);
        ta.select();
        document.execCommand("copy");
        document.body.removeChild(ta);
        markCopied();
      } catch (e) {
        showToast("No se pudo copiar automáticamente");
      }
    }
  }

  /* ==========================================================================
   * Hash Router & Rendering Lifecycle
   * ========================================================================== */
  function parseHash() {
    var raw = (global.location.hash || "").replace(/^#/, "");
    if (!raw || raw === "home") return { view: "home", param: "", anchor: "" };
    var parts = raw.split("/").map(function (p) {
      try { return decodeURIComponent(p); } catch (e) { return p; }
    });
    if (parts[0] === "guide") {
      return { view: "guide", param: parts[1] || "", anchor: parts[2] || "" };
    }
    if (parts[0] === "stdlib") {
      return { view: "stdlib", param: parts.slice(1).join("/"), anchor: "" };
    }
    if (parts[0] === "cli") {
      return { view: "cli", param: "", anchor: "" };
    }
    return { view: "home", param: "", anchor: "" };
  }

  function syncTopNavActive(view) {
    var links = document.querySelectorAll(".top-nav-link[data-nav]");
    links.forEach(function (a) {
      a.classList.toggle("active", a.getAttribute("data-nav") === view);
    });
  }

  function setDrawerOpen(open) {
    state.drawerOpen = open;
    var sidebar = document.getElementById("site-sidebar");
    var backdrop = document.getElementById("drawer-backdrop");
    var btn = document.getElementById("mobile-menu-btn");
    if (sidebar) sidebar.classList.toggle("open", open);
    if (backdrop) backdrop.classList.toggle("open", open);
    if (btn) btn.setAttribute("aria-expanded", open ? "true" : "false");
  }

  function renderCurrentRoute() {
    var route = parseHash();
    state.route = route;
    setDrawerOpen(false);
    syncTopNavActive(route.view);

    var shell = document.getElementById("app-shell");
    if (!shell) return;
    if (scrollSpyHandler) {
      global.removeEventListener("scroll", scrollSpyHandler);
      scrollSpyHandler = null;
    }

    if (route.view === "guide") {
      var targetSlug = route.param;
      if (!targetSlug) {
        var nextCh = getNextChapterForUser();
        targetSlug = nextCh ? nextCh.slug : "";
      }
      shell.innerHTML = renderGuideView(targetSlug);
      var activeChapter = (GUIDE.chapters || []).find(function (c) { return c.slug === targetSlug; }) || (GUIDE.chapters || [])[0];
      document.title = activeChapter
        ? stripInlineMarkdown(activeChapter.title) + " — Demantoid"
        : "Tutorial — Demantoid";
      setupTocScrollSpy();
      if (route.anchor) {
        var anchorEl = document.getElementById(route.anchor);
        if (anchorEl) {
          setTimeout(function () { anchorEl.scrollIntoView({ behavior: "smooth", block: "start" }); }, 30);
        }
      } else {
        global.scrollTo({ top: 0, behavior: "auto" });
      }
    } else if (route.view === "stdlib") {
      if (route.param) {
        state.stdlibFilter.domain = "all";
        state.stdlibFilter.query = "";
        state.stdlibFilter.onlyNoAlloc = false;
        state.stdlibFilter.onlyVerified = false;
        state.stdlibFilter.expanded.add(route.param);
      }
      shell.innerHTML = renderStdlibView();
      document.title = (route.param ? stripInlineMarkdown(route.param) + " · " : "") + "Librería Estándar — Demantoid";
      bindStdlibInput();
      if (route.param) {
        var modEl = document.getElementById("mod-" + route.param.replace(/[^a-zA-Z0-9_-]/g, "-"));
        if (modEl) {
          setTimeout(function () { modEl.scrollIntoView({ behavior: "smooth", block: "center" }); }, 40);
        }
      } else {
        global.scrollTo({ top: 0, behavior: "auto" });
      }
    } else if (route.view === "cli") {
      shell.innerHTML = renderCliView();
      document.title = "CLI y Optimizador LLVM 23 — Demantoid";
      global.scrollTo({ top: 0, behavior: "auto" });
    } else {
      shell.innerHTML = renderHomeView();
      document.title = "Demantoid — Tutorial Oficial y Documentación";
      global.scrollTo({ top: 0, behavior: "auto" });
    }

    updateProgressUI();
  }

  function refreshStdlibGridOnly() {
    var host = document.getElementById("stdlib-grid-host");
    var count = document.getElementById("stdlib-result-count");
    if (host) host.innerHTML = renderStdlibGridHtml();
    if (count) {
      var total = (STDLIB.modules || []).length;
      count.textContent = "Mostrando " + getFilteredModules().length + " de " + total;
    }
  }

  function bindStdlibInput() {
    var input = document.getElementById("stdlib-search-input");
    if (input) {
      input.addEventListener("input", function () {
        state.stdlibFilter.query = input.value;
        refreshStdlibGridOnly();
      });
    }
  }

  /* ==========================================================================
   * Scroll-Spy for Right-Side TOC
   * ========================================================================== */
  var scrollSpyHandler = null;
  function setupTocScrollSpy() {
    if (scrollSpyHandler) {
      global.removeEventListener("scroll", scrollSpyHandler);
      scrollSpyHandler = null;
    }
    var tocLinks = Array.prototype.slice.call(document.querySelectorAll(".toc-link[data-toc-target]"));
    if (!tocLinks.length) return;

    scrollSpyHandler = function () {
      var activeId = tocLinks[0].getAttribute("data-toc-target");
      for (var i = 0; i < tocLinks.length; i++) {
        var id = tocLinks[i].getAttribute("data-toc-target");
        var sec = document.getElementById(id);
        if (sec && sec.getBoundingClientRect().top <= 130) {
          activeId = id;
        }
      }
      tocLinks.forEach(function (link) {
        link.classList.toggle("active", link.getAttribute("data-toc-target") === activeId);
      });
    };
    global.addEventListener("scroll", scrollSpyHandler, { passive: true });
  }

  /* ==========================================================================
   * Event Delegation & Keyboard Shortcuts
   * ========================================================================== */
  function initEventListeners() {
    // Delegated clicks inside #app-shell
    document.addEventListener("click", function (ev) {
      var target = ev.target;

      // Close mobile drawer when clicking a sidebar link
      if (target.closest(".sidebar a")) {
        setDrawerOpen(false);
        return;
      }

      // Copy button
      var copyBtn = target.closest("[data-copy]");
      if (copyBtn) {
        var code = decodeURIComponent(copyBtn.getAttribute("data-copy") || "");
        copyToClipboard(code, copyBtn);
        return;
      }

      // Mark chapter complete
      var compBtn = target.closest("#toggle-complete-btn");
      if (compBtn) {
        var slug = compBtn.getAttribute("data-slug");
        toggleChapterCompleted(slug);
        renderCurrentRoute();
        return;
      }

      // Quiz option
      var quizOpt = target.closest("[data-quiz-slug]");
      if (quizOpt) {
        var qSlug = quizOpt.getAttribute("data-quiz-slug");
        var qIdx = Number(quizOpt.getAttribute("data-quiz-idx"));
        var oIdx = Number(quizOpt.getAttribute("data-quiz-opt"));
        state.progress.quizzes[qSlug + ":" + qIdx] = oIdx;
        saveProgress();
        var chapter = (GUIDE.chapters || []).find(function (c) { return c.slug === qSlug; });
        var quizBox = document.getElementById("mini-retos");
        if (chapter && quizBox) {
          quizBox.outerHTML = renderQuiz(chapter);
        }
        return;
      }

      // Pipeline preset chip
      var pipePreset = target.closest("[data-pipe-preset]");
      if (pipePreset) {
        state.pipeline.preset = pipePreset.getAttribute("data-pipe-preset");
        var root = pipePreset.closest("[data-pipeline-root]");
        if (root) {
          root.outerHTML = renderPipelineWidget(root.getAttribute("data-pipeline-title") || undefined);
        }
        return;
      }

      // Pipeline stage click
      var pipeStage = target.closest("[data-pipe-stage]");
      if (pipeStage) {
        state.pipeline.preset = "all";
        state.pipeline.stageIdx = Number(pipeStage.getAttribute("data-pipe-stage"));
        var rootEl = pipeStage.closest("[data-pipeline-root]");
        if (rootEl) {
          rootEl.outerHTML = renderPipelineWidget(rootEl.getAttribute("data-pipeline-title") || undefined);
        }
        return;
      }

      // Stdlib domain pill
      var domPill = target.closest("[data-domain]");
      if (domPill) {
        state.stdlibFilter.domain = domPill.getAttribute("data-domain");
        document.querySelectorAll(".domain-pill[data-domain]").forEach(function (el) {
          el.classList.toggle("active", el.getAttribute("data-domain") === state.stdlibFilter.domain);
        });
        refreshStdlibGridOnly();
        return;
      }

      // Stdlib toggle filters
      if (target.closest("#filter-noalloc")) {
        state.stdlibFilter.onlyNoAlloc = !state.stdlibFilter.onlyNoAlloc;
        document.getElementById("filter-noalloc").classList.toggle("active", state.stdlibFilter.onlyNoAlloc);
        refreshStdlibGridOnly();
        return;
      }
      if (target.closest("#filter-verified")) {
        state.stdlibFilter.onlyVerified = !state.stdlibFilter.onlyVerified;
        document.getElementById("filter-verified").classList.toggle("active", state.stdlibFilter.onlyVerified);
        refreshStdlibGridOnly();
        return;
      }

      // Stdlib expandable module card
      var modHead = target.closest("[data-toggle-mod]");
      if (modHead) {
        var modName = modHead.getAttribute("data-toggle-mod");
        if (state.stdlibFilter.expanded.has(modName)) state.stdlibFilter.expanded.delete(modName);
        else state.stdlibFilter.expanded.add(modName);
        refreshStdlibGridOnly();
        return;
      }

      // Search result item
      var searchItem = target.closest("[data-search-idx]");
      if (searchItem) {
        activateSearchResult(Number(searchItem.getAttribute("data-search-idx")));
        return;
      }
    });

    // Header buttons
    var themeBtn = document.getElementById("theme-toggle");
    if (themeBtn) themeBtn.addEventListener("click", toggleTheme);

    var searchTrigger = document.getElementById("search-trigger");
    if (searchTrigger) searchTrigger.addEventListener("click", openSearchModal);

    var searchClose = document.getElementById("search-close-btn");
    if (searchClose) searchClose.addEventListener("click", closeSearchModal);

    var searchModal = document.getElementById("search-modal");
    if (searchModal) {
      searchModal.addEventListener("click", function (ev) {
        if (ev.target === searchModal) closeSearchModal();
      });
    }

    var searchInput = document.getElementById("search-modal-input");
    if (searchInput) {
      searchInput.addEventListener("input", function () {
        state.search.query = searchInput.value;
        state.search.selectedIndex = 0;
        renderSearchResults();
      });
    }

    // Mobile drawer
    var menuBtn = document.getElementById("mobile-menu-btn");
    if (menuBtn) {
      menuBtn.addEventListener("click", function () {
        setDrawerOpen(!state.drawerOpen);
      });
    }
    var drawerBackdrop = document.getElementById("drawer-backdrop");
    if (drawerBackdrop) {
      drawerBackdrop.addEventListener("click", function () {
        setDrawerOpen(false);
      });
    }

    // Global keyboard shortcuts: Ctrl/Cmd+K, /, ArrowUp/Down/Enter/Escape
    document.addEventListener("keydown", function (ev) {
      var tag = (ev.target && ev.target.tagName) || "";
      var isTyping = tag === "INPUT" || tag === "TEXTAREA" || (ev.target && ev.target.isContentEditable);

      if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === "k") {
        ev.preventDefault();
        if (state.search.open) closeSearchModal();
        else openSearchModal();
        return;
      }

      if (!state.search.open && ev.key === "/" && !isTyping) {
        ev.preventDefault();
        openSearchModal();
        return;
      }

      if (!state.search.open) return;

      if (ev.key === "Escape") {
        ev.preventDefault();
        closeSearchModal();
      } else if (ev.key === "ArrowDown") {
        ev.preventDefault();
        if (state.search.results.length) {
          state.search.selectedIndex = (state.search.selectedIndex + 1) % state.search.results.length;
          renderSearchResults();
        }
      } else if (ev.key === "ArrowUp") {
        ev.preventDefault();
        if (state.search.results.length) {
          state.search.selectedIndex = (state.search.selectedIndex - 1 + state.search.results.length) % state.search.results.length;
          renderSearchResults();
        }
      } else if (ev.key === "Enter") {
        ev.preventDefault();
        activateSearchResult(state.search.selectedIndex);
      }
    });

    global.addEventListener("hashchange", renderCurrentRoute);
  }

  /* ==========================================================================
   * Bootstrap
   * ========================================================================== */
  function init() {
    var verEl = document.getElementById("header-version");
    if (verEl && GUIDE.meta && GUIDE.meta.version) {
      verEl.textContent = "v" + GUIDE.meta.version;
    }
    syncThemeIcons();
    buildSearchIndex();
    initEventListeners();
    renderCurrentRoute();
  }

  if (typeof document !== "undefined") {
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", init);
    } else {
      init();
    }
  }
})(typeof window !== "undefined" ? window : globalThis);
