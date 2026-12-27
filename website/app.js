/* ============================================================================
 * Demantoid Interactive Documentation & Tutorial Engine (Bilingual EN / ES)
 * Zero-dependency SPA reading window.DEMANTOID_I18N[lang].{guide, stdlib}
 * ============================================================================ */
(function (global) {
  "use strict";

  var STORAGE_PROGRESS = "demantoid_docs_progress_v1";
  var STORAGE_THEME = "demantoid_docs_theme";
  var STORAGE_LANG = "demantoid_docs_lang";
  var SUPPORTED_LANGS = ["en", "es"];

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
   * Bilingual UI Strings (English default + Spanish)
   * ========================================================================== */
  var UI_STRINGS = {
    en: {
      siteTitle: "Demantoid — Official Tutorial & Documentation",
      siteDescription:
        "Interactive tutorial, language reference, and complete 67-module standard library explorer for Demantoid: zero-GC MVS memory safety, native formal verification, vendor-neutral GPU compute, and LLVM 23.",
      openNavAria: "Open navigation",
      brandHomeAria: "Demantoid Home",
      mainNavAria: "Main navigation",
      navHome: "Home",
      navGuide: "Tutorial",
      navStdlib: "Std Library",
      navCli: "CLI & Optimizer",
      searchAria: "Search documentation",
      searchTrigger: "Search guides, std/, CLI...",
      progressTitle: "Tutorial progress",
      lessonsWord: "lessons",
      langSwitcherAria: "Documentation language",
      themeToggleAria: "Toggle light or dark theme",
      themeToggleTitle: "Toggle theme",
      footerHtml:
        "<strong>Demantoid</strong> · 5-layer memory safety · Native formal verification · LLVM 23 compilation · Zero web dependencies",
      searchModalAria: "Instant search",
      searchPlaceholder: "Search chapters, sections, dm commands, or std.* modules...",
      searchHintsHtml:
        "<span><kbd>↑</kbd> <kbd>↓</kbd> navigate</span><span><kbd>Enter</kbd> open</span><span><kbd>Esc</kbd> close</span>",
      searchResultsCount: function (n) { return n + (n === 1 ? " result" : " results"); },
      searchEmpty: function (q) { return 'No matches found for "' + q + '".'; },
      searchKindChapter: "Chapter",
      searchKindSection: "Section",
      chapterAbbrev: "Ch.",
      defaultExampleFile: "example.dm",
      copy: "Copy",
      copied: "✓ Copied",
      codeBadgeTested: "✓ Tested",
      codeBadgeTestedTitle: "Checked with dm check in CI",
      codeBadgeVerified: "✓ Verified",
      codeBadgeVerifiedTitle: "Mathematically proved with dm verify",
      codeBadgeRejected: "✕ Contract broken",
      codeBadgeRejectedTitle: "Rejected at compile time — no binary is produced",
      contractGuardEyebrow: "Compiler Gate · Compile-Time Rejection",
      contractGuardBrokenLabel: "Bug introduced",
      contractGuardDiagLabel: "Compiler output",
      contractGuardExitBadge: "✕ exit 1 · Build blocked",
      contractGuardWhyLabel: "What the compiler just proved",
      copyImport: "Copy import",
      toastCopied: "Copied to clipboard",
      toastCopyFailed: "Could not copy automatically",
      toastChapterDone: "Chapter marked as completed",
      toastChapterPending: "Chapter marked as incomplete",
      toastLangSwitched: "Language switched to English",
      calloutTitles: {
        tip: "Practical Tip",
        verified: "Formal Verifier Guarantee",
        warning: "Important",
        no_alloc: "Bare-Metal Mode (no_alloc)",
        info: "Note"
      },
      compareBefore: "Before",
      compareAfter: "After",
      quizTitle: "Knowledge Check",
      quizScore: function (done, total) { return done + "/" + total + " solved"; },
      quizCorrect: "✓ Correct! ",
      quizWrong: "✕ Almost — check the detail: ",
      sidebarAria: "Tutorial chapters",
      sidebarProgress: "Tutorial progress",
      sidebarSections: "Sections",
      sidebarStdlibLabel: "Standard Library (std/)",
      sidebarCliLabel: "CLI & LLVM Optimizer",
      sidebarMoreChapters: "More Chapters",
      heroEyebrow: "Native LLVM 23 Compilation · Zero-Dependency Formal Verification",
      heroTitleHtml: 'Fast as C.<br>Safe as Rust.<br><span class="gradient-text">Clear as Ruby.</span>',
      heroCtaStart: "Start Tutorial →",
      heroCtaContinue: function (num) { return "Continue Ch. " + num + " →"; },
      heroCtaStdlib: function (n) { return "Explore " + n + " std/ modules"; },
      heroCtaCli: "CLI Reference",
      heroTabsTitle: "Demantoid at a glance",
      heroTabEveryday: "Everyday Syntax",
      heroTabMvs: "Zero-GC MVS",
      heroTabProofs: "Formal Proofs",
      heroTabGpu: "GPU Kernel",
      heroTabEverydayCaption:
        "Ruby + TypeScript ergonomics with static typing, `with` updates, `{ a, b }` destructuring, and zero-GC inline blocks.",
      heroTabMvsCaption:
        "Exclusive `mut` borrows, 2nd-class `StrView`, and deterministic RAII (`defer` / `Drop`) — zero GC pauses and zero `<'a>` lifetimes.",
      heroTabProofsCaption:
        "MVS guarantees `mut from` and `mut to` never alias: `dm verify` proves balance conservation and `dm build --verified -O3` emits `noalias` + `willreturn`.",
      heroTabGpuCaption:
        "Write one `verified gpu kernel def` and compile via LLVM 23 to NVIDIA PTX, AMD AMDGCN, Vulkan/OpenCL SPIR-V, or CPU fallback.",
      startStripTitle: "Choose Your Starting Point",
      startCards: [
        {
          eyebrow: "New to Demantoid",
          title: "Install & 15-Minute Tour",
          desc: "Get `dm` running, write Hello World, and walk through structs, ranges, `try`, and your first verified function.",
          cta: "Start the tour →",
          href: "#guide/install-and-tour"
        },
        {
          eyebrow: "Experienced Engineer",
          title: "Coming from Rust, Go, Ruby, TS or C++",
          desc: "Side-by-side mental-model bridges, idiom translation matrix, and the Top 6 Gotchas to skip day-one friction.",
          cta: "Map your instincts →",
          href: "#guide/coming-from-other-languages"
        },
        {
          eyebrow: "API Reference",
          title: "Explore the 67-Module Stdlib",
          desc: "Browse all 12 domains — `no_alloc` core, collections, crypto, HTTP/TLS, SQLite, SIMD, and `std.ml` GPU kernels.",
          cta: "Open std/ explorer →",
          href: "#stdlib"
        }
      ],
      homePipelineTitle: "How Your Formal Proofs Accelerate LLVM 23",
      roadmapTitle: "Interactive Learning Path",
      roadmapSubtitle: "Progress step by step, solve mini-challenges, and keep your progress saved locally in the browser.",
      roadmapBadge: function (done, total, pct) { return done + "/" + total + " completed (" + pct + "%)"; },
      roadmapFilterAll: "All",
      roadmapFilterBeginner: "Beginner",
      roadmapFilterIntermediate: "Intermediate",
      roadmapFilterAdvanced: "Advanced",
      chapterCardNum: function (n) { return "CHAPTER " + String(n || "").padStart(2, "0"); },
      chapterDoneBadge: "✓ Completed",
      chapterDefaultLevel: "Guide",
      readMinutes: function (m) { return m + " min read"; },
      challengesLink: function (n) { return n + (n === 1 ? " challenge →" : " challenges →"); },
      readLink: "Read →",
      chapterBadge: function (n) { return "Chapter " + n; },
      chapterBtnDone: "✓ Chapter completed",
      chapterBtnMark: "○ Mark as completed",
      chapterBtnQuiz: function (n) { return "✦ Jump to challenges (" + n + ")"; },
      sectionAnchorAria: "Link to section",
      pagerAria: "Chapter navigation",
      pagerPrev: "← Previous",
      pagerNext: "Next →",
      tocAria: "On this page",
      tocTitle: "On this page",
      tocQuiz: function (n) { return "✦ Challenges (" + n + ")"; },
      stdlibPageTitle: "Standard Library — Demantoid",
      stdlibHeading: "Standard Library Reference",
      stdlibSubtitleHtml: function (n, types, fns) {
        return "Complete reference for all <strong>" + n + " official modules</strong> in <code>std/</code> (" + types + " types &amp; traits · " + fns + " public functions &amp; methods).";
      },
      stdlibShowing: function (shown, total) { return "Showing " + shown + " of " + total; },
      stdlibSearchPlaceholder: "Filter modules, types, functions...",
      stdlibModuleFilterPlaceholder: "Filter types & functions in this module...",
      stdlibOnlyNoAlloc: "◆ no_alloc",
      stdlibOnlyVerified: "✓ verified",
      stdlibAllDomains: "All",
      stdlibEmptyTitle: "No results",
      stdlibEmptyBody: "No module matches the current filters. Try clearing the search query or switching domains.",
      stdlibSourceFile: "Source:",
      stdlibOverviewTitle: "Overview",
      stdlibExamplesTitle: "Practical Examples",
      stdlibConstantsTitle: "Constants",
      stdlibTypesTitle: "Types, Structs, Enums & Traits",
      stdlibExtensionsTitle: "Type Extensions (extend)",
      stdlibFunctionsTitle: "Functions",
      stdlibImplementsLabel: "Implements:",
      stdlibFieldsLabel: "Fields",
      stdlibVariantsLabel: "Variants",
      stdlibInvariantsLabel: "Struct Invariants",
      stdlibMethodsCount: function (n) { return n + (n === 1 ? " method" : " methods"); },
      stdlibReferenceLink: "Reference →",
      stdlibAllModulesLink: "← All 67 modules",
      conceptWhy: "Why it exists",
      conceptWhen: "When to use it",
      conceptHow: "How it works",
      stdlibTypesLabel: "Key Types & Traits",
      stdlibFunctionsLabel: "Functions & Methods",
      stdlibUsageExample: " — example",
      cliPageTitle: "CLI & LLVM 23 Optimizer — Demantoid",
      cliHeadingHtml: "Demantoid CLI (<code>dm</code>) &amp; LLVM 23 Optimizer",
      cliSubtitle: "Every compiler subcommand, formal verifier flag, TCB auditor, and proof-guided optimization stage.",
      cliCommandsCount: function (n) { return n + " commands"; },
      cliSeeTutorial: "Read walkthrough in tutorial →",
      cliPipelineTitle: "Interactive Pipeline: Formal Verifier → LLVM 23",
      defaultPipelineTitle: "Interactive Pipeline: Formal Verifier → LLVM 23 Optimizer",
      fallbackBannerHtml:
        "<strong>Preview mode:</strong> some data files for the active language are missing. Loaded fallback content."
    },
    es: {
      siteTitle: "Demantoid — Tutorial Oficial y Documentación",
      siteDescription:
        "Tutorial interactivo, guía de referencia y catálogo completo de la librería estándar de Demantoid: memoria segura sin GC, verificación formal nativa y LLVM 23.",
      openNavAria: "Abrir navegación",
      brandHomeAria: "Inicio de Demantoid",
      mainNavAria: "Navegación principal",
      navHome: "Inicio",
      navGuide: "Tutorial",
      navStdlib: "Librería Std",
      navCli: "CLI y Optimizador",
      searchAria: "Buscar en la documentación",
      searchTrigger: "Buscar guías, std/, CLI...",
      progressTitle: "Progreso del tutorial",
      lessonsWord: "lecciones",
      langSwitcherAria: "Idioma de la documentación",
      themeToggleAria: "Cambiar tema claro u oscuro",
      themeToggleTitle: "Cambiar tema",
      footerHtml:
        "<strong>Demantoid</strong> · Memoria segura en 5 capas · Verificación formal nativa · Compilación LLVM 23 · Cero dependencias web",
      searchModalAria: "Buscador instantáneo",
      searchPlaceholder: "Buscar capítulos, secciones, comandos dm o módulos std.*...",
      searchHintsHtml:
        "<span><kbd>↑</kbd> <kbd>↓</kbd> navegar</span><span><kbd>Enter</kbd> abrir</span><span><kbd>Esc</kbd> cerrar</span>",
      searchResultsCount: function (n) { return n + (n === 1 ? " resultado" : " resultados"); },
      searchEmpty: function (q) { return 'No se encontraron coincidencias para "' + q + '".'; },
      searchKindChapter: "Capítulo",
      searchKindSection: "Sección",
      chapterAbbrev: "Cap.",
      defaultExampleFile: "ejemplo.dm",
      copy: "Copiar",
      copied: "✓ Copiado",
      codeBadgeTested: "✓ Probado",
      codeBadgeTestedTitle: "Comprobado con dm check en CI",
      codeBadgeVerified: "✓ Verificado",
      codeBadgeVerifiedTitle: "Demostrado matemáticamente con dm verify",
      codeBadgeRejected: "✕ Contrato roto",
      codeBadgeRejectedTitle: "Rechazado en compilación — no se genera ningún binario",
      contractGuardEyebrow: "Barrera del Compilador · Rechazo Estático",
      contractGuardBrokenLabel: "Error introducido",
      contractGuardDiagLabel: "Salida del compilador",
      contractGuardExitBadge: "✕ exit 1 · Compilación bloqueada",
      contractGuardWhyLabel: "Qué acaba de demostrar el compilador",
      copyImport: "Copiar import",
      toastCopied: "Copiado al portapapeles",
      toastCopyFailed: "No se pudo copiar automáticamente",
      toastChapterDone: "Capítulo marcado como completado",
      toastChapterPending: "Capítulo marcado como pendiente",
      toastLangSwitched: "Idioma cambiado a Español",
      calloutTitles: {
        tip: "Consejo práctico",
        verified: "Garantía del Verificador Formal",
        warning: "Importante",
        no_alloc: "Modo Bare-Metal (no_alloc)",
        info: "Nota"
      },
      compareBefore: "Antes",
      compareAfter: "Después",
      quizTitle: "Mini-retos de comprobación",
      quizScore: function (done, total) { return done + "/" + total + " acertados"; },
      quizCorrect: "✓ ¡Correcto! ",
      quizWrong: "✕ Casi — revisa el detalle: ",
      sidebarAria: "Capítulos del tutorial",
      sidebarProgress: "Progreso del tutorial",
      sidebarSections: "Secciones",
      sidebarStdlibLabel: "Librería Estándar (std/)",
      sidebarCliLabel: "CLI y Optimizador LLVM",
      sidebarMoreChapters: "Más capítulos",
      heroEyebrow: "Compilado Nativo LLVM 23 · Verificación Formal Sin Dependencias",
      heroTitleHtml: 'Rápido como C.<br>Seguro como Rust.<br><span class="gradient-text">Claro como Ruby.</span>',
      heroCtaStart: "Empezar Tutorial →",
      heroCtaContinue: function (num) { return "Continuar Cap. " + num + " →"; },
      heroCtaStdlib: function (n) { return "Explorar " + n + " módulos std/"; },
      heroCtaCli: "Referencia CLI",
      heroTabsTitle: "Demantoid de un vistazo",
      heroTabEveryday: "Sintaxis Diaria",
      heroTabMvs: "MVS sin GC",
      heroTabProofs: "Pruebas Formales",
      heroTabGpu: "Kernel GPU",
      heroTabEverydayCaption:
        "Ergonomía Ruby + TypeScript con tipado estático, actualizaciones `with`, desestructuración `{ a, b }` y bloques inline sin GC.",
      heroTabMvsCaption:
        "Préstamos `mut` exclusivos, `StrView` de 2ª clase y RAII determinista (`defer` / `Drop`) — cero pausas de GC y cero lifetimes `<'a>`.",
      heroTabProofsCaption:
        "MVS garantiza que `mut from` y `mut to` nunca hacen aliasing: `dm verify` prueba la conservación y `dm build --verified -O3` emite `noalias` + `willreturn`.",
      heroTabGpuCaption:
        "Escribe un `verified gpu kernel def` y compila vía LLVM 23 a NVIDIA PTX, AMD AMDGCN, SPIR-V o respaldo CPU.",
      startStripTitle: "Elige Tu Punto de Partida",
      startCards: [
        {
          eyebrow: "Nuevo en Demantoid",
          title: "Instalación y Tour de 15 Minutos",
          desc: "Instala `dm`, escribe tu Hola Mundo y recorre structs, rangos, `try` y tu primera función verificada.",
          cta: "Empezar el tour →",
          href: "#guide/install-and-tour"
        },
        {
          eyebrow: "Ingeniero con Experiencia",
          title: "Desde Rust, Go, Ruby, TS o C++",
          desc: "Puentes de modelo mental lado a lado, matriz de modismos y los 6 tropiezos para evitar fricción el día uno.",
          cta: "Traducir mis hábitos →",
          href: "#guide/coming-from-other-languages"
        },
        {
          eyebrow: "Referencia de API",
          title: "Explorar los 67 Módulos de std/",
          desc: "Navega los 12 dominios: núcleo `no_alloc`, colecciones, criptografía, HTTP/TLS, SQLite, SIMD y kernels `std.ml`.",
          cta: "Abrir explorador std/ →",
          href: "#stdlib"
        }
      ],
      homePipelineTitle: "Cómo tus pruebas formales aceleran LLVM 23",
      roadmapTitle: "Ruta de Aprendizaje Interactiva",
      roadmapSubtitle: "Avanza paso a paso, resuelve mini-retos y guarda tu progreso localmente en el navegador.",
      roadmapBadge: function (done, total, pct) { return done + "/" + total + " completados (" + pct + "%)"; },
      roadmapFilterAll: "Todos",
      roadmapFilterBeginner: "Básico",
      roadmapFilterIntermediate: "Intermedio",
      roadmapFilterAdvanced: "Avanzado",
      chapterCardNum: function (n) { return "CAPÍTULO " + String(n || "").padStart(2, "0"); },
      chapterDoneBadge: "✓ Completado",
      chapterDefaultLevel: "Guía",
      readMinutes: function (m) { return m + " min de lectura"; },
      challengesLink: function (n) { return n + (n === 1 ? " mini-reto →" : " mini-retos →"); },
      readLink: "Leer →",
      chapterBadge: function (n) { return "Capítulo " + n; },
      chapterBtnDone: "✓ Capítulo completado",
      chapterBtnMark: "○ Marcar como completado",
      chapterBtnQuiz: function (n) { return "✦ Ir a mini-retos (" + n + ")"; },
      sectionAnchorAria: "Enlace a sección",
      pagerAria: "Navegación entre capítulos",
      pagerPrev: "← Anterior",
      pagerNext: "Siguiente →",
      tocAria: "En esta página",
      tocTitle: "En esta página",
      tocQuiz: function (n) { return "✦ Mini-retos (" + n + ")"; },
      stdlibPageTitle: "Librería Estándar — Demantoid",
      stdlibHeading: "Referencia de la Librería Estándar",
      stdlibSubtitleHtml: function (n, types, fns) {
        return "Referencia completa de los <strong>" + n + " módulos oficiales</strong> de <code>std/</code> (" + types + " tipos y traits · " + fns + " funciones y métodos públicos).";
      },
      stdlibShowing: function (shown, total) { return "Mostrando " + shown + " de " + total; },
      stdlibSearchPlaceholder: "Filtrar módulos, tipos, funciones...",
      stdlibModuleFilterPlaceholder: "Filtrar tipos y funciones de este módulo...",
      stdlibOnlyNoAlloc: "◆ no_alloc",
      stdlibOnlyVerified: "✓ verified",
      stdlibAllDomains: "Todos",
      stdlibEmptyTitle: "Sin resultados",
      stdlibEmptyBody: "Ningún módulo coincide con los filtros actuales. Prueba limpiando la búsqueda o cambiando de dominio.",
      stdlibSourceFile: "Fuente:",
      stdlibOverviewTitle: "Resumen",
      stdlibExamplesTitle: "Ejemplos prácticos",
      stdlibConstantsTitle: "Constantes",
      stdlibTypesTitle: "Tipos, Structs, Enums y Traits",
      stdlibExtensionsTitle: "Extensiones de tipo (extend)",
      stdlibFunctionsTitle: "Funciones",
      stdlibImplementsLabel: "Implementa:",
      stdlibFieldsLabel: "Campos",
      stdlibVariantsLabel: "Variantes",
      stdlibInvariantsLabel: "Invariantes del struct",
      stdlibMethodsCount: function (n) { return n + (n === 1 ? " método" : " métodos"); },
      stdlibReferenceLink: "Referencia →",
      stdlibAllModulesLink: "← Todos los módulos",
      conceptWhy: "Por qué existe",
      conceptWhen: "Cuándo usarlo",
      conceptHow: "Cómo funciona",
      stdlibTypesLabel: "Tipos y Traits clave",
      stdlibFunctionsLabel: "Funciones y métodos",
      stdlibUsageExample: " — ejemplo",
      cliPageTitle: "CLI y Optimizador LLVM 23 — Demantoid",
      cliHeadingHtml: "CLI de Demantoid (<code>dm</code>) y Optimizador LLVM 23",
      cliSubtitle: "Todos los subcomandos del compilador, verificador formal, auditor TCB y pipeline de optimización guiada por pruebas.",
      cliCommandsCount: function (n) { return n + " comandos"; },
      cliSeeTutorial: "Ver explicación en el tutorial →",
      cliPipelineTitle: "Pipeline Interactivo: Verificador Formal → LLVM 23",
      defaultPipelineTitle: "Pipeline Interactivo: Verificador Formal → Optimizador LLVM 23",
      fallbackBannerHtml:
        "<strong>Modo vista previa:</strong> faltan algunos archivos de datos para el idioma activo. Se cargó contenido de respaldo."
    }
  };

  /* ==========================================================================
   * Interactive Verifier -> LLVM 23 Optimizer Pipeline Data (EN + ES)
   * ========================================================================== */
  var PIPELINE_PRESETS_BY_LANG = {
    en: [
      {
        id: "all",
        label: "Full flow",
        stages: [
          {
            step: "01 · .dm Source",
            name: "Contracts & MVS",
            sub: "requires, ensures, invariant, total, exclusive mut, no_alloc",
            detailTitle: "Properties Declared in Demantoid",
            detailText:
              "Source code declares mathematical pre/post-conditions, struct/loop invariants, guaranteed termination (`total`), exclusive mutability (`mut`), and zero-heap boundaries (`no_alloc`).",
            tags: ["requires", "ensures", "total", "mut (MVS)", "no_alloc"],
            lang: "dm",
            code: "verified total def clamp_pct(x: Int64) -> res: Int64\n  requires 0 <= x && x <= 10_000\n  ensures  0 <= res && res <= 100\n\n  x / 100\nend"
          },
          {
            step: "02 · Verification",
            name: "demantoid-verify",
            sub: "LIA/GMI, ROW arrays, ADTs, while/forall in pure Rust",
            detailTitle: "Mathematical Proofs Without an External Solver",
            detailText:
              "The native verifier lowers the body to pure functional VIR and discharges every obligation (division safety, ranges, invariants, termination). On failure, it emits a concrete counterexample.",
            tags: ["0 SMT deps", "LIA + GMI", "ROW Arrays", "Counterexamples"],
            lang: "bash",
            code: "$ dm verify clamp.dm --emit-cert certs/\n✓ clamp_pct [verified, total] (1.4 ms)\n  proved: divisor != 0, 0 <= res <= 100"
          },
          {
            step: "03 · LLVM 23 IR",
            name: "demantoid-opt → IR",
            sub: "@llvm.assume, range, willreturn, noalias, nofree, nsw/nuw",
            detailTitle: "Proved Facts Injected as LLVM 23 Metadata",
            detailText:
              "Strictly for verified functions and trap-free pure expressions, the compiler lowers proved facts into standard LLVM 23 attributes to unlock aggressive passes with zero UB.",
            tags: ["@llvm.assume", "range(i64 0, 101)", "willreturn", "noalias", "nofree"],
            lang: "llvm",
            code: "define i64 @clamp_pct(i64 range(i64 0, 10001) %x)\n       local_unnamed_addr #0 { ; willreturn nofree memory(none)\n  %ok = icmp ule i64 %x, 10000\n  call void @llvm.assume(i1 %ok)\n  %q = udiv i64 %x, 100\n  ret i64 %q\n}"
          },
          {
            step: "04 · Native Binary",
            name: "Machine Code -O3",
            sub: "Zero redundant bounds checks, SIMD, dead branches eliminated",
            detailTitle: "C/Rust Performance with Mathematical Guarantees",
            detailText:
              "With `--verified -O3`, LLVM eliminates impossible checks, strength-reduces divisions into reciprocal multiplies, auto-vectorizes loops via `noalias`, and targets 6 CPU architectures.",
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
          detailTitle: "requires + where types → @llvm.assume + range(iN lo, hi)",
          detailText:
            "Pure preconditions and refinement types (`where self > 0`) feed `range(...)` and `@llvm.assume` into LLVM 23, pruning dead branches and redundant overflow guards.",
          tags: ["@llvm.assume", "range(i64 1, ...)", "nsw / nuw", "Dead Branch Elision"],
          lang: "llvm",
          code: "; From: requires 1 <= n && n <= 1024\n%c1 = icmp sge i64 %n, 1\n%c2 = icmp sle i64 %n, 1024\n%ok = and i1 %c1, %c2\ncall void @llvm.assume(i1 %ok)"
        }
      },
      {
        id: "total",
        label: "total + pure",
        focusStage: 2,
        override: {
          detailTitle: "total / pure → willreturn + memory(none) / memory(read)",
          detailText:
            "A `verified total` function guarantees trap-free termination (`willreturn`). When pure, LLVM also receives `memory(none)` or `memory(read)` enabling loop hoisting, LICM, and CSE.",
          tags: ["willreturn", "nounwind", "memory(none)", "Loop Hoisting"],
          lang: "llvm",
          code: "define i64 @compute_fee(i64 %amt, i64 range(i64 0, 10001) %bps)\n       #0 ; willreturn nounwind memory(none)\n{\n  ; safe to hoist out of loops and eliminate if unused\n}"
        }
      },
      {
        id: "mvs",
        label: "MVS (mut)",
        focusStage: 2,
        override: {
          detailTitle: "Exclusive MVS → noalias + nonnull + dereferenceable + readonly",
          detailText:
            "Mutable Value Semantics statically forbids aliasing between `mut` parameters and immutable borrows. LLVM receives `noalias` and `readonly`, unlocking automatic SIMD vectorization.",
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
          detailTitle: "no_alloc → nofree + deterministic bare-metal execution",
          detailText:
            "`no_alloc` modules and functions guarantee zero dynamic allocations or `free` calls. LLVM leverages `nofree` to keep pointers valid across calls without reloading memory.",
          tags: ["nofree", "Bare-metal", "std.core.*", "Zero heap"],
          lang: "llvm",
          code: "define void @uart_push(ptr noalias nonnull %ring, i8 %byte)\n       #1 ; nofree willreturn nounwind"
        }
      }
    ],
    es: [
      {
        id: "all",
        label: "Flujo completo",
        stages: [
          {
            step: "01 · Fuente .dm",
            name: "Contratos & MVS",
            sub: "requires, ensures, invariant, total, mut exclusivo, no_alloc",
            detailTitle: "Propiedades declaradas en Demantoid",
            detailText:
              "El código expresa pre/post-condiciones matemáticas, invariantes de struct/bucle, terminación garantizada (`total`), exclusividad mutable (`mut`) y ausencia de heap (`no_alloc`).",
            tags: ["requires", "ensures", "total", "mut (MVS)", "no_alloc"],
            lang: "dm",
            code: "verified total def clamp_pct(x: Int64) -> res: Int64\n  requires 0 <= x && x <= 10_000\n  ensures  0 <= res && res <= 100\n\n  x / 100\nend"
          },
          {
            step: "02 · Verificación",
            name: "demantoid-verify",
            sub: "LIA/GMI, arrays ROW, ADTs, while/forall en Rust puro",
            detailTitle: "Pruebas matemáticas sin solver externo",
            detailText:
              "El verificador nativo traduce el cuerpo a VIR funcional puro y demuestra cada obligación (división segura, rangos, invariantes y terminación). Si falla, emite un contraejemplo concreto.",
            tags: ["0 deps SMT", "LIA + GMI", "ROW Arrays", "Contraejemplos"],
            lang: "bash",
            code: "$ dm verify clamp.dm --emit-cert certs/\n✓ clamp_pct [verified, total] (1.4 ms)\n  proved: divisor != 0, 0 <= res <= 100"
          },
          {
            step: "03 · LLVM 23 IR",
            name: "demantoid-opt → IR",
            sub: "@llvm.assume, range, willreturn, noalias, nofree, nsw/nuw",
            detailTitle: "Hechos probados inyectados como metadatos LLVM 23",
            detailText:
              "Solo sobre funciones verificadas y expresiones puras sin traps, el compilador baja los hechos demostrados a atributos estándar de LLVM 23 para desbloquear pases agresivos sin UB.",
            tags: ["@llvm.assume", "range(i64 0, 101)", "willreturn", "noalias", "nofree"],
            lang: "llvm",
            code: "define i64 @clamp_pct(i64 range(i64 0, 10001) %x)\n       local_unnamed_addr #0 { ; willreturn nofree memory(none)\n  %ok = icmp ule i64 %x, 10000\n  call void @llvm.assume(i1 %ok)\n  %q = udiv i64 %x, 100\n  ret i64 %q\n}"
          },
          {
            step: "04 · Binario Nativo",
            name: "Código Máquina -O3",
            sub: "Sin bounds checks redundantes, SIMD y branches muertos borrados",
            detailTitle: "Rendimiento C/Rust con garantías matemáticas",
            detailText:
              "Con `--verified -O3`, LLVM elimina comprobaciones imposibles, reemplaza divisiones por multiplicación recíproca, vectoriza bucles con `noalias` y genera binarios nativos para 6 arquitecturas.",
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
          detailText:
            "Las precondiciones puras y tipos de refinamiento (`where self > 0`) alimentan `range(...)` y `@llvm.assume` en LLVM 23, permitiendo podar ramas muertas y comprobaciones de desbordamiento.",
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
          detailText:
            "Una función `verified total` garantiza terminación sin traps (`willreturn`). Si además es pura, LLVM recibe `memory(none)` o `memory(read)` para hoisting, CSE y licm en bucles.",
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
          detailText:
            "Mutable Value Semantics prohíbe en compilación el aliasing entre parámetros `mut` y referencias inmutables. LLVM recibe `noalias` y `readonly`, habilitando vectorización SIMD automática.",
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
          detailText:
            "Los módulos y funciones `no_alloc` garantizan cero asignaciones dinámicas ni `free`. LLVM aprovecha `nofree` para mantener punteros válidos a través de llamadas sin recargar memoria.",
          tags: ["nofree", "Bare-metal", "std.core.*", "Zero heap"],
          lang: "llvm",
          code: "define void @uart_push(ptr noalias nonnull %ring, i8 %byte)\n       #1 ; nofree willreturn nounwind"
        }
      }
    ]
  };

  /* ==========================================================================
   * Minimal Fallback Data (used only if data/<lang>/*.js is missing)
   * ========================================================================== */
  var FALLBACK_GUIDE = {
    meta: {
      version: "0.2.0",
      title: "Demantoid",
      tagline:
        "Deterministic MVS memory safety without GC or <'a>, native LLVM 23 compilation, and a built-in mathematical contract verifier.",
      stats: [
        { value: "67", label: "std/ Modules" },
        { value: "350+", label: "Native Theorems" },
        { value: "0 GC", label: "MVS + RAII" },
        { value: "LLVM 23", label: "6 Targets" }
      ]
    },
    cliCommands: [],
    parts: [{ id: "fundamentos", title: "Part I · Fundamentals" }],
    chapters: []
  };

  var FALLBACK_STDLIB = {
    domains: [],
    modules: []
  };

  /* ==========================================================================
   * Language & Locale Resolution
   * ========================================================================== */
  function detectInitialLang() {
    try {
      var params = new URLSearchParams(global.location ? global.location.search : "");
      var qLang = params.get("lang");
      if (SUPPORTED_LANGS.indexOf(qLang) !== -1) {
        try { localStorage.setItem(STORAGE_LANG, qLang); } catch (e) {}
        return qLang;
      }
    } catch (e) {}
    try {
      var saved = localStorage.getItem(STORAGE_LANG);
      if (SUPPORTED_LANGS.indexOf(saved) !== -1) return saved;
    } catch (e) {}
    return "en";
  }

  /* ==========================================================================
   * State & LocalStorage Persistence
   * ========================================================================== */
  var state = {
    lang: detectInitialLang(),
    route: { view: "home", param: "", anchor: "" },
    progress: loadProgress(),
    stdlibFilter: {
      query: "",
      moduleQuery: "",
      domain: "all",
      onlyNoAlloc: false,
      onlyVerified: false
    },
    pipeline: {
      preset: "all",
      stageIdx: 0
    },
    roadmapLevel: "all",
    search: {
      open: false,
      query: "",
      selectedIndex: 0,
      results: []
    },
    drawerOpen: false
  };

  function ui() {
    return UI_STRINGS[state.lang] || UI_STRINGS.en;
  }

  function getLocaleBundle(lang) {
    var root = global.DEMANTOID_I18N || {};
    return root[lang] || root.en || root.es || {};
  }

  function getGuide() {
    var bundle = getLocaleBundle(state.lang);
    if (bundle.guide && Array.isArray(bundle.guide.chapters) && bundle.guide.chapters.length > 0) {
      return bundle.guide;
    }
    var fallbackBundle = getLocaleBundle(state.lang === "en" ? "es" : "en");
    if (fallbackBundle.guide && Array.isArray(fallbackBundle.guide.chapters) && fallbackBundle.guide.chapters.length > 0) {
      return fallbackBundle.guide;
    }
    return FALLBACK_GUIDE;
  }

  function getStdlib() {
    var bundle = getLocaleBundle(state.lang);
    if (bundle.stdlib && Array.isArray(bundle.stdlib.modules) && bundle.stdlib.modules.length > 0) {
      return bundle.stdlib;
    }
    var fallbackBundle = getLocaleBundle(state.lang === "en" ? "es" : "en");
    if (fallbackBundle.stdlib && Array.isArray(fallbackBundle.stdlib.modules) && fallbackBundle.stdlib.modules.length > 0) {
      return fallbackBundle.stdlib;
    }
    return FALLBACK_STDLIB;
  }

  function hasRealDataForLang(lang) {
    var bundle = (global.DEMANTOID_I18N || {})[lang];
    return Boolean(
      bundle &&
      bundle.guide &&
      Array.isArray(bundle.guide.chapters) &&
      bundle.guide.chapters.length > 0 &&
      bundle.stdlib &&
      Array.isArray(bundle.stdlib.modules) &&
      bundle.stdlib.modules.length > 0
    );
  }

  function getCliCommands() {
    var g = getGuide();
    return Array.isArray(g.cliCommands) ? g.cliCommands : [];
  }

  function getPipelinePresets() {
    return PIPELINE_PRESETS_BY_LANG[state.lang] || PIPELINE_PRESETS_BY_LANG.en;
  }

  function syncStaticChrome() {
    var t = ui();
    document.documentElement.setAttribute("lang", state.lang);

    var metaDesc = document.querySelector('meta[name="description"]');
    if (metaDesc) metaDesc.setAttribute("content", t.siteDescription);

    var menuBtn = document.getElementById("mobile-menu-btn");
    if (menuBtn) menuBtn.setAttribute("aria-label", t.openNavAria);

    var brandLink = document.getElementById("brand-link");
    if (brandLink) brandLink.setAttribute("aria-label", t.brandHomeAria);

    var topNav = document.getElementById("top-nav");
    if (topNav) topNav.setAttribute("aria-label", t.mainNavAria);

    var navLabels = {
      navHome: t.navHome,
      navGuide: t.navGuide,
      navStdlib: t.navStdlib,
      navCli: t.navCli
    };
    document.querySelectorAll("[data-i18n]").forEach(function (el) {
      var key = el.getAttribute("data-i18n");
      if (key && navLabels[key]) el.textContent = navLabels[key];
    });

    var searchTrigger = document.getElementById("search-trigger");
    if (searchTrigger) searchTrigger.setAttribute("aria-label", t.searchAria);

    var searchTriggerLabel = document.getElementById("search-trigger-label");
    if (searchTriggerLabel) searchTriggerLabel.textContent = t.searchTrigger;

    var progressPill = document.getElementById("header-progress-pill");
    if (progressPill) progressPill.setAttribute("title", t.progressTitle);

    var langSwitcher = document.getElementById("lang-switcher");
    if (langSwitcher) langSwitcher.setAttribute("aria-label", t.langSwitcherAria);

    document.querySelectorAll(".lang-btn[data-lang]").forEach(function (btn) {
      var isAct = btn.getAttribute("data-lang") === state.lang;
      btn.classList.toggle("active", isAct);
      btn.setAttribute("aria-pressed", isAct ? "true" : "false");
    });

    var themeBtn = document.getElementById("theme-toggle");
    if (themeBtn) {
      themeBtn.setAttribute("aria-label", t.themeToggleAria);
      themeBtn.setAttribute("title", t.themeToggleTitle);
    }

    var footerText = document.getElementById("footer-text");
    if (footerText) footerText.innerHTML = t.footerHtml;

    var searchModal = document.getElementById("search-modal");
    if (searchModal) searchModal.setAttribute("aria-label", t.searchModalAria);

    var searchInput = document.getElementById("search-modal-input");
    if (searchInput) searchInput.setAttribute("placeholder", t.searchPlaceholder);

    var searchHints = document.getElementById("search-hints");
    if (searchHints) searchHints.innerHTML = t.searchHintsHtml;
  }

  function setLanguage(lang) {
    if (SUPPORTED_LANGS.indexOf(lang) === -1 || lang === state.lang) return;
    state.lang = lang;
    try { localStorage.setItem(STORAGE_LANG, lang); } catch (e) {}
    syncStaticChrome();
    buildSearchIndex();
    renderCurrentRoute({ preserveScroll: true });
    if (state.search.open) renderSearchResults();
    showToast(ui().toastLangSwitched);
  }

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
    var t = ui();
    var idx = state.progress.completed.indexOf(slug);
    if (idx === -1) {
      state.progress.completed.push(slug);
      showToast(t.toastChapterDone);
    } else {
      state.progress.completed.splice(idx, 1);
      showToast(t.toastChapterPending);
    }
    saveProgress();
  }

  function getProgressStats() {
    var chapters = getGuide().chapters || [];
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
      pillText.textContent = stats.done + "/" + stats.total + " " + ui().lessonsWord;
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
    var codeSlots = [];
    var escaped = escapeHtml(String(text));
    escaped = escaped.replace(/`([^`]+)`/g, function (_, code) {
      var token = "@@CODE" + codeSlots.length + "@@";
      codeSlots.push('<code class="inline-code">' + code + "</code>");
      return token;
    });
    escaped = escaped.replace(/\[([^\]]+)\]\(([^)]+)\)/g, function (_, label, href) {
      if (noLinks) return label;
      var trimmed = href.trim();
      var isSafe = trimmed.startsWith("#") || trimmed.startsWith("https://") || trimmed.startsWith("http://");
      if (!isSafe) return label;
      var external = trimmed.startsWith("http") ? ' target="_blank" rel="noopener noreferrer"' : "";
      return '<a href="' + trimmed + '"' + external + ">" + label + "</a>";
    });
    escaped = escaped.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
    escaped = escaped.replace(/(^|[^*])\*([^*\n]+)\*/g, "$1<em>$2</em>");
    escaped = escaped.replace(/@@CODE(\d+)@@/g, function (_, idx) {
      return codeSlots[Number(idx)] || "";
    });
    return escaped;
  }

  function encodeCopyPayload(code) {
    return encodeURIComponent(String(code || ""));
  }

  function renderCodeBlock(opts) {
    var t = ui();
    var lang = (opts.lang || "dm").toLowerCase();
    var title = opts.title || (lang === "dm" ? t.defaultExampleFile : lang);
    var highlighted = HL.highlight(opts.code || "", lang);
    var langLabel = lang === "dm" ? "Demantoid" : lang.toUpperCase();
    var html = '<div class="code-card">';
    html += '<div class="code-header">';
    html += '<div class="code-header-left">';
    html += '<span class="code-dots" aria-hidden="true"><span></span><span></span><span></span></span>';
    html += '<span class="code-title">' + renderInlineMarkdown(title, { noLinks: true }) + "</span>";
    html += '<span class="code-lang-tag">' + escapeHtml(langLabel) + "</span>";
    html += "</div>";
    html += '<div class="code-header-right">';
    if (opts.verify) {
      html += '<span class="code-status-badge code-status-verified" title="' + escapeHtml(t.codeBadgeVerifiedTitle) + '">' + escapeHtml(t.codeBadgeVerified) + "</span>";
    } else if (opts.doctest) {
      html += '<span class="code-status-badge code-status-tested" title="' + escapeHtml(t.codeBadgeTestedTitle) + '">' + escapeHtml(t.codeBadgeTested) + "</span>";
    }
    html += '<button type="button" class="copy-btn" data-copy="' + encodeCopyPayload(opts.code) + '">';
    html += '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="9" y="9" width="13" height="13" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>';
    html += "<span>" + escapeHtml(t.copy) + "</span></button>";
    html += "</div>";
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
    var defaultTitles = ui().calloutTitles;
    var icon = icons[kind] || "ℹ";
    var title = block.title || defaultTitles[kind] || defaultTitles.info;
    return (
      '<div class="callout callout-' + escapeHtml(kind) + '">' +
      '<div class="callout-header"><span>' + icon + "</span><span>" + renderInlineMarkdown(title, { noLinks: true }) + "</span></div>" +
      '<div class="callout-body">' + renderInlineMarkdown(block.text || "") + "</div>" +
      "</div>"
    );
  }

  function getStdlibApi(modName) {
    var root = global.DEMANTOID_STDLIB_API || {};
    return modName ? (root[modName] || null) : root;
  }

  function renderConceptCards(block) {
    var t = ui();
    var html = '<div class="concept-grid">';
    if (block.why) {
      html += '<div class="concept-card concept-why"><div class="concept-label"><span>◆</span><span>' + escapeHtml(block.whyTitle || t.conceptWhy) + '</span></div><p class="concept-text">' + renderInlineMarkdown(block.why) + "</p></div>";
    }
    if (block.when) {
      html += '<div class="concept-card concept-when"><div class="concept-label"><span>◎</span><span>' + escapeHtml(block.whenTitle || t.conceptWhen) + '</span></div><p class="concept-text">' + renderInlineMarkdown(block.when) + "</p></div>";
    }
    if (block.how) {
      html += '<div class="concept-card concept-how"><div class="concept-label"><span>⚙</span><span>' + escapeHtml(block.howTitle || t.conceptHow) + '</span></div><p class="concept-text">' + renderInlineMarkdown(block.how) + "</p></div>";
    }
    html += "</div>";
    return html;
  }

  function renderTable(block) {
    var headers = Array.isArray(block.headers) ? block.headers : [];
    var rows = Array.isArray(block.rows) ? block.rows : [];
    var colCount = headers.length || (rows[0] ? rows[0].length : 0);
    var labelAttr = block.caption ? ' aria-label="' + escapeHtml(stripInlineMarkdown(block.caption)) + '"' : "";
    var plainHeaders = headers.map(function (h) { return stripInlineMarkdown(h); });
    var html = '<div class="table-card">';
    if (block.caption) {
      html += '<div class="table-caption">' + renderInlineMarkdown(block.caption) + "</div>";
    }
    html += '<div class="table-wrap" tabindex="0" role="region"' + labelAttr + ">";
    html += '<table class="doc-table" data-cols="' + colCount + '">';
    if (headers.length) {
      html += "<thead><tr>" + headers.map(function (h) {
        return '<th scope="col">' + renderInlineMarkdown(h) + "</th>";
      }).join("") + "</tr></thead>";
    }
    html += "<tbody>";
    rows.forEach(function (row) {
      html += "<tr>" + (Array.isArray(row) ? row : []).map(function (cell, idx) {
        var lbl = plainHeaders[idx] ? ' data-label="' + escapeHtml(plainHeaders[idx]) + '"' : "";
        return "<td" + lbl + ">" + renderInlineMarkdown(cell) + "</td>";
      }).join("") + "</tr>";
    });
    html += "</tbody></table></div></div>";
    return html;
  }

  function renderPipelineWidget(title) {
    var presets = getPipelinePresets();
    var preset = presets.find(function (p) { return p.id === state.pipeline.preset; }) || presets[0];
    var stages = presets[0].stages;
    var activeIdx = preset.id === "all" ? state.pipeline.stageIdx : (preset.focusStage != null ? preset.focusStage : 2);
    var activeStage = stages[activeIdx] || stages[0];
    var detail = preset.override || activeStage;

    var pipeTitle = title || ui().defaultPipelineTitle;
    var html = '<div class="pipeline-card" data-pipeline-root="true" data-pipeline-title="' + escapeHtml(pipeTitle) + '">';
    html += '<div class="pipeline-top">';
    html += '<h3 class="pipeline-title">';
    html += '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="var(--emerald-400)" stroke-width="2"><polygon points="12 2 22 8.5 18 22 6 22 2 8.5 12 2"/></svg>';
    html += "<span>" + renderInlineMarkdown(pipeTitle, { noLinks: true }) + "</span></h3>";
    html += '<div class="pipeline-filters">';
    presets.forEach(function (p) {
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

  var tabsBlockSeq = 0;

  function highlightWithBugLines(code, lang, bugLines) {
    var highlighted = HL.highlight(code || "", lang || "dm");
    if (!Array.isArray(bugLines) || !bugLines.length) return highlighted;
    var bugSet = new Set(bugLines.map(Number));
    var lines = highlighted.split("\n");
    var out = "";
    for (var i = 0; i < lines.length; i++) {
      var isBug = bugSet.has(i + 1);
      if (isBug) {
        out += '<span class="code-line-bug">' + lines[i] + "</span>";
      } else {
        out += lines[i];
        if (i < lines.length - 1) out += "\n";
      }
    }
    return out;
  }

  function renderContractGuard(block) {
    var cases = Array.isArray(block.cases) ? block.cases : [];
    if (!cases.length) return "";
    var t = ui();
    var groupId = "cguard-" + (++tabsBlockSeq);
    var html = '<div class="contract-guard" data-cg-group="' + groupId + '">';

    html += '<div class="cg-header">';
    html += '<div class="cg-header-copy">';
    html += '<div class="cg-eyebrow"><span class="cg-eyebrow-dot" aria-hidden="true">✕</span><span>' + escapeHtml(block.eyebrow || t.contractGuardEyebrow) + "</span></div>";
    if (block.title) {
      html += '<h3 class="cg-title">' + renderInlineMarkdown(block.title, { noLinks: true }) + "</h3>";
    }
    if (block.subtitle) {
      html += '<p class="cg-subtitle">' + renderInlineMarkdown(block.subtitle) + "</p>";
    }
    html += "</div></div>";

    html += '<div class="cg-tablist" role="tablist" aria-label="' + escapeHtml(stripInlineMarkdown(block.title || t.contractGuardEyebrow)) + '">';
    cases.forEach(function (c, idx) {
      var isAct = idx === 0;
      var tabId = groupId + "-tab-" + idx;
      html += '<button type="button" role="tab" class="cg-tab" id="' + tabId + '" aria-selected="' + (isAct ? "true" : "false") + '" tabindex="' + (isAct ? "0" : "-1") + '" data-cg-tab="' + groupId + '" data-cg-idx="' + idx + '">';
      html += '<span class="cg-tab-label">' + escapeHtml(c.label || ("Case " + (idx + 1))) + "</span>";
      if (c.errorCode) {
        html += '<span class="cg-tab-code">' + escapeHtml(c.errorCode) + "</span>";
      }
      html += "</button>";
    });
    html += "</div>";

    cases.forEach(function (c, idx) {
      var isAct = idx === 0;
      var tabId = groupId + "-tab-" + idx;
      html += '<div class="cg-panel" role="tabpanel" aria-labelledby="' + tabId + '" data-cg-panel="' + groupId + '" data-cg-idx="' + idx + '"' + (isAct ? "" : ' hidden="until-found"') + ">";
      html += '<div class="cg-panel-inner">';

      if (c.intro) {
        html += '<p class="cg-case-intro">' + renderInlineMarkdown(c.intro) + "</p>";
      }

      // Broken code card
      html += '<div class="code-card code-card-broken">';
      html += '<div class="code-header">';
      html += '<div class="code-header-left">';
      html += '<span class="code-dots" aria-hidden="true"><span></span><span></span><span></span></span>';
      html += '<span class="code-title">' + renderInlineMarkdown(c.codeTitle || "verified_ledger.dm", { noLinks: true }) + "</span>";
      html += '<span class="code-lang-tag">' + escapeHtml(c.stage || t.contractGuardBrokenLabel) + "</span>";
      html += "</div>";
      html += '<div class="code-header-right">';
      html += '<span class="code-status-badge code-status-rejected" title="' + escapeHtml(t.codeBadgeRejectedTitle) + '">' + escapeHtml(c.statusLabel || t.codeBadgeRejected) + "</span>";
      html += "</div></div>";
      html += '<pre class="code-pre"><code>' + highlightWithBugLines(c.code || "", "dm", c.bugLines) + "</code></pre>";
      html += "</div>";

      // Compiler / verifier terminal diagnostic card
      html += '<div class="cg-diag-card">';
      html += '<div class="cg-diag-header">';
      html += '<div class="cg-diag-cmd"><span class="cg-diag-prompt" aria-hidden="true">$</span><code>' + escapeHtml(c.command || "dm verify verified_ledger.dm") + "</code></div>";
      html += '<span class="cg-exit-badge">' + escapeHtml(c.exitBadge || t.contractGuardExitBadge) + "</span>";
      html += "</div>";
      html += '<pre class="cg-diag-pre"><code>' + HL.highlight(c.output || "", "diag") + "</code></pre>";
      html += "</div>";

      // Plain-language explanation of counterexample & proof failure
      if (c.explanation) {
        html += '<div class="cg-takeaway">';
        html += '<div class="cg-takeaway-label"><span>◆</span><span>' + escapeHtml(c.whyTitle || t.contractGuardWhyLabel) + "</span></div>";
        html += '<div class="cg-takeaway-body">' + renderInlineMarkdown(c.explanation) + "</div>";
        html += "</div>";
      }

      html += "</div></div>";
    });

    html += "</div>";
    return html;
  }

  function activateContractGuardTab(container, groupId, targetIdx, shouldFocus) {
    if (!container) return;
    var tabs = container.querySelectorAll('.cg-tab[data-cg-tab="' + groupId + '"]');
    var panels = container.querySelectorAll('.cg-panel[data-cg-panel="' + groupId + '"]');
    var activeTab = null;
    tabs.forEach(function (b) {
      var act = Number(b.getAttribute("data-cg-idx")) === targetIdx;
      b.setAttribute("aria-selected", act ? "true" : "false");
      b.setAttribute("tabindex", act ? "0" : "-1");
      if (act) activeTab = b;
    });
    panels.forEach(function (p) {
      var act = Number(p.getAttribute("data-cg-idx")) === targetIdx;
      if (act) p.removeAttribute("hidden");
      else p.setAttribute("hidden", "until-found");
    });
    if (activeTab) {
      if (shouldFocus) activeTab.focus();
      if (typeof activeTab.scrollIntoView === "function") {
        activeTab.scrollIntoView({ block: "nearest", inline: "nearest" });
      }
    }
  }

  function renderCodeTabs(block) {
    var tabs = Array.isArray(block.tabs) ? block.tabs : [];
    if (!tabs.length) return "";
    var groupId = "ctab-" + (++tabsBlockSeq);
    var html = '<div class="code-tabs" data-code-tabs="' + groupId + '">';
    html += '<div class="code-tabs-bar" role="tablist"' + (block.title ? ' aria-label="' + escapeHtml(stripInlineMarkdown(block.title)) + '"' : "") + ">";
    if (block.title) {
      html += '<span class="code-tabs-heading">' + renderInlineMarkdown(block.title, { noLinks: true }) + "</span>";
    }
    html += '<div class="code-tabs-buttons">';
    tabs.forEach(function (tab, idx) {
      var isAct = idx === 0;
      html += '<button type="button" role="tab" class="code-tab-btn' + (isAct ? " active" : "") + '" aria-selected="' + (isAct ? "true" : "false") + '" data-tab-group="' + groupId + '" data-tab-idx="' + idx + '">' + escapeHtml(tab.label || ("Tab " + (idx + 1))) + "</button>";
    });
    html += "</div></div>";
    tabs.forEach(function (tab, idx) {
      var isAct = idx === 0;
      html += '<div class="code-tab-panel' + (isAct ? " active" : "") + '" role="tabpanel" data-tab-panel="' + groupId + '" data-tab-idx="' + idx + '"' + (isAct ? "" : " hidden") + ">";
      if (tab.intro) {
        html += '<p class="code-tab-intro">' + renderInlineMarkdown(tab.intro) + "</p>";
      }
      if (tab.code != null) {
        html += renderCodeBlock({
          lang: tab.lang || "dm",
          title: tab.title || tab.label || "",
          code: tab.code,
          caption: tab.caption,
          doctest: tab.doctest,
          verify: tab.verify
        });
      }
      html += "</div>";
    });
    html += "</div>";
    return html;
  }

  function renderBlock(block) {
    if (!block || typeof block !== "object") return "";
    var t = ui();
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
      case "tabs":
        return renderCodeTabs(block);
      case "contract_guard":
        return renderContractGuard(block);
      case "callout":
        return renderCallout(block);
      case "table":
        return renderTable(block);
      case "compare":
        return (
          '<div class="compare-grid">' +
          renderCodeBlock({ lang: block.leftLang || "dm", title: block.leftTitle || t.compareBefore, code: block.leftCode || "" }) +
          renderCodeBlock({ lang: block.rightLang || "llvm", title: block.rightTitle || t.compareAfter, code: block.rightCode || "" }) +
          "</div>"
        );
      case "pipeline":
        return renderPipelineWidget(block.title);
      case "concept":
        return renderConceptCards(block);
      default:
        return block.text ? "<p>" + renderInlineMarkdown(block.text) + "</p>" : "";
    }
  }

  /* ==========================================================================
   * Quiz Renderer
   * ========================================================================== */
  function renderQuiz(chapter) {
    var t = ui();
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
    html += "<h3><span>✦</span><span>" + escapeHtml(t.quizTitle) + "</span></h3>";
    html += '<span class="quiz-score">' + escapeHtml(t.quizScore(solvedCount, items.length)) + "</span>";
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
        html += "<strong>" + escapeHtml(isCorrect ? t.quizCorrect : t.quizWrong) + "</strong>";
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
    var t = ui();
    var guide = getGuide();
    var stdlib = getStdlib();
    var stats = getProgressStats();
    var parts = Array.isArray(guide.parts) && guide.parts.length
      ? guide.parts
      : [{ id: "__all__", title: t.navGuide }];
    var chapters = guide.chapters || [];
    var modCount = (stdlib.modules && stdlib.modules.length) || 67;

    var html = '<aside class="sidebar' + (state.drawerOpen ? " open" : "") + '" id="site-sidebar" aria-label="' + escapeHtml(t.sidebarAria) + '">';
    html += '<div class="sidebar-progress">';
    html += '<div class="sidebar-progress-top"><span>' + escapeHtml(t.sidebarProgress) + '</span><span class="sidebar-progress-pct" id="sidebar-progress-pct">' + stats.pct + "%</span></div>";
    html += '<div class="progress-track"><div class="progress-fill" id="sidebar-progress-fill" style="width:' + stats.pct + '%"></div></div>';
    html += "</div>";

    html += '<div class="sidebar-group">';
    html += '<div class="sidebar-group-title">' + escapeHtml(t.sidebarSections) + "</div>";
    html += '<ul class="sidebar-list">';
    html += '<li><a href="#home" class="sidebar-item' + (state.route.view === "home" ? " active" : "") + '"><span class="sidebar-num">◆</span><span class="sidebar-label">' + escapeHtml(t.navHome) + "</span></a></li>";
    html += '<li><a href="#stdlib" class="sidebar-item' + (state.route.view === "stdlib" ? " active" : "") + '"><span class="sidebar-num">' + modCount + '</span><span class="sidebar-label">' + escapeHtml(t.sidebarStdlibLabel) + "</span></a></li>";
    html += '<li><a href="#cli" class="sidebar-item' + (state.route.view === "cli" ? " active" : "") + '"><span class="sidebar-num">$</span><span class="sidebar-label">' + escapeHtml(t.sidebarCliLabel) + "</span></a></li>";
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

    var ungrouped = chapters.filter(function (c) { return !assigned.has(c.slug); });
    if (ungrouped.length) {
      html += '<div class="sidebar-group"><div class="sidebar-group-title">' + escapeHtml(t.sidebarMoreChapters) + '</div><ul class="sidebar-list">';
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
    var chapters = getGuide().chapters || [];
    for (var i = 0; i < chapters.length; i++) {
      if (!isChapterCompleted(chapters[i].slug)) return chapters[i];
    }
    return chapters[0] || null;
  }

  function getChapterLevelBucket(ch) {
    var norm = normalizeText((ch && ch.level) || "");
    if (norm === "beginner" || norm === "basico" || norm === "principiante") return "beginner";
    if (norm === "intermediate" || norm === "intermedio") return "intermediate";
    if (norm === "advanced" || norm === "avanzado") return "advanced";
    return "intermediate";
  }

  function renderRoadmapChaptersHtml() {
    var t = ui();
    var guide = getGuide();
    var parts = Array.isArray(guide.parts) && guide.parts.length
      ? guide.parts
      : [{ id: "__all__", title: t.navGuide }];
    var chapters = guide.chapters || [];
    var levelFilter = state.roadmapLevel || "all";
    var html = "";

    parts.forEach(function (part) {
      var list = chapters.filter(function (c) {
        var inPart = part.id === "__all__" || c.part === part.id;
        if (!inPart) return false;
        if (levelFilter === "all") return true;
        return getChapterLevelBucket(c) === levelFilter;
      });
      if (!list.length) return;
      html += '<div class="roadmap-part">';
      html += '<div class="roadmap-part-head">';
      html += '<h3 class="roadmap-part-title">' + renderInlineMarkdown(part.title, { noLinks: true }) + "</h3>";
      if (part.subtitle) {
        html += '<p class="roadmap-part-desc">' + renderInlineMarkdown(part.subtitle, { noLinks: true }) + "</p>";
      }
      html += "</div>";
      html += '<section class="chapters-grid">';
      list.forEach(function (ch) {
        var done = isChapterCompleted(ch.slug);
        html += '<a href="#guide/' + encodeURIComponent(ch.slug) + '" class="chapter-card' + (done ? " is-done" : "") + '">';
        html += '<div class="chapter-card-top">';
        html += '<span class="chapter-card-num">' + escapeHtml(t.chapterCardNum(ch.number)) + "</span>";
        html += '<span class="badge' + (done ? " badge-emerald" : "") + '">' + (done ? escapeHtml(t.chapterDoneBadge) : escapeHtml(ch.level || t.chapterDefaultLevel)) + "</span>";
        html += "</div>";
        html += "<h3>" + renderInlineMarkdown(ch.title, { noLinks: true }) + "</h3>";
        html += "<p>" + escapeHtml(stripInlineMarkdown(ch.cardSummary || ch.summary || "")) + "</p>";
        html += '<div class="chapter-card-foot">';
        html += "<span>" + escapeHtml(t.readMinutes(ch.readMinutes || 5)) + "</span>";
        html += "<span>" + escapeHtml((ch.quiz && ch.quiz.length) ? t.challengesLink(ch.quiz.length) : t.readLink) + "</span>";
        html += "</div></a>";
      });
      html += "</section></div>";
    });

    return html;
  }

  function renderHomeView() {
    var t = ui();
    var guide = getGuide();
    var stdlib = getStdlib();
    var meta = guide.meta || FALLBACK_GUIDE.meta;
    var stats = Array.isArray(meta.stats) && meta.stats.length ? meta.stats : FALLBACK_GUIDE.meta.stats;
    var nextCh = getNextChapterForUser();
    var prog = getProgressStats();
    var ctaLabel = prog.done > 0 && nextCh
      ? t.heroCtaContinue(nextCh.number || "")
      : t.heroCtaStart;
    var ctaHref = nextCh ? "#guide/" + encodeURIComponent(nextCh.slug) : "#guide";

    var heroEverydayCode = [
      "struct Server",
      "  host: String",
      "  port: Int64",
      "end",
      "",
      "def main",
      "  base = Server.new(host: \"localhost\", port: 8080)",
      "  prod = base with { port: 443 }",
      "  { host, port } = prod",
      "  scores = [72, 95, 88, 100]",
      "  top = scores.select { it >= 85 }.map { it + 5 }",
      "  puts \"#{host}:#{port} (top=#{top.size})\"",
      "end"
    ].join("\n");

    var heroMvsCode = [
      "def append_line!(mut buf: String, line: StrView)",
      "  buf << line << \"\\n\"",
      "end",
      "",
      "def main",
      "  # Deterministic LIFO cleanup, 0 GC pauses, 0 <'a>",
      "  defer { puts \"scope closed cleanly\" }",
      "  log = String.with_capacity(64)",
      "  append_line!(mut log, \"ready\")",
      "  copy = log.clone   # O(1) ARC clone, COW on mutate",
      "  puts copy",
      "end"
    ].join("\n");

    var heroProofsCode = [
      "type PositiveU64 = UInt64 where self > 0",
      "",
      "verified total def transfer!(",
      "  mut from: Account, mut to: Account, amount: PositiveU64",
      ") -> res: Result[Unit, TransferError]",
      "  ensures match res",
      "    when Ok(_)  then from.balance.to_int + to.balance.to_int ==",
      "                       old(from.balance).to_int + old(to.balance).to_int",
      "    when Err(_) then from == old(from) && to == old(to)",
      "  end",
      "  return Err(TransferError::InsufficientFunds) if from.balance < amount",
      "  new_to = to.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)",
      "  from.balance -= amount; to.balance = new_to; Ok(Unit)",
      "end"
    ].join("\n");

    var heroGpuCode = [
      "verified gpu kernel def saxpy(",
      "  a: Float32, x: GpuSlice[Float32], mut y: GpuSlice[Float32], n: Int64",
      ")",
      "  requires n >= 0 && x.len >= n && y.len >= n",
      "",
      "  i = gpu.global_id_x",
      "  if i < n",
      "    fast_math do",
      "      y[i] = a * x[i] + y[i]",
      "    end",
      "  end",
      "end"
    ].join("\n");

    var heroTabsBlock = {
      type: "tabs",
      title: t.heroTabsTitle,
      tabs: [
        {
          label: t.heroTabEveryday,
          lang: "dm",
          title: "everyday.dm",
          doctest: true,
          code: heroEverydayCode,
          caption: t.heroTabEverydayCaption
        },
        {
          label: t.heroTabMvs,
          lang: "dm",
          title: "mvs_raii.dm",
          doctest: true,
          code: heroMvsCode,
          caption: t.heroTabMvsCaption
        },
        {
          label: t.heroTabProofs,
          lang: "dm",
          title: "examples/02_verified_ledger.dm",
          verify: true,
          code: heroProofsCode,
          caption: t.heroTabProofsCaption
        },
        {
          label: t.heroTabGpu,
          lang: "dm",
          title: "saxpy_kernel.dm",
          verify: true,
          code: heroGpuCode,
          caption: t.heroTabGpuCaption
        }
      ]
    };

    var html = '<div class="wide-layout">';
    if (!hasRealDataForLang(state.lang)) {
      html += '<div class="fallback-banner">' + t.fallbackBannerHtml + "</div>";
    }

    html += '<section class="hero-grid">';
    html += "<div>";
    html += '<div class="hero-eyebrow"><span>◆</span><span>' + escapeHtml(t.heroEyebrow) + "</span></div>";
    html += '<h1 class="hero-title">' + t.heroTitleHtml + "</h1>";
    html += '<p class="hero-lead">' + renderInlineMarkdown(meta.tagline || FALLBACK_GUIDE.meta.tagline) + "</p>";
    html += '<div class="hero-ctas">';
    html += '<a href="' + ctaHref + '" class="btn btn-primary">' + escapeHtml(ctaLabel) + "</a>";
    html += '<a href="#stdlib" class="btn btn-secondary">' + escapeHtml(t.heroCtaStdlib(stdlib.modules ? stdlib.modules.length : 67)) + "</a>";
    html += '<a href="#cli" class="btn btn-secondary">' + escapeHtml(t.heroCtaCli) + "</a>";
    html += "</div>";
    html += "</div>";
    html += '<div class="hero-code-tabs">' + renderCodeTabs(heroTabsBlock) + "</div>";
    html += "</section>";

    html += '<section class="stats-strip">';
    stats.forEach(function (st) {
      html += '<div class="stat-card"><div class="stat-value">' + escapeHtml(st.value) + '</div><div class="stat-label">' + escapeHtml(st.label) + "</div></div>";
    });
    html += "</section>";

    html += '<section class="start-strip" aria-label="' + escapeHtml(t.startStripTitle) + '">';
    html += '<h2 class="start-strip-heading">' + escapeHtml(t.startStripTitle) + "</h2>";
    html += '<div class="start-strip-grid">';
    (t.startCards || []).forEach(function (card) {
      html += '<a href="' + escapeHtml(card.href) + '" class="start-card">';
      html += '<span class="start-card-eyebrow">' + escapeHtml(card.eyebrow) + "</span>";
      html += '<h3 class="start-card-title">' + escapeHtml(card.title) + "</h3>";
      html += '<p class="start-card-desc">' + renderInlineMarkdown(card.desc, { noLinks: true }) + "</p>";
      html += '<span class="start-card-cta">' + escapeHtml(card.cta) + "</span>";
      html += "</a>";
    });
    html += "</div></section>";

    html += renderPipelineWidget(t.homePipelineTitle);

    var chapters = guide.chapters || [];
    var levelCounts = { all: chapters.length, beginner: 0, intermediate: 0, advanced: 0 };
    chapters.forEach(function (c) {
      var b = getChapterLevelBucket(c);
      if (levelCounts[b] != null) levelCounts[b]++;
    });
    var levelPills = [
      { id: "all", label: t.roadmapFilterAll, count: levelCounts.all },
      { id: "beginner", label: t.roadmapFilterBeginner, count: levelCounts.beginner },
      { id: "intermediate", label: t.roadmapFilterIntermediate, count: levelCounts.intermediate },
      { id: "advanced", label: t.roadmapFilterAdvanced, count: levelCounts.advanced }
    ];

    html += '<div class="section-heading">';
    html += "<div><h2>" + escapeHtml(t.roadmapTitle) + "</h2><p>" + escapeHtml(t.roadmapSubtitle) + "</p></div>";
    html += '<span class="badge badge-emerald">' + escapeHtml(t.roadmapBadge(prog.done, prog.total, prog.pct)) + "</span>";
    html += "</div>";

    html += '<div class="roadmap-filter-pills" role="group" aria-label="' + escapeHtml(t.roadmapTitle) + '">';
    levelPills.forEach(function (pill) {
      var isAct = (state.roadmapLevel || "all") === pill.id;
      html += '<button type="button" class="domain-pill' + (isAct ? " active" : "") + '" data-roadmap-level="' + pill.id + '" aria-pressed="' + (isAct ? "true" : "false") + '">' + escapeHtml(pill.label) + ' <span class="domain-count">' + pill.count + "</span></button>";
    });
    html += "</div>";

    html += '<div id="roadmap-chapters-host">' + renderRoadmapChaptersHtml() + "</div>";

    html += "</div>";
    html += '<div class="mobile-only-sidebar">' + renderSidebarHtml("") + "</div>";
    return html;
  }

  var LEGACY_SLUG_REDIRECTS = {
    "introduccion": "why-demantoid",
    "sintaxis-ergonomia": "syntax-and-primitives",
    "tipos-option-result": "structs-and-invariants",
    "genericos-traits-extend": "generics-traits-extend",
    "memoria-mvs-no-alloc": "mvs-ownership-raii",
    "verificacion-formal": "formal-verification-1",
    "optimizacion-llvm": "llvm-proof-optimization",
    "c-ffi-auditoria": "c-ffi-and-audit",
    "proyectos-reales": "cookbook-and-examples",
    "tooling-testing-lsp": "testing-bdd-factories-mocks",
    "gpu-ml-computo": "gpu-compute-and-ml"
  };

  function resolveChapterSlug(slug) {
    if (!slug) return "";
    return LEGACY_SLUG_REDIRECTS[slug] || slug;
  }

  function renderGuideView(slug) {
    var t = ui();
    var guide = getGuide();
    var chapters = guide.chapters || [];
    var resolved = resolveChapterSlug(slug);
    var idx = chapters.findIndex(function (c) { return c.slug === resolved; });
    if (idx === -1) idx = 0;
    var ch = chapters[idx];
    if (!ch) return renderHomeView();

    var prev = idx > 0 ? chapters[idx - 1] : null;
    var next = idx < chapters.length - 1 ? chapters[idx + 1] : null;
    var done = isChapterCompleted(ch.slug);
    var partObj = (guide.parts || []).find(function (p) { return p.id === ch.part; });

    var html = '<div class="guide-layout">';
    html += renderSidebarHtml(ch.slug);

    html += '<article class="article-wrap">';
    if (!hasRealDataForLang(state.lang)) {
      html += '<div class="fallback-banner">' + t.fallbackBannerHtml + "</div>";
    }
    html += '<div class="breadcrumbs"><a href="#home">' + escapeHtml(t.navHome) + "</a><span>/</span><span>" + renderInlineMarkdown(partObj ? partObj.title : t.navGuide, { noLinks: true }) + "</span></div>";

    html += '<header class="chapter-header">';
    html += '<div class="chapter-meta-row">';
    html += '<span class="badge badge-emerald">' + escapeHtml(t.chapterBadge(ch.number || idx + 1)) + "</span>";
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
    html += escapeHtml(done ? t.chapterBtnDone : t.chapterBtnMark) + "</button>";
    if (ch.quiz && ch.quiz.length) {
      html += '<a href="#guide/' + encodeURIComponent(ch.slug) + '/mini-retos" class="btn btn-secondary btn-sm">' + escapeHtml(t.chapterBtnQuiz(ch.quiz.length)) + "</a>";
    }
    html += "</div></header>";

    (ch.sections || []).forEach(function (sec, sIdx) {
      var secId = sec.id || ("sec-" + sIdx);
      html += '<section class="doc-section" id="' + escapeHtml(secId) + '">';
      html += '<h2><span>' + renderInlineMarkdown(sec.title, { noLinks: true }) + '</span><a class="section-anchor" href="#guide/' + encodeURIComponent(ch.slug) + "/" + encodeURIComponent(secId) + '" aria-label="' + escapeHtml(t.sectionAnchorAria) + '">#</a></h2>';
      (sec.blocks || []).forEach(function (block) {
        html += renderBlock(block);
      });
      html += "</section>";
    });

    html += renderQuiz(ch);

    html += '<nav class="chapter-pager" aria-label="' + escapeHtml(t.pagerAria) + '">';
    if (prev) {
      html += '<a href="#guide/' + encodeURIComponent(prev.slug) + '" class="pager-card prev">';
      html += '<span class="pager-dir">' + escapeHtml(t.pagerPrev) + "</span>";
      html += '<span class="pager-title">' + renderInlineMarkdown(prev.title, { noLinks: true }) + "</span></a>";
    }
    if (next) {
      html += '<a href="#guide/' + encodeURIComponent(next.slug) + '" class="pager-card next">';
      html += '<span class="pager-dir">' + escapeHtml(t.pagerNext) + "</span>";
      html += '<span class="pager-title">' + renderInlineMarkdown(next.title, { noLinks: true }) + "</span></a>";
    }
    html += "</nav>";
    html += "</article>";

    html += '<aside class="toc-aside" aria-label="' + escapeHtml(t.tocAria) + '">';
    html += '<h2 class="toc-title">' + escapeHtml(t.tocTitle) + "</h2>";
    html += '<ul class="toc-list" id="toc-list">';
    (ch.sections || []).forEach(function (sec, sIdx) {
      var secId = sec.id || ("sec-" + sIdx);
      html += '<li><a href="#guide/' + encodeURIComponent(ch.slug) + "/" + encodeURIComponent(secId) + '" class="toc-link' + (sIdx === 0 ? " active" : "") + '" data-toc-target="' + escapeHtml(secId) + '">' + renderInlineMarkdown(sec.title, { noLinks: true }) + "</a></li>";
    });
    if (ch.quiz && ch.quiz.length) {
      html += '<li><a href="#guide/' + encodeURIComponent(ch.slug) + '/mini-retos" class="toc-link" data-toc-target="mini-retos">' + escapeHtml(t.tocQuiz(ch.quiz.length)) + "</a></li>";
    }
    html += "</ul></aside>";

    html += "</div>";
    return html;
  }

  function getFilteredModules(ignoreDomain) {
    var modules = getStdlib().modules || [];
    var q = normalizeText(state.stdlibFilter.query.trim());
    return modules.filter(function (mod) {
      if (!ignoreDomain && state.stdlibFilter.domain !== "all" && mod.domain !== state.stdlibFilter.domain) return false;
      if (state.stdlibFilter.onlyNoAlloc && !mod.noAlloc) return false;
      if (state.stdlibFilter.onlyVerified && !mod.verified) return false;
      if (!q) return true;
      var api = getStdlibApi(mod.name);
      var apiNames = [];
      if (api) {
        (api.types || []).forEach(function (ty) {
          apiNames.push(ty.name);
          (ty.methods || []).forEach(function (m) { apiNames.push(m.name); });
        });
        (api.extensions || []).forEach(function (ex) {
          apiNames.push(ex.target);
          (ex.methods || []).forEach(function (m) { apiNames.push(m.name); });
        });
        (api.fnGroups || []).forEach(function (g) {
          (g.functions || []).forEach(function (f) { apiNames.push(f.name); });
        });
        (api.consts || []).forEach(function (c) { apiNames.push(c.name); });
      }
      var haystack = normalizeText([
        mod.name,
        mod.domain,
        mod.sourceFile,
        mod.shortDesc || "",
        mod.summary || "",
        (mod.types || []).join(" "),
        (mod.functions || []).join(" "),
        apiNames.join(" ")
      ].join(" "));
      return haystack.indexOf(q) !== -1;
    });
  }

  function getStdlibTotals() {
    var apiRoot = getStdlibApi();
    var types = 0;
    var callables = 0;
    Object.keys(apiRoot).forEach(function (k) {
      var c = apiRoot[k] && apiRoot[k].counts;
      if (c) {
        types += c.types || 0;
        callables += c.totalCallables || 0;
      }
    });
    return { types: types, callables: callables };
  }

  function getShortDesc(mod) {
    if (mod.shortDesc) return mod.shortDesc;
    var raw = stripInlineMarkdown(mod.summary || "");
    var dot = raw.indexOf(". ");
    if (dot !== -1 && dot < 170) return raw.slice(0, dot + 1);
    return raw.length > 165 ? raw.slice(0, 162) + "…" : raw;
  }

  function slugId(prefix, name) {
    return prefix + "-" + String(name || "").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
  }

  function describeCallable(fn, mod, ownerName) {
    var fnDocs = (mod && mod.fnDocs) || {};
    var qualified = ownerName ? (ownerName + "#" + fn.name) : fn.name;
    var dotQualified = ownerName ? (ownerName + "." + fn.name) : fn.name;
    if (fnDocs[qualified]) return fnDocs[qualified];
    if (fnDocs[dotQualified]) return fnDocs[dotQualified];
    if (fnDocs[fn.name]) return fnDocs[fn.name];
    if (fn.doc) return fn.doc;

    var isEs = state.lang === "es";
    var name = fn.name || "";
    var sig = fn.sig || "";
    var retMatch = sig.match(/->\s*(?:[A-Za-z_][A-Za-z0-9_]*\s*:\s*)?(.+)$/);
    var retType = retMatch ? retMatch[1].trim() : "";
    var isMut = name.endsWith("!");
    var isPred = name.endsWith("?");

    if (fn.gpu) {
      return isEs
        ? "Kernel GPU verificado (" + name + ") compilado vía LLVM 23 a PTX/AMDGCN/SPIR-V con respaldo CPU automático."
        : "Verified GPU kernel (" + name + ") compiled via LLVM 23 to PTX/AMDGCN/SPIR-V with automatic CPU fallback.";
    }
    if (name === "new" || name === "default" || name === "empty" || name === "zero" || name === "zeros") {
      return isEs
        ? "Construye una nueva instancia inicializada de `" + (ownerName || retType || "Self") + "`."
        : "Constructs a new initialized `" + (ownerName || retType || "Self") + "` instance.";
    }
    if (name.startsWith("with_")) {
      var prop = name.slice(5).replace(/_/g, " ");
      return isEs
        ? "Crea o devuelve una instancia configurada con `" + prop + "`."
        : "Creates or returns an instance configured with `" + prop + "`.";
    }
    if (name.startsWith("from_")) {
      var src = name.slice(5).replace(/_/g, " ");
      return isEs
        ? "Construye `" + (ownerName || retType || "el valor") + "` a partir de `" + src + "`."
        : "Constructs `" + (ownerName || retType || "the value") + "` from `" + src + "`.";
    }
    if (name.startsWith("to_") || name.startsWith("as_")) {
      var tgt = retType || name.slice(3);
      return isEs
        ? "Convierte o expone el valor como `" + tgt + "`."
        : "Converts or views the value as `" + tgt + "`.";
    }
    if (name === "drop!") {
      return isEs
        ? "Destructor RAII ejecutado automáticamente al salir del ámbito léxico."
        : "RAII destructor executed automatically on lexical scope exit.";
    }
    if (isPred) {
      return isEs
        ? "Predicado que evalúa la condición `" + name + "` y devuelve `Bool`."
        : "Predicate evaluating `" + name + "` and returning `Bool`.";
    }
    if (isMut && ownerName) {
      return isEs
        ? "Muta `" + ownerName + "` en sitio" + (retType ? " y devuelve `" + retType + "`." : ".")
        : "Mutates `" + ownerName + "` in place" + (retType ? " and returns `" + retType + "`." : ".");
    }
    if (fn.verified) {
      return isEs
        ? "Operación verificada formalmente" + (retType ? " que devuelve `" + retType + "`." : ".")
        : "Formally verified operation" + (retType ? " returning `" + retType + "`." : ".");
    }
    if (retType) {
      if (retType.indexOf("Result[") === 0) {
        return isEs
          ? "Ejecuta `" + name + "` y devuelve `" + retType + "` con error tipado en caso de fallo."
          : "Runs `" + name + "` and returns `" + retType + "` with a typed error on failure.";
      }
      if (retType.indexOf("Option[") === 0 || retType.endsWith("?")) {
        return isEs
          ? "Consulta o calcula `" + name + "`, devolviendo `None` si no existe valor."
          : "Looks up or computes `" + name + "`, returning `None` when absent.";
      }
      return isEs
        ? "Calcula y devuelve `" + retType + "`" + (ownerName ? " sobre `" + ownerName + "`." : ".")
        : "Computes and returns `" + retType + "`" + (ownerName ? " on `" + ownerName + "`." : ".");
    }
    return isEs
      ? "Ejecuta `" + name + "`" + (ownerName ? " sobre `" + ownerName + "`." : ".")
      : "Executes `" + name + "`" + (ownerName ? " on `" + ownerName + "`." : ".");
  }

  function describeType(ty, mod) {
    var typeDocs = (mod && mod.typeDocs) || {};
    if (typeDocs[ty.name]) return typeDocs[ty.name];
    if (ty.doc) return ty.doc;
    var isEs = state.lang === "es";
    if (ty.kind === "trait") {
      return isEs
        ? "Trait que define el contrato polimórfico `" + ty.name + "` (" + (ty.methods || []).length + " método(s))."
        : "Trait defining the `" + ty.name + "` polymorphic contract (" + (ty.methods || []).length + " method(s)).";
    }
    if (ty.kind === "enum") {
      return isEs
        ? "Enumeración algebraica con " + (ty.variants || []).length + " variante(s)."
        : "Algebraic enum with " + (ty.variants || []).length + " variant(s).";
    }
    if (ty.kind === "view struct") {
      return isEs
        ? "Vista de segunda clase sin copias (vive en pila/registros, cero `<'a>`)."
        : "Zero-copy second-class view struct (stack/register-bound, zero `<'a>`).";
    }
    if (ty.kind === "type") {
      return isEs
        ? "Alias de tipo público definido en `" + mod.name + "`."
        : "Public type alias defined in `" + mod.name + "`.";
    }
    var mCnt = (ty.methods || []).length;
    return isEs
      ? "Estructura de datos de `" + mod.name + "` con " + (ty.fields || []).length + " campo(s) y " + mCnt + " método(s) público(s)."
      : "Data structure in `" + mod.name + "` with " + (ty.fields || []).length + " field(s) and " + mCnt + " public method(s).";
  }

  function renderStdlibSidebarHtml(activeModName) {
    var t = ui();
    var stdlib = getStdlib();
    var domains = stdlib.domains || [];
    var filtered = getFilteredModules(true);
    var hasQuery = Boolean(state.stdlibFilter.query.trim() || state.stdlibFilter.onlyNoAlloc || state.stdlibFilter.onlyVerified);

    var html = '<aside class="sidebar stdlib-sidebar' + (state.drawerOpen ? " open" : "") + '" id="site-sidebar" aria-label="' + escapeHtml(t.sidebarStdlibLabel) + '">';
    html += '<div class="std-sidebar-controls">';
    html += '<a href="#stdlib" class="sidebar-item' + (!activeModName ? " active" : "") + '" style="margin-bottom:4px"><span class="sidebar-num">' + ((stdlib.modules && stdlib.modules.length) || 67) + '</span><span class="sidebar-label">' + escapeHtml(t.stdlibHeading) + "</span></a>";
    html += '<input type="search" id="stdlib-sidebar-search" class="std-sidebar-search" value="' + escapeHtml(state.stdlibFilter.query) + '" placeholder="' + escapeHtml(t.stdlibSearchPlaceholder) + '">';
    html += '<div class="std-sidebar-toggles">';
    html += '<button type="button" class="std-mini-toggle' + (state.stdlibFilter.onlyNoAlloc ? " active" : "") + '" data-std-toggle="noalloc">' + escapeHtml(t.stdlibOnlyNoAlloc) + "</button>";
    html += '<button type="button" class="std-mini-toggle' + (state.stdlibFilter.onlyVerified ? " active" : "") + '" data-std-toggle="verified">' + escapeHtml(t.stdlibOnlyVerified) + "</button>";
    html += "</div></div>";

    html += '<div id="stdlib-sidebar-groups">';
    domains.forEach(function (dom) {
      var list = filtered.filter(function (m) { return m.domain === dom.id; });
      if (!list.length) return;
      var containsActive = list.some(function (m) { return m.name === activeModName; });
      var isOpen = !activeModName || containsActive || hasQuery || dom.id === "root" || dom.id === "core";
      html += '<details class="std-nav-group"' + (isOpen ? " open" : "") + ">";
      html += '<summary><span class="std-nav-group-left"><span class="std-nav-chevron">▸</span><span>' + escapeHtml(dom.label) + '</span></span><span class="std-nav-count">' + list.length + "</span></summary>";
      html += '<ul class="std-nav-list">';
      list.forEach(function (m) {
        var act = m.name === activeModName ? " active" : "";
        html += '<li><a href="#stdlib/' + encodeURIComponent(m.name) + '" class="std-nav-item' + act + '">';
        html += '<span class="std-nav-item-name">' + escapeHtml(m.name) + "</span>";
        html += '<span class="std-nav-dots">';
        if (m.noAlloc) html += '<span class="std-dot std-dot-noalloc" title="no_alloc"></span>';
        if (m.verified) html += '<span class="std-dot std-dot-verified" title="verified"></span>';
        html += "</span></a></li>";
      });
      html += "</ul></details>";
    });
    html += "</div></aside>";
    return html;
  }

  function renderStdlibDirectoryHtml() {
    var t = ui();
    var stdlib = getStdlib();
    var domains = stdlib.domains || [];
    var filtered = getFilteredModules(false);
    if (!filtered.length) {
      return '<div class="callout callout-info"><div class="callout-header">' + escapeHtml(t.stdlibEmptyTitle) + '</div><div class="callout-body">' + escapeHtml(t.stdlibEmptyBody) + "</div></div>";
    }
    var html = "";
    domains.forEach(function (dom) {
      if (state.stdlibFilter.domain !== "all" && state.stdlibFilter.domain !== dom.id) return;
      var mods = filtered.filter(function (m) { return m.domain === dom.id; });
      if (!mods.length) return;

      html += '<section class="std-domain-section" id="dom-' + escapeHtml(dom.id) + '">';
      html += '<div class="std-domain-head">';
      html += '<h2><span>' + escapeHtml(dom.label) + '</span><span class="badge">' + mods.length + "</span>";
      if (dom.noAlloc) html += '<span class="badge badge-gold">no_alloc</span>';
      html += "</h2></div>";
      html += '<p class="std-domain-desc">' + escapeHtml(stripInlineMarkdown(dom.description || "")) + "</p>";

      html += '<div class="std-dir-grid">';
      mods.forEach(function (mod) {
        var api = getStdlibApi(mod.name);
        var c = (api && api.counts) || {};
        var tCount = c.types != null ? c.types : (mod.types || []).length;
        var fCount = c.totalCallables != null ? c.totalCallables : (mod.functions || []).length;
        html += '<a href="#stdlib/' + encodeURIComponent(mod.name) + '" class="std-dir-card">';
        html += '<div class="std-dir-card-top">';
        html += '<span class="std-dir-name">' + escapeHtml(mod.name) + "</span>";
        html += '<span class="std-dir-badges">';
        if (mod.noAlloc) html += '<span class="badge badge-gold">no_alloc</span>';
        if (mod.verified) html += '<span class="badge badge-emerald">✓ verified</span>';
        html += "</span></div>";
        html += '<p class="std-dir-desc">' + escapeHtml(getShortDesc(mod)) + "</p>";
        html += '<div class="std-dir-foot">';
        html += "<span>" + tCount + " types · " + fCount + " fns</span>";
        html += '<span style="color:var(--accent-400)">' + escapeHtml(t.stdlibReferenceLink) + "</span>";
        html += "</div></a>";
      });
      html += "</div></section>";
    });
    return html;
  }

  function renderApiEntryHtml(fn, mod, ownerName) {
    var html = '<div class="api-entry" data-api-item="' + escapeHtml(normalizeText((ownerName || "") + " " + fn.name + " " + fn.sig)) + '">';
    html += '<div class="api-entry-top">';
    html += '<div class="api-sig">' + HL.highlight(fn.sig || fn.name, "dm") + "</div>";
    html += '<div class="api-entry-badges">';
    if (fn.gpu) html += '<span class="badge badge-cyan">gpu kernel</span>';
    if (fn.verified) html += '<span class="badge badge-emerald">✓ verified</span>';
    if (fn.trait) html += '<span class="badge">' + escapeHtml(fn.trait) + "</span>";
    if (fn.line) html += '<span class="api-line-ref">L' + fn.line + "</span>";
    html += "</div></div>";
    if (fn.contracts && fn.contracts.length) {
      html += '<div class="api-contracts">' + fn.contracts.map(function (c) {
        return "<div>" + HL.highlight(c, "dm") + "</div>";
      }).join("") + "</div>";
    }
    html += '<p class="api-desc">' + renderInlineMarkdown(describeCallable(fn, mod, ownerName)) + "</p>";
    html += "</div>";
    return html;
  }

  function renderStdlibModulePage(modName) {
    var t = ui();
    var stdlib = getStdlib();
    var modules = stdlib.modules || [];
    var idx = modules.findIndex(function (m) { return m.name === modName; });
    if (idx === -1) return renderStdlibOverviewView();
    var mod = modules[idx];
    var api = getStdlibApi(mod.name) || { consts: [], types: [], extensions: [], fnGroups: [], counts: {} };
    var domObj = (stdlib.domains || []).find(function (d) { return d.id === mod.domain; });
    var prev = idx > 0 ? modules[idx - 1] : null;
    var next = idx < modules.length - 1 ? modules[idx + 1] : null;
    var tocItems = [];

    var html = '<div class="guide-layout">';
    html += renderStdlibSidebarHtml(mod.name);

    html += '<article class="article-wrap">';
    if (!hasRealDataForLang(state.lang)) {
      html += '<div class="fallback-banner">' + t.fallbackBannerHtml + "</div>";
    }

    html += '<div class="breadcrumbs"><a href="#stdlib">' + escapeHtml(t.navStdlib) + "</a><span>/</span><span>" + escapeHtml(domObj ? domObj.label : mod.domain) + "</span><span>/</span><span>" + escapeHtml(mod.name) + "</span></div>";

    html += '<header class="chapter-header">';
    html += '<div class="chapter-meta-row">';
    if (mod.noAlloc) html += '<span class="badge badge-gold">no_alloc</span>';
    if (mod.verified) html += '<span class="badge badge-emerald">✓ verified' + (api.verifiedCount ? " (" + api.verifiedCount + ")" : "") + "</span>";
    if (api.counts) {
      if (api.counts.types) html += '<span class="badge">' + api.counts.types + " types</span>";
      if (api.counts.totalCallables) html += '<span class="badge">' + api.counts.totalCallables + " fns &amp; methods</span>";
    }
    html += '<span class="badge">' + escapeHtml(mod.sourceFile || api.sourceFile || "") + (api.lineCount ? " · " + api.lineCount + "L" : "") + "</span>";
    html += "</div>";

    html += '<h1 class="chapter-title" style="font-family:var(--font-mono)">' + escapeHtml(mod.name) + "</h1>";
    html += '<p class="chapter-summary">' + renderInlineMarkdown(mod.summary || mod.shortDesc || "") + "</p>";

    html += '<div class="std-import-bar">';
    html += '<code class="std-import-code">' + HL.highlight("import " + mod.name, "dm") + "</code>";
    html += '<button type="button" class="copy-btn" data-copy="' + encodeCopyPayload("import " + mod.name) + '">' + escapeHtml(t.copyImport) + "</button>";
    html += "</div>";
    html += "</header>";

    // Overview (Why / When / How)
    if (mod.why || mod.when || mod.how) {
      tocItems.push({ id: "std-overview", label: t.stdlibOverviewTitle });
      html += '<section class="doc-section" id="std-overview">';
      html += "<h2>" + escapeHtml(t.stdlibOverviewTitle) + "</h2>";
      html += renderConceptCards({ why: mod.why, when: mod.when, how: mod.how });
      html += "</section>";
    }

    // Practical Examples (multi-example or fallback single snippet)
    var examples = Array.isArray(mod.examples) && mod.examples.length
      ? mod.examples
      : (mod.snippet ? [{ title: mod.name + t.stdlibUsageExample, code: mod.snippet }] : []);
    if (examples.length) {
      tocItems.push({ id: "std-examples", label: t.stdlibExamplesTitle });
      html += '<section class="doc-section" id="std-examples">';
      html += "<h2>" + escapeHtml(t.stdlibExamplesTitle) + "</h2>";
      examples.forEach(function (ex) {
        html += renderCodeBlock({
          lang: "dm",
          title: ex.title || (mod.name + t.stdlibUsageExample),
          code: ex.code || "",
          caption: ex.caption || ""
        });
      });
      html += "</section>";
    }

    // In-module live API filter
    var hasApiItems = (api.consts && api.consts.length) || (api.types && api.types.length) || (api.extensions && api.extensions.length) || (api.fnGroups && api.fnGroups.length);
    if (hasApiItems) {
      html += '<div class="std-module-filter">';
      html += '<input type="search" id="stdlib-module-filter" value="' + escapeHtml(state.stdlibFilter.moduleQuery) + '" placeholder="' + escapeHtml(t.stdlibModuleFilterPlaceholder) + '">';
      html += "</div>";
    }

    // Constants
    if (api.consts && api.consts.length) {
      tocItems.push({ id: "std-constants", label: t.stdlibConstantsTitle + " (" + api.consts.length + ")" });
      html += '<section class="doc-section" id="std-constants" data-api-section="true">';
      html += "<h2>" + escapeHtml(t.stdlibConstantsTitle) + "</h2>";
      html += '<div class="api-list">';
      api.consts.forEach(function (c) {
        html += '<div class="api-entry" data-api-item="' + escapeHtml(normalizeText(c.name + " " + c.sig)) + '">';
        html += '<div class="api-entry-top"><div class="api-sig">' + HL.highlight(c.sig, "dm") + '</div><span class="api-line-ref">L' + c.line + "</span></div>";
        if (c.doc) html += '<p class="api-desc">' + renderInlineMarkdown(c.doc) + "</p>";
        html += "</div>";
      });
      html += "</div></section>";
    }

    // Types, Structs, Enums, Traits
    if (api.types && api.types.length) {
      tocItems.push({ id: "std-types", label: t.stdlibTypesTitle + " (" + api.types.length + ")" });
      html += '<section class="doc-section" id="std-types" data-api-section="true">';
      html += "<h2>" + escapeHtml(t.stdlibTypesTitle) + "</h2>";
      api.types.forEach(function (ty) {
        var tid = slugId("type", ty.name);
        tocItems.push({ id: tid, label: "  · " + ty.name });
        html += '<div class="api-type-card" id="' + escapeHtml(tid) + '" data-api-block="' + escapeHtml(normalizeText(ty.name + " " + ty.sig + " " + (ty.methods || []).map(function (m) { return m.name; }).join(" "))) + '">';
        html += '<div class="api-type-head">';
        html += '<div class="api-type-title-row">';
        html += '<span class="api-type-sig">' + HL.highlight(ty.sig, "dm") + "</span>";
        html += '<span class="api-entry-badges"><span class="api-kind-badge">' + escapeHtml(ty.kind) + '</span><span class="api-line-ref">L' + ty.line + "</span></span>";
        html += "</div></div>";

        html += '<div class="api-type-body">';
        html += '<p class="api-type-desc">' + renderInlineMarkdown(describeType(ty, mod)) + "</p>";

        if (ty.traits && ty.traits.length) {
          html += '<div class="api-traits-row"><span>' + escapeHtml(t.stdlibImplementsLabel) + "</span>";
          ty.traits.forEach(function (tr) { html += '<span class="badge">' + escapeHtml(tr) + "</span>"; });
          html += "</div>";
        }

        if (ty.fields && ty.fields.length) {
          html += '<div class="api-fields-box">' + HL.highlight(ty.fields.join("\n"), "dm") + "</div>";
        }
        if (ty.variants && ty.variants.length) {
          html += '<div class="api-fields-box">' + HL.highlight(ty.variants.join("\n"), "dm") + "</div>";
        }
        if (ty.invariants && ty.invariants.length) {
          html += '<div class="api-contracts" style="margin-bottom:12px">' + ty.invariants.map(function (inv) {
            return "<div>" + HL.highlight(inv, "dm") + "</div>";
          }).join("") + "</div>";
        }

        if (ty.methods && ty.methods.length) {
          var openByDefault = ty.methods.length <= 12;
          html += '<details class="api-methods-details"' + (openByDefault ? " open" : "") + ">";
          html += "<summary>" + escapeHtml(t.stdlibMethodsCount(ty.methods.length)) + "</summary>";
          html += '<div class="api-list">';
          ty.methods.forEach(function (m) {
            html += renderApiEntryHtml(m, mod, ty.name);
          });
          html += "</div></details>";
        }

        html += "</div></div>";
      });
      html += "</section>";
    }

    // Extensions (`extend Type`)
    if (api.extensions && api.extensions.length) {
      tocItems.push({ id: "std-extensions", label: t.stdlibExtensionsTitle });
      html += '<section class="doc-section" id="std-extensions" data-api-section="true">';
      html += "<h2>" + escapeHtml(t.stdlibExtensionsTitle) + "</h2>";
      api.extensions.forEach(function (ex) {
        var eid = slugId("ext", ex.target);
        html += '<div class="api-type-card" id="' + escapeHtml(eid) + '" data-api-block="' + escapeHtml(normalizeText("extend " + ex.target + " " + (ex.methods || []).map(function (m) { return m.name; }).join(" "))) + '">';
        html += '<div class="api-type-head"><div class="api-type-title-row">';
        html += '<span class="api-type-sig">' + HL.highlight("extend " + ex.target, "dm") + "</span>";
        html += '<span class="api-kind-badge">extend</span></div></div>';
        html += '<div class="api-type-body">';
        if (ex.doc) html += '<p class="api-type-desc">' + renderInlineMarkdown(ex.doc) + "</p>";
        html += '<div class="api-list">';
        (ex.methods || []).forEach(function (m) {
          html += renderApiEntryHtml(m, mod, ex.target);
        });
        html += "</div></div></div>";
      });
      html += "</section>";
    }

    // Top-level Function Groups
    if (api.fnGroups && api.fnGroups.length) {
      api.fnGroups.forEach(function (grp, gIdx) {
        if (!grp.functions || !grp.functions.length) return;
        var gid = slugId("fns", grp.title + "-" + gIdx);
        tocItems.push({ id: gid, label: stripInlineMarkdown(grp.title) + " (" + grp.functions.length + ")" });
        html += '<section class="doc-section" id="' + escapeHtml(gid) + '" data-api-section="true">';
        html += "<h2>" + renderInlineMarkdown(grp.title, { noLinks: true }) + ' <span class="badge">' + grp.functions.length + "</span></h2>";
        html += '<div class="api-list">';
        grp.functions.forEach(function (fn) {
          html += renderApiEntryHtml(fn, mod, "");
        });
        html += "</div></section>";
      });
    }

    // Prev / Next Module Pager
    html += '<nav class="chapter-pager" aria-label="' + escapeHtml(t.pagerAria) + '">';
    if (prev) {
      html += '<a href="#stdlib/' + encodeURIComponent(prev.name) + '" class="pager-card prev">';
      html += '<span class="pager-dir">' + escapeHtml(t.pagerPrev) + "</span>";
      html += '<span class="pager-title" style="font-family:var(--font-mono)">' + escapeHtml(prev.name) + "</span></a>";
    }
    if (next) {
      html += '<a href="#stdlib/' + encodeURIComponent(next.name) + '" class="pager-card next">';
      html += '<span class="pager-dir">' + escapeHtml(t.pagerNext) + "</span>";
      html += '<span class="pager-title" style="font-family:var(--font-mono)">' + escapeHtml(next.name) + "</span></a>";
    }
    html += "</nav>";
    html += "</article>";

    // Right TOC
    html += '<aside class="toc-aside" aria-label="' + escapeHtml(t.tocAria) + '">';
    html += '<h2 class="toc-title">' + escapeHtml(t.tocTitle) + "</h2>";
    html += '<ul class="toc-list" id="toc-list">';
    tocItems.forEach(function (item, tIdx) {
      html += '<li><a href="#stdlib/' + encodeURIComponent(mod.name) + "/" + encodeURIComponent(item.id) + '" class="toc-link' + (tIdx === 0 ? " active" : "") + '" data-toc-target="' + escapeHtml(item.id) + '">' + escapeHtml(item.label) + "</a></li>";
    });
    html += "</ul></aside>";

    html += "</div>";
    return html;
  }

  function renderStdlibOverviewView() {
    var t = ui();
    var stdlib = getStdlib();
    var modules = stdlib.modules || [];
    var domains = stdlib.domains || [];
    var filtered = getFilteredModules(false);
    var totals = getStdlibTotals();

    var countsByDomain = {};
    modules.forEach(function (m) {
      countsByDomain[m.domain] = (countsByDomain[m.domain] || 0) + 1;
    });

    var html = '<div class="guide-layout" style="grid-template-columns:var(--sidebar-w) minmax(0, 1fr)">';
    html += renderStdlibSidebarHtml("");

    html += '<div class="std-overview-wrap">';
    if (!hasRealDataForLang(state.lang)) {
      html += '<div class="fallback-banner">' + t.fallbackBannerHtml + "</div>";
    }

    html += '<header class="std-overview-header">';
    html += '<div style="display:flex;align-items:baseline;justify-content:space-between;flex-wrap:wrap;gap:12px">';
    html += '<h1 class="chapter-title" style="margin-bottom:4px">' + escapeHtml(t.stdlibHeading) + "</h1>";
    html += '<span class="badge badge-emerald" id="stdlib-result-count">' + escapeHtml(t.stdlibShowing(filtered.length, modules.length)) + "</span>";
    html += "</div>";
    html += '<p class="chapter-summary" style="margin-bottom:0">' + t.stdlibSubtitleHtml(modules.length, totals.types, totals.callables) + "</p>";
    html += "</header>";

    html += '<div class="std-domain-pills">';
    html += '<button type="button" class="domain-pill' + (state.stdlibFilter.domain === "all" ? " active" : "") + '" data-domain="all">' + escapeHtml(t.stdlibAllDomains) + ' <span class="domain-count">' + modules.length + "</span></button>";
    domains.forEach(function (dom) {
      var cnt = countsByDomain[dom.id] || 0;
      html += '<button type="button" class="domain-pill' + (state.stdlibFilter.domain === dom.id ? " active" : "") + '" data-domain="' + escapeHtml(dom.id) + '">' + escapeHtml(dom.label) + ' <span class="domain-count">' + cnt + "</span></button>";
    });
    html += "</div>";

    html += '<div id="stdlib-grid-host">' + renderStdlibDirectoryHtml() + "</div>";
    html += "</div></div>";
    return html;
  }

  function renderStdlibView(modName) {
    if (modName) return renderStdlibModulePage(modName);
    return renderStdlibOverviewView();
  }

  function renderCliView() {
    var t = ui();
    var guide = getGuide();
    var commands = getCliCommands();

    var html = '<div class="wide-layout">';
    html += '<div class="section-heading" style="margin-top:0">';
    html += '<div><h1 class="chapter-title" style="margin-bottom:6px">' + t.cliHeadingHtml + "</h1><p>" + escapeHtml(t.cliSubtitle) + "</p></div>";
    html += '<span class="badge badge-emerald">' + escapeHtml(t.cliCommandsCount(commands.length)) + "</span>";
    html += "</div>";

    html += '<section class="cli-grid">';
    commands.forEach(function (item) {
      html += '<div class="cli-card">';
      html += '<div class="cli-card-top">';
      html += '<span class="cli-cmd-name">' + escapeHtml(item.cmd) + "</span>";
      html += '<button type="button" class="copy-btn" data-copy="' + encodeCopyPayload(item.example || item.usage) + '">' + escapeHtml(t.copy) + "</button>";
      html += "</div>";
      html += '<div class="cli-usage">' + escapeHtml(item.usage) + "</div>";
      html += '<p class="cli-summary">' + renderInlineMarkdown(item.summary) + "</p>";
      if (item.example && item.example !== item.usage) {
        html += '<div class="cli-usage" style="color:var(--emerald-400)">$ ' + escapeHtml(item.example) + "</div>";
      }
      if (item.chapterSlug) {
        var exists = (guide.chapters || []).some(function (c) { return c.slug === item.chapterSlug; });
        if (exists) {
          html += '<a href="#guide/' + encodeURIComponent(item.chapterSlug) + '" style="font-size:0.82rem;font-weight:600">' + escapeHtml(t.cliSeeTutorial) + "</a>";
        }
      }
      html += "</div>";
    });
    html += "</section>";

    html += '<div style="margin-top:34px">' + renderPipelineWidget(t.cliPipelineTitle) + "</div>";
    html += "</div>";
    html += '<div class="mobile-only-sidebar">' + renderSidebarHtml("") + "</div>";
    return html;
  }

  /* ==========================================================================
   * Search Index & Fuzzy/Substring Scoring (Ctrl+K)
   * ========================================================================== */
  var searchIndex = [];

  function buildSearchIndex() {
    var t = ui();
    var guide = getGuide();
    var stdlib = getStdlib();
    var commands = getCliCommands();

    searchIndex = [];
    (guide.chapters || []).forEach(function (ch) {
      searchIndex.push({
        kind: t.searchKindChapter,
        title: t.chapterAbbrev + " " + (ch.number || "") + ": " + ch.title,
        subtitle: stripInlineMarkdown(ch.summary || ""),
        href: "#guide/" + encodeURIComponent(ch.slug),
        haystack: normalizeText(stripInlineMarkdown([
          ch.title,
          ch.shortTitle,
          ch.summary,
          ch.cardSummary || "",
          (ch.badges || []).join(" "),
          (ch.keywords || []).join(" ")
        ].join(" ")))
      });
      (ch.sections || []).forEach(function (sec) {
        var extraText = [];
        (sec.blocks || []).forEach(function (b) {
          if (!b) return;
          if (b.type === "h3" || b.type === "subheading") extraText.push(b.text || b.title || "");
          else if (b.type === "callout" && b.title) extraText.push(b.title);
          else if (b.type === "tabs" && Array.isArray(b.tabs)) {
            b.tabs.forEach(function (tb) { if (tb && tb.label) extraText.push(tb.label); });
          }
        });
        searchIndex.push({
          kind: t.searchKindSection,
          title: sec.title,
          subtitle: t.chapterAbbrev + " " + (ch.number || "") + " · " + ch.title,
          href: "#guide/" + encodeURIComponent(ch.slug) + "/" + encodeURIComponent(sec.id),
          haystack: normalizeText(stripInlineMarkdown([sec.title, ch.title, extraText.join(" "), (ch.badges || []).join(" ")].join(" ")))
        });
      });
    });

    commands.forEach(function (c) {
      searchIndex.push({
        kind: "CLI",
        title: c.cmd,
        subtitle: stripInlineMarkdown(c.summary),
        href: "#cli",
        haystack: normalizeText(c.cmd + " " + c.usage + " " + c.summary)
      });
    });

    (stdlib.modules || []).forEach(function (mod) {
      var api = getStdlibApi(mod.name);
      var allFnNames = [];
      if (api) {
        (api.fnGroups || []).forEach(function (g) {
          (g.functions || []).forEach(function (fn) { allFnNames.push(fn.name); });
        });
        (api.types || []).forEach(function (ty) {
          allFnNames.push(ty.name);
          (ty.methods || []).forEach(function (m) { allFnNames.push(m.name); });
          searchIndex.push({
            kind: ty.kind,
            title: ty.name + " (" + mod.name + ")",
            subtitle: stripInlineMarkdown(describeType(ty, mod)),
            href: "#stdlib/" + encodeURIComponent(mod.name) + "/" + encodeURIComponent(slugId("type", ty.name)),
            haystack: normalizeText([ty.name, ty.sig, mod.name, (ty.methods || []).map(function (m) { return m.name; }).join(" ")].join(" "))
          });
        });
      }
      searchIndex.push({
        kind: "std/",
        title: mod.name,
        subtitle: getShortDesc(mod),
        href: "#stdlib/" + encodeURIComponent(mod.name),
        haystack: normalizeText([
          mod.name,
          mod.domain,
          mod.shortDesc || "",
          mod.summary || "",
          mod.noAlloc ? "no_alloc bare-metal" : "",
          mod.verified ? "verified formal" : "",
          (mod.types || []).join(" "),
          (mod.functions || []).join(" "),
          allFnNames.join(" ")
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
    var ti = 0;
    for (var qi = 0; qi < qNorm.length; qi++) {
      var pos = titleNorm.indexOf(qNorm[qi], ti);
      if (pos === -1) return 0;
      ti = pos + 1;
    }
    return 20;
  }

  function renderSearchResults() {
    var t = ui();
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
    if (countEl) countEl.textContent = t.searchResultsCount(scored.length);
    if (!host) return;

    if (!top.length) {
      host.innerHTML = '<div style="padding:26px;text-align:center;color:var(--text-muted)">' + escapeHtml(t.searchEmpty(state.search.query)) + "</div>";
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
    var t = ui();
    function markCopied() {
      if (btnEl) {
        if (!btnEl._origCopyHtml) {
          btnEl._origCopyHtml = btnEl.innerHTML;
        }
        if (btnEl._copyTimer) {
          clearTimeout(btnEl._copyTimer);
        }
        btnEl.classList.add("copied");
        btnEl.textContent = t.copied;
        btnEl._copyTimer = setTimeout(function () {
          btnEl.classList.remove("copied");
          if (btnEl._origCopyHtml) {
            btnEl.innerHTML = btnEl._origCopyHtml;
          }
          btnEl._copyTimer = null;
        }, 1400);
      }
      showToast(t.toastCopied);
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
        showToast(t.toastCopyFailed);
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
      return { view: "stdlib", param: parts[1] || "", anchor: parts[2] || "" };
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

  function renderCurrentRoute(opts) {
    var preserveScroll = Boolean(opts && opts.preserveScroll);
    var savedY = preserveScroll ? (global.scrollY || 0) : 0;
    var t = ui();
    var guide = getGuide();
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
      var targetSlug = resolveChapterSlug(route.param);
      if (!targetSlug) {
        var nextCh = getNextChapterForUser();
        targetSlug = nextCh ? nextCh.slug : "";
      }
      shell.innerHTML = renderGuideView(targetSlug);
      var activeChapter = (guide.chapters || []).find(function (c) { return c.slug === targetSlug; }) || (guide.chapters || [])[0];
      document.title = activeChapter
        ? stripInlineMarkdown(activeChapter.title) + " — Demantoid"
        : t.navGuide + " — Demantoid";
      setupTocScrollSpy();
      if (preserveScroll) {
        global.scrollTo({ top: savedY, behavior: "auto" });
      } else if (route.anchor) {
        var anchorEl = document.getElementById(route.anchor);
        if (anchorEl) {
          setTimeout(function () { anchorEl.scrollIntoView({ behavior: "smooth", block: "start" }); }, 30);
        }
      } else {
        global.scrollTo({ top: 0, behavior: "auto" });
      }
    } else if (route.view === "stdlib") {
      state.stdlibFilter.moduleQuery = "";
      shell.innerHTML = renderStdlibView(route.param);
      document.title = (route.param ? stripInlineMarkdown(route.param) + " · " : "") + t.stdlibPageTitle;
      bindStdlibInput();
      if (route.param) setupTocScrollSpy();
      if (preserveScroll) {
        global.scrollTo({ top: savedY, behavior: "auto" });
      } else if (route.anchor) {
        var stdAnchor = document.getElementById(route.anchor);
        if (stdAnchor) {
          setTimeout(function () { stdAnchor.scrollIntoView({ behavior: "smooth", block: "start" }); }, 30);
        }
      } else {
        global.scrollTo({ top: 0, behavior: "auto" });
      }
    } else if (route.view === "cli") {
      shell.innerHTML = renderCliView();
      document.title = t.cliPageTitle;
      global.scrollTo({ top: preserveScroll ? savedY : 0, behavior: "auto" });
    } else {
      shell.innerHTML = renderHomeView();
      document.title = t.siteTitle;
      global.scrollTo({ top: preserveScroll ? savedY : 0, behavior: "auto" });
    }

    updateProgressUI();
  }

  function refreshStdlibViews() {
    var activeMod = state.route.view === "stdlib" ? state.route.param : "";
    var sidebarGroups = document.getElementById("stdlib-sidebar-groups");
    if (sidebarGroups) {
      var temp = document.createElement("div");
      temp.innerHTML = renderStdlibSidebarHtml(activeMod);
      var nextGroups = temp.querySelector("#stdlib-sidebar-groups");
      if (nextGroups) sidebarGroups.innerHTML = nextGroups.innerHTML;
    }
    var host = document.getElementById("stdlib-grid-host");
    var count = document.getElementById("stdlib-result-count");
    if (host) host.innerHTML = renderStdlibDirectoryHtml();
    if (count) {
      var total = (getStdlib().modules || []).length;
      count.textContent = ui().stdlibShowing(getFilteredModules(false).length, total);
    }
  }

  function applyInModuleFilter() {
    var q = normalizeText(state.stdlibFilter.moduleQuery.trim());
    document.querySelectorAll("[data-api-item]").forEach(function (el) {
      var hay = el.getAttribute("data-api-item") || "";
      el.style.display = (!q || hay.indexOf(q) !== -1) ? "" : "none";
    });
    document.querySelectorAll("[data-api-block]").forEach(function (card) {
      var items = card.querySelectorAll("[data-api-item]");
      if (!q) {
        card.style.display = "";
        return;
      }
      var hay = card.getAttribute("data-api-block") || "";
      var anyVisible = hay.indexOf(q) !== -1;
      items.forEach(function (it) { if (it.style.display !== "none") anyVisible = true; });
      card.style.display = anyVisible ? "" : "none";
      if (anyVisible) {
        var det = card.querySelector("details");
        if (det) det.open = true;
      }
    });
    document.querySelectorAll("[data-api-section]").forEach(function (sec) {
      var anyVis = false;
      sec.querySelectorAll("[data-api-item], [data-api-block]").forEach(function (it) {
        if (it.style.display !== "none") anyVis = true;
      });
      sec.style.display = (!q || anyVis) ? "" : "none";
    });
  }

  function bindStdlibInput() {
    var sbInput = document.getElementById("stdlib-sidebar-search");
    if (sbInput) {
      sbInput.addEventListener("input", function () {
        state.stdlibFilter.query = sbInput.value;
        refreshStdlibViews();
      });
    }
    var modInput = document.getElementById("stdlib-module-filter");
    if (modInput) {
      modInput.addEventListener("input", function () {
        state.stdlibFilter.moduleQuery = modInput.value;
        applyInModuleFilter();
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
    document.addEventListener("click", function (ev) {
      var target = ev.target;

      // Language switcher button
      var langBtn = target.closest(".lang-btn[data-lang]");
      if (langBtn) {
        setLanguage(langBtn.getAttribute("data-lang"));
        return;
      }

      if (target.closest(".sidebar a")) {
        setDrawerOpen(false);
        return;
      }

      var cgTab = target.closest(".cg-tab[data-cg-tab]");
      if (cgTab) {
        var cgGrp = cgTab.getAttribute("data-cg-tab");
        var cgIdx = Number(cgTab.getAttribute("data-cg-idx"));
        activateContractGuardTab(cgTab.closest(".contract-guard"), cgGrp, cgIdx, false);
        return;
      }

      var tabBtn = target.closest(".code-tab-btn[data-tab-group]");
      if (tabBtn) {
        var grp = tabBtn.getAttribute("data-tab-group");
        var tIdx = tabBtn.getAttribute("data-tab-idx");
        var container = tabBtn.closest(".code-tabs");
        if (container) {
          container.querySelectorAll('.code-tab-btn[data-tab-group="' + grp + '"]').forEach(function (b) {
            var act = b.getAttribute("data-tab-idx") === tIdx;
            b.classList.toggle("active", act);
            b.setAttribute("aria-selected", act ? "true" : "false");
          });
          container.querySelectorAll('.code-tab-panel[data-tab-panel="' + grp + '"]').forEach(function (p) {
            var act = p.getAttribute("data-tab-idx") === tIdx;
            p.classList.toggle("active", act);
            if (act) p.removeAttribute("hidden");
            else p.setAttribute("hidden", "");
          });
        }
        return;
      }

      var copyBtn = target.closest("[data-copy]");
      if (copyBtn) {
        var code = decodeURIComponent(copyBtn.getAttribute("data-copy") || "");
        copyToClipboard(code, copyBtn);
        return;
      }

      var compBtn = target.closest("#toggle-complete-btn");
      if (compBtn) {
        var slug = compBtn.getAttribute("data-slug");
        toggleChapterCompleted(slug);
        renderCurrentRoute({ preserveScroll: true });
        return;
      }

      var quizOpt = target.closest("[data-quiz-slug]");
      if (quizOpt) {
        var qSlug = quizOpt.getAttribute("data-quiz-slug");
        var qIdx = Number(quizOpt.getAttribute("data-quiz-idx"));
        var oIdx = Number(quizOpt.getAttribute("data-quiz-opt"));
        state.progress.quizzes[qSlug + ":" + qIdx] = oIdx;
        saveProgress();
        var chapter = (getGuide().chapters || []).find(function (c) { return c.slug === qSlug; });
        var quizBox = document.getElementById("mini-retos");
        if (chapter && quizBox) {
          quizBox.outerHTML = renderQuiz(chapter);
        }
        return;
      }

      var pipePreset = target.closest("[data-pipe-preset]");
      if (pipePreset) {
        state.pipeline.preset = pipePreset.getAttribute("data-pipe-preset");
        var root = pipePreset.closest("[data-pipeline-root]");
        if (root) {
          root.outerHTML = renderPipelineWidget(root.getAttribute("data-pipeline-title") || undefined);
        }
        return;
      }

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

      var roadmapPill = target.closest("[data-roadmap-level]");
      if (roadmapPill) {
        state.roadmapLevel = roadmapPill.getAttribute("data-roadmap-level") || "all";
        document.querySelectorAll("[data-roadmap-level]").forEach(function (el) {
          var isAct = el.getAttribute("data-roadmap-level") === state.roadmapLevel;
          el.classList.toggle("active", isAct);
          el.setAttribute("aria-pressed", isAct ? "true" : "false");
        });
        var rmHost = document.getElementById("roadmap-chapters-host");
        if (rmHost) rmHost.innerHTML = renderRoadmapChaptersHtml();
        return;
      }

      var domPill = target.closest("[data-domain]");
      if (domPill) {
        state.stdlibFilter.domain = domPill.getAttribute("data-domain");
        document.querySelectorAll(".domain-pill[data-domain]").forEach(function (el) {
          el.classList.toggle("active", el.getAttribute("data-domain") === state.stdlibFilter.domain);
        });
        refreshStdlibViews();
        return;
      }

      var stdToggle = target.closest("[data-std-toggle]");
      if (stdToggle) {
        var which = stdToggle.getAttribute("data-std-toggle");
        if (which === "noalloc") {
          state.stdlibFilter.onlyNoAlloc = !state.stdlibFilter.onlyNoAlloc;
          stdToggle.classList.toggle("active", state.stdlibFilter.onlyNoAlloc);
        } else if (which === "verified") {
          state.stdlibFilter.onlyVerified = !state.stdlibFilter.onlyVerified;
          stdToggle.classList.toggle("active", state.stdlibFilter.onlyVerified);
        }
        refreshStdlibViews();
        return;
      }

      var searchItem = target.closest("[data-search-idx]");
      if (searchItem) {
        activateSearchResult(Number(searchItem.getAttribute("data-search-idx")));
        return;
      }
    });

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

    document.addEventListener("beforematch", function (ev) {
      var panel = ev.target && ev.target.closest ? ev.target.closest(".cg-panel[data-cg-panel]") : null;
      if (panel) {
        activateContractGuardTab(
          panel.closest(".contract-guard"),
          panel.getAttribute("data-cg-panel"),
          Number(panel.getAttribute("data-cg-idx")),
          false
        );
      }
    });

    document.addEventListener("keydown", function (ev) {
      var cgTab = ev.target && ev.target.closest ? ev.target.closest(".cg-tab[data-cg-tab]") : null;
      if (cgTab && (ev.key === "ArrowRight" || ev.key === "ArrowLeft" || ev.key === "Home" || ev.key === "End")) {
        var cgContainer = cgTab.closest(".contract-guard");
        var cgGrp = cgTab.getAttribute("data-cg-tab");
        if (cgContainer && cgGrp) {
          var tabs = Array.prototype.slice.call(cgContainer.querySelectorAll('.cg-tab[data-cg-tab="' + cgGrp + '"]'));
          if (tabs.length) {
            var cur = tabs.indexOf(cgTab);
            var next = cur;
            if (ev.key === "ArrowRight") next = (cur + 1) % tabs.length;
            else if (ev.key === "ArrowLeft") next = (cur - 1 + tabs.length) % tabs.length;
            else if (ev.key === "Home") next = 0;
            else if (ev.key === "End") next = tabs.length - 1;
            ev.preventDefault();
            activateContractGuardTab(cgContainer, cgGrp, next, true);
            return;
          }
        }
      }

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

    global.addEventListener("hashchange", function () { renderCurrentRoute(); });
  }

  /* ==========================================================================
   * Bootstrap
   * ========================================================================== */
  function init() {
    var guide = getGuide();
    var verEl = document.getElementById("header-version");
    if (verEl && guide.meta && guide.meta.version) {
      verEl.textContent = "v" + guide.meta.version;
    }
    syncThemeIcons();
    syncStaticChrome();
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
