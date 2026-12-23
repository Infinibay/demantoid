# Sitio Web Oficial de Documentación y Tutorial de Demantoid

Aplicación web estática **cero dependencias** (HTML5 + CSS3 + JavaScript puro, sin `node_modules` ni paso de compilación) que ofrece el tutorial paso a paso, la referencia del lenguaje, el explorador de los 62 módulos `std/` y el diagrama interactivo del pipeline de verificación y optimización LLVM 23.

## Inicio rápido

### Opción 1 — Lanzador incluido (recomendado)

```bash
./website/serve.sh          # Sirve en http://localhost:8080
./website/serve.sh 3000     # Puerto personalizado
```

El script usa `python3 -m http.server` y, si no está disponible, intenta automáticamente con `python`, `npx serve` o `ruby`.

### Opción 2 — Servidor manual con Python

```bash
python3 -m http.server -d website 8080
```

### Opción 3 — Apertura directa sin servidor

Abre `website/index.html` directamente en tu navegador (`file://...`). Todos los scripts se cargan de forma clásica sin módulos ES ni peticiones CORS.

## Características principales

- **Diseño inspirado en la gema Demantoid**: tema oscuro obsidiana con acentos esmeralda/prismáticos por defecto y selector instantáneo a tema claro porcelana (guardado en `localStorage`).
- **Tutorial paso a paso con progreso persistente**: marca lecciones completadas, visualiza tu avance en la barra lateral y resuelve los **mini-retos interactivos** al final de cada capítulo con retroalimentación inmediata.
- **Resaltador de sintaxis nativo para Demantoid (`highlighter.js`)**: tokenizador de una sola pasada para palabras clave de verificación (`verified`, `total`, `requires`, `ensures`, `invariant`, `forall`, `proof`, `old`, `no_alloc`, `trusted`, `extern_spec`), `@campos`, `:símbolos`, rangos `..`/`..=`/`...`, `==>`, `|>`, strings con `#{interpolación}` y raw strings `r#"..."#`, además de `bash`, `llvm`, `c`, `toml` y `json`.
- **Buscador instantáneo (`Ctrl+K` / `Cmd+K` o `/`)**: búsqueda tolerante a acentos sobre capítulos, secciones, comandos `dm` y los 62 módulos `std/` con navegación completa por teclado (`↑`, `↓`, `Enter`, `Esc`).
- **Explorador de la Librería Estándar (`#stdlib`)**: filtrado en vivo por los 11 dominios (`Root`, `std.core.*`, `std.col.*`, `std.text.*`, `std.io.*`, `std.os.*`, `std.sync.*`, `std.crypto.*`, `std.net.*`, `std.data.*`, `std.math.*`), chips `no_alloc` / `verified` y tarjetas desplegables con tipos, funciones y ejemplos copiables.
- **Pipeline Interactivo Verificador → LLVM 23**: explica visualmente cómo `requires`, `ensures`, `total`, `MVS` y `no_alloc` se traducen a `@llvm.assume`, `range(...)`, `willreturn`, `noalias` y `nofree`.

## Estructura de archivos

```text
website/
├── index.html          # Shell semántico, logo SVG Demantoid y modal de búsqueda
├── styles.css          # Sistema de diseño oscuro/claro, tipografía y layout responsive
├── highlighter.js      # Tokenizador y resaltador de sintaxis para .dm, LLVM IR, Bash y C
├── app.js              # Router hash (#home, #guide/<slug>, #stdlib/<mod>, #cli), quizzes y progreso
├── serve.sh            # Lanzador HTTP local cero dependencias
├── README.md           # Esta guía
└── data/
    ├── guide.js        # Contenido completo del tutorial (window.DEMANTOID_GUIDE)
    └── stdlib.js       # Catálogo completo de los 62 módulos std/ (window.DEMANTOID_STDLIB)
```

## Rutas de enlace profundo (hash)

- `#home` — Portada, estadísticas, pipeline interactivo y mapa de capítulos.
- `#guide/<slug>` — Capítulo concreto del tutorial (y `#guide/<slug>/<seccion>`).
- `#stdlib` y `#stdlib/<modulo>` — Explorador de la librería estándar (auto-despliega el módulo enlazado).
- `#cli` — Referencia rápida de los subcomandos `dm` y el optimizador.
