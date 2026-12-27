/* Demantoid Syntax Highlighter — zero-dependency single-pass tokenizer
 * Exposes window.DemantoidHighlighter = { highlight, escapeHtml }
 */
(function (global) {
  "use strict";

  function escapeHtml(str) {
    return String(str)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function span(cls, text) {
    return '<span class="tok-' + cls + '">' + escapeHtml(text) + "</span>";
  }

  var VERIFY_KEYWORDS = new Set([
    "verified", "total", "pure", "spec", "requires", "ensures",
    "invariant", "decreases", "forall", "proof", "old", "no_alloc",
    "trusted", "extern_spec"
  ]);

  var CONTROL_KEYWORDS = new Set([
    "module", "def", "end", "struct", "enum", "trait", "impl", "extend",
    "view", "indirect", "mut", "take", "uses", "region", "task_scope", "defer",
    "match", "case", "when", "if", "elsif", "else", "then", "unless",
    "while", "for", "in", "not", "return", "break", "next", "or",
    "try", "with", "do", "const", "type", "where", "import", "using",
    "pub", "as", "via", "delegate", "to", "any", "yield",
    "saturating", "fast_math", "dispatch", "cpu", "gpu", "kernel"
  ]);

  var LITERAL_KEYWORDS = new Set(["true", "false", "nil"]);
  var SELF_KEYWORDS = new Set(["self", "Self", "it"]);

  var BUILTIN_FUNCS = new Set([
    "assert", "puts", "eputs", "print", "eprint", "println", "spawn_detached"
  ]);

  var BUILTIN_TYPES = new Set([
    "Option", "Result", "Some", "None", "Ok", "Err", "Unit",
    "Bool", "Char", "Int", "Int8", "Int16", "Int32", "Int64", "Int128",
    "UInt8", "UInt16", "UInt32", "UInt64", "UInt128", "ISize", "USize", "Size",
    "Float16", "BFloat16", "Float8E4M3", "F8E4M3", "FP8", "Float8E5M2", "F8E5M2",
    "Float4E2M1", "F4E2M1", "FP4", "Float4x2", "FP4x2", "Float32", "Float64",
    "Vec", "u8x16", "u8x32", "i8x16", "i32x4", "i32x8", "u32x4", "u64x2", "u64x4",
    "f16x8", "bf16x8", "f32x4", "f32x8", "f64x2", "f64x4",
    "String", "StrView", "Bytes", "ByteSlice",
    "Slice", "Array", "FixedArray", "Map", "Set", "Deque", "BinaryHeap",
    "Hash", "Box", "Pool", "Handle", "PoolCursor", "Shared", "Ref", "Arena", "Channel",
    "Locked", "OnceCell", "Mutex", "AtomicI64", "AtomicBool", "AtomicU128",
    "Cpu", "Gpu", "GpuSlice", "GpuBufF32", "GpuBufI32", "CryptoHw", "Mem", "Atomic", "Bits",
    "Path", "CStr", "RawPtr", "Ptr", "MmioReg", "MmioReadReg",
    "Seq", "Drop", "Copy", "Ffi",
    "Enumerable", "Comparable", "Equatable", "Hashable", "Reader", "Writer"
  ]);

  var MULTI_OPS = [
    "==>", "??=", "...", "..=", "|>", "->", "=>", "::", "??", "?.", "&.",
    "<<", ">>", "<=", ">=", "==", "!=", "&&", "||", "+=", "-=", "*=", "/=", "%=", ".."
  ];

  function isIdentStart(ch) {
    return (ch >= "a" && ch <= "z") || (ch >= "A" && ch <= "Z") || ch === "_";
  }

  function isIdentPart(ch) {
    return isIdentStart(ch) || (ch >= "0" && ch <= "9");
  }

  function isDigit(ch) {
    return ch >= "0" && ch <= "9";
  }

  function isHexDigit(ch) {
    return isDigit(ch) || (ch >= "a" && ch <= "f") || (ch >= "A" && ch <= "F");
  }

  function matchRawString(src, i) {
    if (src[i] !== "r") return null;
    var j = i + 1;
    var hashes = 0;
    while (j < src.length && src[j] === "#") {
      hashes++;
      j++;
    }
    if (j >= src.length || src[j] !== '"') return null;
    j++; // opening quote
    var closeSeq = '"' + "#".repeat(hashes);
    var closeIdx = src.indexOf(closeSeq, j);
    if (closeIdx === -1) {
      return { end: src.length, text: src.slice(i) };
    }
    return { end: closeIdx + closeSeq.length, text: src.slice(i, closeIdx + closeSeq.length) };
  }

  function tokenizeDemantoid(src) {
    var out = "";
    var i = 0;
    var len = src.length;
    var prevSignificant = "";

    while (i < len) {
      var ch = src[i];

      // 1. Whitespace
      if (ch === " " || ch === "\t" || ch === "\r" || ch === "\n") {
        var wsStart = i;
        while (i < len && (src[i] === " " || src[i] === "\t" || src[i] === "\r" || src[i] === "\n")) i++;
        out += src.slice(wsStart, i);
        continue;
      }

      // 2. Attributes #[repr(C)]
      if (ch === "#" && src[i + 1] === "[") {
        var attrStart = i;
        var depth = 0;
        while (i < len) {
          if (src[i] === "[") depth++;
          else if (src[i] === "]") {
            depth--;
            i++;
            if (depth <= 0) break;
            continue;
          }
          i++;
        }
        out += span("attr", src.slice(attrStart, i));
        prevSignificant = "]";
        continue;
      }

      // 3. Line comment # ...
      if (ch === "#") {
        var cStart = i;
        while (i < len && src[i] !== "\n") i++;
        out += span("comment", src.slice(cStart, i));
        continue;
      }

      // 4. Raw strings r"..." or r#"..."#
      if (ch === "r" && (src[i + 1] === '"' || src[i + 1] === "#")) {
        var raw = matchRawString(src, i);
        if (raw) {
          out += span("string", raw.text);
          i = raw.end;
          prevSignificant = "str";
          continue;
        }
      }

      // 5. Double-quoted string with escapes and #{interp}
      if (ch === '"') {
        out += '<span class="tok-string">&quot;';
        i++;
        var buf = "";
        while (i < len && src[i] !== '"') {
          if (src[i] === "\\" && i + 1 < len) {
            if (buf) {
              out += escapeHtml(buf);
              buf = "";
            }
            var esc = src[i] + src[i + 1];
            i += 2;
            if (esc === "\\x" && i + 2 <= len) {
              esc += src.slice(i, i + 2);
              i += 2;
            } else if (esc === "\\u" && src[i] === "{") {
              var uClose = src.indexOf("}", i);
              if (uClose !== -1) {
                esc += src.slice(i, uClose + 1);
                i = uClose + 1;
              }
            }
            out += '<span class="tok-escape">' + escapeHtml(esc) + "</span>";
            continue;
          }
          if (src[i] === "#" && src[i + 1] === "{") {
            if (buf) {
              out += escapeHtml(buf);
              buf = "";
            }
            i += 2;
            var interpStart = i;
            var braceDepth = 1;
            var inSubStr = false;
            while (i < len && braceDepth > 0) {
              var ic = src[i];
              if (inSubStr) {
                if (ic === "\\") { i += 2; continue; }
                if (ic === '"') inSubStr = false;
                i++;
                continue;
              }
              if (ic === '"') { inSubStr = true; i++; continue; }
              if (ic === "{") braceDepth++;
              else if (ic === "}") {
                braceDepth--;
                if (braceDepth === 0) break;
              }
              i++;
            }
            var innerExpr = src.slice(interpStart, i);
            if (i < len && src[i] === "}") i++;
            out += '<span class="tok-interp-delim">#{</span>';
            out += '<span class="tok-interp">' + tokenizeDemantoid(innerExpr) + "</span>";
            out += '<span class="tok-interp-delim">}</span>';
            continue;
          }
          buf += src[i];
          i++;
        }
        if (buf) out += escapeHtml(buf);
        if (i < len && src[i] === '"') {
          out += "&quot;";
          i++;
        }
        out += "</span>";
        prevSignificant = "str";
        continue;
      }

      // 6. Char literal 'a' or '\n'
      if (ch === "'") {
        var chMatch = src.slice(i).match(/^'(?:\\(?:[nrt0\\'"]|x[0-9a-fA-F]{2})|[^'\\\n])'/);
        if (chMatch) {
          out += span("string", chMatch[0]);
          i += chMatch[0].length;
          prevSignificant = "char";
          continue;
        }
      }

      // 7. Numbers (0x, 0b, 0o, float, int + optional type suffix)
      if (isDigit(ch)) {
        var numStart = i;
        if (ch === "0" && (src[i + 1] === "x" || src[i + 1] === "X")) {
          i += 2;
          while (i < len && (isHexDigit(src[i]) || src[i] === "_")) i++;
        } else if (ch === "0" && (src[i + 1] === "b" || src[i + 1] === "B")) {
          i += 2;
          while (i < len && (src[i] === "0" || src[i] === "1" || src[i] === "_")) i++;
        } else if (ch === "0" && (src[i + 1] === "o" || src[i + 1] === "O")) {
          i += 2;
          while (i < len && ((src[i] >= "0" && src[i] <= "7") || src[i] === "_")) i++;
        } else {
          while (i < len && (isDigit(src[i]) || src[i] === "_")) i++;
          // Float decimal part (avoid consuming range operator `..`)
          if (src[i] === "." && isDigit(src[i + 1])) {
            i++;
            while (i < len && (isDigit(src[i]) || src[i] === "_")) i++;
          }
          if ((src[i] === "e" || src[i] === "E") && (isDigit(src[i + 1]) || ((src[i + 1] === "+" || src[i + 1] === "-") && isDigit(src[i + 2])))) {
            i++;
            if (src[i] === "+" || src[i] === "-") i++;
            while (i < len && (isDigit(src[i]) || src[i] === "_")) i++;
          }
        }
        var numCore = src.slice(numStart, i);
        var suffixMatch = src.slice(i).match(/^(_?(?:[iu](?:8|16|32|64|128|size)|f(?:32|64)))(?![a-zA-Z0-9_])/);
        if (suffixMatch) {
          out += span("number", numCore) + span("type", suffixMatch[1]);
          i += suffixMatch[1].length;
        } else {
          out += span("number", numCore);
        }
        prevSignificant = "num";
        continue;
      }

      // 8. Instance field @field
      if (ch === "@" && isIdentStart(src[i + 1])) {
        var fStart = i;
        i++;
        while (i < len && isIdentPart(src[i])) i++;
        out += span("field", src.slice(fStart, i));
        prevSignificant = "field";
        continue;
      }

      // 9. Block shorthand &:method
      if (ch === "&" && src[i + 1] === ":" && isIdentStart(src[i + 2])) {
        var shStart = i;
        i += 2;
        while (i < len && isIdentPart(src[i])) i++;
        if (src[i] === "?" || src[i] === "!") i++;
        out += span("symbol", src.slice(shStart, i));
        prevSignificant = "sym";
        continue;
      }

      // 10. Symbol :name (not :: and not after identifier/type)
      if (ch === ":" && src[i + 1] !== ":" && isIdentStart(src[i + 1])) {
        var prevCh = i > 0 ? src[i - 1] : " ";
        if (!isIdentPart(prevCh) && prevCh !== ":" && prevCh !== ")" && prevCh !== "]") {
          var symStart = i;
          i++;
          while (i < len && isIdentPart(src[i])) i++;
          if (src[i] === "?" || src[i] === "!") i++;
          out += span("symbol", src.slice(symStart, i));
          prevSignificant = "sym";
          continue;
        }
      }

      // 11. Identifiers, keywords, types, functions
      if (isIdentStart(ch)) {
        var idStart = i;
        while (i < len && isIdentPart(src[i])) i++;
        // Allow trailing ? or ! on Demantoid method/predicate/mutating identifiers
        var hasSuffix = false;
        if ((src[i] === "?" && src[i + 1] !== "?" && src[i + 1] !== ".") || (src[i] === "!" && src[i + 1] !== "=")) {
          i++;
          hasSuffix = true;
        }
        var word = src.slice(idStart, i);
        var nextNonSpace = i;
        while (nextNonSpace < len && (src[nextNonSpace] === " " || src[nextNonSpace] === "\t")) nextNonSpace++;

        if (prevSignificant === "def") {
          out += span("func-def", word);
        } else if (prevSignificant === "struct" || prevSignificant === "enum" || prevSignificant === "trait" || prevSignificant === "type") {
          out += span("type", word);
        } else if (VERIFY_KEYWORDS.has(word)) {
          out += span("verify", word);
        } else if (CONTROL_KEYWORDS.has(word)) {
          out += span("keyword", word);
        } else if (LITERAL_KEYWORDS.has(word)) {
          out += span("literal", word);
        } else if (SELF_KEYWORDS.has(word)) {
          out += span("self", word);
        } else if (BUILTIN_TYPES.has(word)) {
          out += span("type", word);
        } else if (BUILTIN_FUNCS.has(word)) {
          out += span("builtin", word);
        } else if (/^[A-Z][A-Z0-9_]+$/.test(word) && word.length >= 2) {
          out += span("const", word);
        } else if (/^[A-Z]/.test(word)) {
          out += span("type", word);
        } else if (hasSuffix) {
          out += span("func", word);
        } else if (src[nextNonSpace] === "(" || (src[nextNonSpace] === "[" && prevSignificant === ".")) {
          out += span("func", word);
        } else if (src[nextNonSpace] === ":" && src[nextNonSpace + 1] !== ":") {
          // Named argument or struct field label `reason:` / `link:` / `port:`
          out += span("label", word);
        } else {
          out += escapeHtml(word);
        }
        prevSignificant = word;
        continue;
      }

      // 12. Multi-character operators
      var matchedOp = null;
      for (var opIdx = 0; opIdx < MULTI_OPS.length; opIdx++) {
        var op = MULTI_OPS[opIdx];
        if (src.startsWith(op, i)) {
          matchedOp = op;
          break;
        }
      }
      if (matchedOp) {
        var opClass = (matchedOp === "==>" || matchedOp === "|>" || matchedOp === "..." || matchedOp === "..=" || matchedOp === "..")
          ? "op-special"
          : "op";
        out += span(opClass, matchedOp);
        i += matchedOp.length;
        prevSignificant = matchedOp;
        continue;
      }

      // 13. Single-character operators and punctuation
      if ("+-*/%=<>!&|^?".indexOf(ch) !== -1) {
        out += span("op", ch);
        i++;
        prevSignificant = ch;
        continue;
      }

      if ("()[]{}:,.;".indexOf(ch) !== -1) {
        out += span("punct", ch);
        i++;
        prevSignificant = ch;
        continue;
      }

      out += escapeHtml(ch);
      i++;
    }

    return out;
  }

  function tokenizeBash(src) {
    var lines = src.split("\n");
    return lines.map(function (line) {
      var trimmed = line.trimStart();
      if (trimmed.startsWith("#")) {
        return span("comment", line);
      }
      var out = "";
      var i = 0;
      var isCmdStart = true;
      while (i < line.length) {
        var ch = line[i];
        if (ch === " " || ch === "\t") {
          out += ch;
          i++;
          continue;
        }
        if (ch === "#") {
          out += span("comment", line.slice(i));
          break;
        }
        if (ch === '"' || ch === "'") {
          var q = ch;
          var s = i++;
          while (i < line.length && line[i] !== q) {
            if (q === '"' && line[i] === "\\") i++;
            i++;
          }
          if (i < line.length) i++;
          out += span("string", line.slice(s, i));
          isCmdStart = false;
          continue;
        }
        if (ch === "$" && i === 0 && line[1] === " ") {
          out += span("punct", "$");
          i++;
          continue;
        }
        var tokStart = i;
        while (i < line.length && line[i] !== " " && line[i] !== "\t" && line[i] !== '"' && line[i] !== "'") i++;
        var tok = line.slice(tokStart, i);
        if (tok === "&&" || tok === "||" || tok === "|" || tok === ";") {
          out += span("op-special", tok);
          isCmdStart = true;
        } else if (isCmdStart) {
          out += span(tok === "dm" ? "verify" : "func-def", tok);
          isCmdStart = false;
        } else if (tok.startsWith("-")) {
          out += span("attr", tok);
        } else if (/^(parse|check|verify|build|run|bench|audit|fmt|init|test|lsp)$/.test(tok)) {
          out += span("keyword", tok);
        } else if (tok.startsWith("$")) {
          out += span("field", tok);
        } else {
          out += escapeHtml(tok);
        }
      }
      return out;
    }).join("\n");
  }

  function tokenizeLlvm(src) {
    var LLVM_KW = new Set([
      "define", "declare", "ret", "br", "switch", "call", "tail", "icmp", "fcmp",
      "add", "sub", "mul", "sdiv", "udiv", "srem", "urem", "getelementptr",
      "load", "store", "alloca", "phi", "select", "zext", "sext", "trunc",
      "bitcast", "to", "label", "entry", "void", "ptr", "nuw", "nsw", "inbounds",
      "exact", "noundef", "nonnull", "noalias", "readonly", "readnone", "writeonly",
      "nofree", "nosync", "willreturn", "nounwind", "memory", "none", "read",
      "dereferenceable", "align", "range", "internal", "private", "external", "dso_local"
    ]);
    var out = "";
    var i = 0;
    while (i < src.length) {
      var ch = src[i];
      if (ch === ";") {
        var s = i;
        while (i < src.length && src[i] !== "\n") i++;
        out += span("comment", src.slice(s, i));
        continue;
      }
      if (ch === '"') {
        var qs = i++;
        while (i < src.length && src[i] !== '"') {
          if (src[i] === "\\") i++;
          i++;
        }
        if (i < src.length) i++;
        out += span("string", src.slice(qs, i));
        continue;
      }
      if (ch === "@" || ch === "%") {
        var vs = i++;
        while (i < src.length && /[a-zA-Z0-9_.$]/.test(src[i])) i++;
        var sym = src.slice(vs, i);
        out += span(sym.startsWith("@llvm.") ? "verify" : (ch === "@" ? "func-def" : "field"), sym);
        continue;
      }
      if (isDigit(ch) || (ch === "-" && isDigit(src[i + 1]))) {
        var ns = i;
        if (ch === "-") i++;
        while (i < src.length && /[0-9a-fA-Fx.]/.test(src[i])) i++;
        out += span("number", src.slice(ns, i));
        continue;
      }
      if (isIdentStart(ch)) {
        var ws = i;
        while (i < src.length && /[a-zA-Z0-9_.]/.test(src[i])) i++;
        var w = src.slice(ws, i);
        if (/^i\d+$/.test(w) || w === "float" || w === "double" || w === "ptr" || w === "void") {
          out += span("type", w);
        } else if (w === "willreturn" || w === "noalias" || w === "nonnull" || w === "nofree" || w === "nsw" || w === "nuw" || w === "inbounds" || w === "range" || w === "dereferenceable" || w === "memory") {
          out += span("verify", w);
        } else if (LLVM_KW.has(w)) {
          out += span("keyword", w);
        } else {
          out += escapeHtml(w);
        }
        continue;
      }
      out += escapeHtml(ch);
      i++;
    }
    return out;
  }

  function tokenizeC(src) {
    var C_KW = new Set([
      "const", "static", "extern", "struct", "enum", "union", "typedef", "return",
      "if", "else", "for", "while", "switch", "case", "default", "break", "continue",
      "sizeof", "volatile", "inline"
    ]);
    var C_TYPES = new Set([
      "void", "int", "char", "long", "short", "unsigned", "signed", "float", "double",
      "bool", "size_t", "int8_t", "int16_t", "int32_t", "int64_t",
      "uint8_t", "uint16_t", "uint32_t", "uint64_t", "uintptr_t"
    ]);
    var out = "";
    var i = 0;
    while (i < src.length) {
      var ch = src[i];
      if (ch === "/" && src[i + 1] === "/") {
        var cs = i;
        while (i < src.length && src[i] !== "\n") i++;
        out += span("comment", src.slice(cs, i));
        continue;
      }
      if (ch === "/" && src[i + 1] === "*") {
        var bs = i;
        var close = src.indexOf("*/", i + 2);
        i = close === -1 ? src.length : close + 2;
        out += span("comment", src.slice(bs, i));
        continue;
      }
      if (ch === "#") {
        var ps = i;
        while (i < src.length && src[i] !== "\n") i++;
        out += span("attr", src.slice(ps, i));
        continue;
      }
      if (ch === '"' || ch === "'") {
        var q = ch;
        var ss = i++;
        while (i < src.length && src[i] !== q) {
          if (src[i] === "\\") i++;
          i++;
        }
        if (i < src.length) i++;
        out += span("string", src.slice(ss, i));
        continue;
      }
      if (isDigit(ch)) {
        var ns = i;
        while (i < src.length && /[0-9a-fA-FxXuUlL.]/.test(src[i])) i++;
        out += span("number", src.slice(ns, i));
        continue;
      }
      if (isIdentStart(ch)) {
        var ws = i;
        while (i < src.length && isIdentPart(src[i])) i++;
        var w = src.slice(ws, i);
        if (C_KW.has(w)) out += span("keyword", w);
        else if (C_TYPES.has(w)) out += span("type", w);
        else if (w === "NULL" || w === "true" || w === "false") out += span("literal", w);
        else if (src[i] === "(") out += span("func", w);
        else out += escapeHtml(w);
        continue;
      }
      out += escapeHtml(ch);
      i++;
    }
    return out;
  }

  function tokenizeTomlOrJson(src, isJson) {
    var out = "";
    var i = 0;
    while (i < src.length) {
      var ch = src[i];
      if (!isJson && ch === "#") {
        var cs = i;
        while (i < src.length && src[i] !== "\n") i++;
        out += span("comment", src.slice(cs, i));
        continue;
      }
      if (!isJson && ch === "[") {
        var hs = i;
        while (i < src.length && src[i] !== "]" && src[i] !== "\n") i++;
        if (src[i] === "]") i++;
        out += span("verify", src.slice(hs, i));
        continue;
      }
      if (ch === '"') {
        var ss = i++;
        while (i < src.length && src[i] !== '"') {
          if (src[i] === "\\") i++;
          i++;
        }
        if (i < src.length) i++;
        var j = i;
        while (j < src.length && (src[j] === " " || src[j] === "\t")) j++;
        var isKey = isJson && src[j] === ":";
        out += span(isKey ? "label" : "string", src.slice(ss, i));
        continue;
      }
      if (isDigit(ch) || (ch === "-" && isDigit(src[i + 1]))) {
        var ns = i;
        if (ch === "-") i++;
        while (i < src.length && /[0-9._eE+-]/.test(src[i])) i++;
        out += span("number", src.slice(ns, i));
        continue;
      }
      if (isIdentStart(ch)) {
        var ws = i;
        while (i < src.length && (isIdentPart(src[i]) || src[i] === "-")) i++;
        var w = src.slice(ws, i);
        if (w === "true" || w === "false" || w === "null") out += span("literal", w);
        else {
          var k = i;
          while (k < src.length && src[k] === " ") k++;
          out += span(!isJson && src[k] === "=" ? "label" : "type", w);
        }
        continue;
      }
      out += escapeHtml(ch);
      i++;
    }
    return out;
  }

  function tokenizeDiag(src) {
    var lines = src.split("\n");
    var inCounter = false;
    return lines.map(function (line) {
      if (inCounter) {
        if (/^\s{10,}\S/.test(line) && !/^\s*=/.test(line)) {
          return span("diag-counter-val", line);
        }
        inCounter = false;
      }
      if (/^\s*\$\s+/.test(line)) {
        var mCmd = line.match(/^(\s*\$)(\s+)(.*)$/);
        if (mCmd) {
          return span("diag-prompt", mCmd[1]) + mCmd[2] + tokenizeBash(mCmd[3]);
        }
      }
      var mErr = line.match(/^(\s*error(?:\[[^\]]+\])?:)(.*)$/);
      if (mErr) {
        return span("diag-error", mErr[1]) + span("diag-error-msg", mErr[2]);
      }
      var mArrow = line.match(/^(\s*-->)(.*)$/);
      if (mArrow) {
        return span("diag-arrow", mArrow[1]) + span("diag-path", mArrow[2]);
      }
      var mCounter = line.match(/^(\s*=\s*note:\s*counterexample:)(.*)$/);
      if (mCounter) {
        inCounter = true;
        return span("diag-counter-label", mCounter[1]) + span("diag-counter-val", mCounter[2]);
      }
      var mNote = line.match(/^(\s*=\s*note:)(.*)$/);
      if (mNote) {
        return span("diag-note", mNote[1]) + escapeHtml(mNote[2]);
      }
      var mHelp = line.match(/^(\s*=\s*help:)(.*)$/);
      if (mHelp) {
        return span("diag-help", mHelp[1]) + escapeHtml(mHelp[2]);
      }
      var mCaret = line.match(/^(\s*\d*\s*\|)(\s*\^+[~^]*)(.*)$/);
      if (mCaret) {
        return span("diag-gutter", mCaret[1]) + span("diag-caret", mCaret[2] + mCaret[3]);
      }
      var mCode = line.match(/^(\s*\d+\s*\|)(.*)$/);
      if (mCode) {
        return span("diag-gutter", mCode[1]) + tokenizeDemantoid(mCode[2]);
      }
      if (/^\s*\|$/.test(line)) {
        return span("diag-gutter", line);
      }
      if (/^\s*#/.test(line)) {
        return span("comment", line);
      }
      return escapeHtml(line);
    }).join("\n");
  }

  function highlight(code, lang) {
    var text = String(code == null ? "" : code);
    var normalized = String(lang || "dm").toLowerCase().trim();
    if (normalized === "dm" || normalized === "demantoid") {
      return tokenizeDemantoid(text);
    }
    if (normalized === "diag" || normalized === "diagnostic") {
      return tokenizeDiag(text);
    }
    if (normalized === "bash" || normalized === "sh" || normalized === "shell" || normalized === "zsh") {
      return tokenizeBash(text);
    }
    if (normalized === "llvm" || normalized === "ll" || normalized === "ir") {
      return tokenizeLlvm(text);
    }
    if (normalized === "c" || normalized === "h") {
      return tokenizeC(text);
    }
    if (normalized === "toml") {
      return tokenizeTomlOrJson(text, false);
    }
    if (normalized === "json") {
      return tokenizeTomlOrJson(text, true);
    }
    return escapeHtml(text);
  }

  global.DemantoidHighlighter = {
    highlight: highlight,
    escapeHtml: escapeHtml
  };
})(typeof window !== "undefined" ? window : globalThis);
