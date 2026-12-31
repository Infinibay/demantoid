//! Binary metadata format (`DMMETA v1`) and `.dmh` interface header generator for
//! Demantoid Native Dynamic Libraries (DLLD).
//!
//! Embedded into `.so` (`.demantoid.meta`), `.dylib` (`__DATA,__dm_meta`), and
//! `.dll` (`.dmmeta`) via `@__dm_abi_descriptor(ptr %out_len) -> ptr`.

use std::fmt::Write as _;

pub const DM_META_MAGIC: &[u8; 8] = b"DMMETA\x01\x00";
pub const DM_ABI_VERSION: u32 = 1;

// Module-level flags
pub const DM_FLAG_NO_ALLOC: u32 = 1 << 0;
pub const DM_FLAG_FREESTANDING: u32 = 1 << 1;
pub const DM_FLAG_VERIFIED_ALL: u32 = 1 << 2;

// Capability bitmask (matches `demantoid_verify::Capability`)
pub const DM_CAP_FS: u64 = 1 << 0;
pub const DM_CAP_NET: u64 = 1 << 1;
pub const DM_CAP_PROC: u64 = 1 << 2;
pub const DM_CAP_ENV: u64 = 1 << 3;
pub const DM_CAP_FFI: u64 = 1 << 4;
pub const DM_CAP_UNSAFE: u64 = 1 << 5;
pub const DM_CAP_GPU: u64 = 1 << 6;
pub const DM_CAP_SYNC: u64 = 1 << 7;

// Parameter MVS ownership modes
pub const DM_PARAM_BORROW: u8 = 0;
pub const DM_PARAM_MUT: u8 = 1;
pub const DM_PARAM_TAKE: u8 = 2;
pub const DM_PARAM_VIEW: u8 = 3;

// Function flags
pub const DM_FN_VERIFIED: u32 = 1 << 0;
pub const DM_FN_TOTAL: u32 = 1 << 1;
pub const DM_FN_PURE: u32 = 1 << 2;
pub const DM_FN_READONLY: u32 = 1 << 3;
pub const DM_FN_NO_ALLOC: u32 = 1 << 4;
pub const DM_FN_IS_METHOD: u32 = 1 << 5;

// Type flags
pub const DM_TY_LINEAR: u32 = 1 << 0;
pub const DM_TY_VIEW: u32 = 1 << 1;
pub const DM_TY_OPAQUE: u32 = 1 << 2;
pub const DM_TY_REPR_C: u32 = 1 << 3;
pub const DM_TY_PACKED: u32 = 1 << 4;
pub const DM_TY_HAS_DROP: u32 = 1 << 5;
pub const DM_TY_ENUM: u32 = 1 << 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DmMetaType {
    pub name: String,
    pub flags: u32,
    pub size: u32,
    pub align: u32,
    pub drop_sym: String,
    pub fields: Vec<(String, String, u32)>, // (field_name, type_str, byte_offset)
    pub invariants: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DmMetaParam {
    pub name: String,
    pub type_str: String,
    pub mode: u8,
    pub is_linear: bool,
    pub is_view: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DmMetaSymbol {
    pub exported_sym: String,
    pub qualified_name: String,
    pub fn_flags: u32,
    pub params: Vec<DmMetaParam>,
    pub ret_type: String,
    pub ret_is_linear: bool,
    pub requires: Vec<String>,
    pub ensures: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DmMetaModule {
    pub abi_version: u32,
    pub flags: u32,
    pub capabilities: u64,
    pub abi_hash: String,
    pub specs_hash: String,
    pub compiler_version: String,
    pub target_triple: String,
    pub module_name: String,
    pub types: Vec<DmMetaType>,
    pub symbols: Vec<DmMetaSymbol>,
}

impl DmMetaModule {
    /// Computes the deterministic SHA-256 `abi_hash` over all exported types, layouts,
    /// symbol names, MVS parameter modes, linear/view flags, and return types.
    pub fn compute_abi_hash(&self) -> String {
        let mut buf = Vec::with_capacity(1024);
        buf.extend_from_slice(&self.abi_version.to_le_bytes());
        buf.extend_from_slice(&self.flags.to_le_bytes());
        buf.extend_from_slice(&self.capabilities.to_le_bytes());
        put_str(&mut buf, &self.target_triple);
        put_str(&mut buf, &self.module_name);
        put_u32(&mut buf, self.types.len() as u32);
        for t in &self.types {
            put_str(&mut buf, &t.name);
            put_u32(&mut buf, t.flags);
            put_u32(&mut buf, t.size);
            put_u32(&mut buf, t.align);
            put_str(&mut buf, &t.drop_sym);
            put_u32(&mut buf, t.fields.len() as u32);
            for (fname, fty, off) in &t.fields {
                put_str(&mut buf, fname);
                put_str(&mut buf, fty);
                put_u32(&mut buf, *off);
            }
        }
        put_u32(&mut buf, self.symbols.len() as u32);
        for s in &self.symbols {
            put_str(&mut buf, &s.exported_sym);
            put_str(&mut buf, &s.qualified_name);
            put_u32(&mut buf, s.fn_flags);
            put_u32(&mut buf, s.params.len() as u32);
            for p in &s.params {
                put_str(&mut buf, &p.name);
                put_str(&mut buf, &p.type_str);
                buf.push(p.mode);
                buf.push(u8::from(p.is_linear));
                buf.push(u8::from(p.is_view));
            }
            put_str(&mut buf, &s.ret_type);
            buf.push(u8::from(s.ret_is_linear));
        }
        sha256_hex(&buf)
    }

    /// Encodes the metadata module into the portable little-endian `DMMETA v1` binary format.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(1024);
        out.extend_from_slice(DM_META_MAGIC);
        put_u32(&mut out, self.abi_version);
        put_u32(&mut out, self.flags);
        put_u64(&mut out, self.capabilities);
        put_str(&mut out, &self.abi_hash);
        put_str(&mut out, &self.specs_hash);
        put_str(&mut out, &self.compiler_version);
        put_str(&mut out, &self.target_triple);
        put_str(&mut out, &self.module_name);

        put_u32(&mut out, self.types.len() as u32);
        for t in &self.types {
            put_str(&mut out, &t.name);
            put_u32(&mut out, t.flags);
            put_u32(&mut out, t.size);
            put_u32(&mut out, t.align);
            put_str(&mut out, &t.drop_sym);
            put_u32(&mut out, t.fields.len() as u32);
            for (fname, fty, off) in &t.fields {
                put_str(&mut out, fname);
                put_str(&mut out, fty);
                put_u32(&mut out, *off);
            }
            put_u32(&mut out, t.invariants.len() as u32);
            for inv in &t.invariants {
                put_str(&mut out, inv);
            }
        }

        put_u32(&mut out, self.symbols.len() as u32);
        for s in &self.symbols {
            put_str(&mut out, &s.exported_sym);
            put_str(&mut out, &s.qualified_name);
            put_u32(&mut out, s.fn_flags);
            put_u32(&mut out, s.params.len() as u32);
            for p in &s.params {
                put_str(&mut out, &p.name);
                put_str(&mut out, &p.type_str);
                out.push(p.mode);
                out.push(u8::from(p.is_linear));
                out.push(u8::from(p.is_view));
            }
            put_str(&mut out, &s.ret_type);
            out.push(u8::from(s.ret_is_linear));
            put_u32(&mut out, s.requires.len() as u32);
            for r in &s.requires {
                put_str(&mut out, r);
            }
            put_u32(&mut out, s.ensures.len() as u32);
            for e in &s.ensures {
                put_str(&mut out, e);
            }
        }
        out
    }

    /// Safely decodes a `DMMETA v1` binary blob using unaligned-safe bounds-checked reads.
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < DM_META_MAGIC.len() {
            return Err("truncated DMMETA header".to_string());
        }
        if &bytes[..8] != DM_META_MAGIC {
            return Err("invalid DMMETA magic (not a Demantoid dynamic library)".to_string());
        }
        let mut cur = Cursor::new(&bytes[8..]);
        let abi_version = cur.read_u32()?;
        if abi_version != DM_ABI_VERSION {
            return Err(format!(
                "unsupported Demantoid ABI version {abi_version} (expected {DM_ABI_VERSION})"
            ));
        }
        let flags = cur.read_u32()?;
        let capabilities = cur.read_u64()?;
        let abi_hash = cur.read_str()?;
        let specs_hash = cur.read_str()?;
        let compiler_version = cur.read_str()?;
        let target_triple = cur.read_str()?;
        let module_name = cur.read_str()?;

        let ty_count = cur.read_u32()? as usize;
        let mut types = Vec::with_capacity(ty_count.min(1024));
        for _ in 0..ty_count {
            let name = cur.read_str()?;
            let tflags = cur.read_u32()?;
            let size = cur.read_u32()?;
            let align = cur.read_u32()?;
            let drop_sym = cur.read_str()?;
            let fcount = cur.read_u32()? as usize;
            let mut fields = Vec::with_capacity(fcount.min(256));
            for _ in 0..fcount {
                let fname = cur.read_str()?;
                let fty = cur.read_str()?;
                let off = cur.read_u32()?;
                fields.push((fname, fty, off));
            }
            let icount = cur.read_u32()? as usize;
            let mut invariants = Vec::with_capacity(icount.min(64));
            for _ in 0..icount {
                invariants.push(cur.read_str()?);
            }
            types.push(DmMetaType {
                name,
                flags: tflags,
                size,
                align,
                drop_sym,
                fields,
                invariants,
            });
        }

        let sym_count = cur.read_u32()? as usize;
        let mut symbols = Vec::with_capacity(sym_count.min(4096));
        for _ in 0..sym_count {
            let exported_sym = cur.read_str()?;
            let qualified_name = cur.read_str()?;
            let fn_flags = cur.read_u32()?;
            let pcount = cur.read_u32()? as usize;
            let mut params = Vec::with_capacity(pcount.min(64));
            for _ in 0..pcount {
                let pname = cur.read_str()?;
                let pty = cur.read_str()?;
                let mode = cur.read_u8()?;
                let is_linear = cur.read_u8()? != 0;
                let is_view = cur.read_u8()? != 0;
                params.push(DmMetaParam {
                    name: pname,
                    type_str: pty,
                    mode,
                    is_linear,
                    is_view,
                });
            }
            let ret_type = cur.read_str()?;
            let ret_is_linear = cur.read_u8()? != 0;
            let rcount = cur.read_u32()? as usize;
            let mut requires = Vec::with_capacity(rcount.min(64));
            for _ in 0..rcount {
                requires.push(cur.read_str()?);
            }
            let ecount = cur.read_u32()? as usize;
            let mut ensures = Vec::with_capacity(ecount.min(64));
            for _ in 0..ecount {
                ensures.push(cur.read_str()?);
            }
            symbols.push(DmMetaSymbol {
                exported_sym,
                qualified_name,
                fn_flags,
                params,
                ret_type,
                ret_is_linear,
                requires,
                ensures,
            });
        }

        Ok(Self {
            abi_version,
            flags,
            capabilities,
            abi_hash,
            specs_hash,
            compiler_version,
            target_triple,
            module_name,
            types,
            symbols,
        })
    }

    pub fn is_no_alloc(&self) -> bool {
        (self.flags & DM_FLAG_NO_ALLOC) != 0
    }

    pub fn is_verified_all(&self) -> bool {
        (self.flags & DM_FLAG_VERIFIED_ALL) != 0
    }

    pub fn capability_names(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        for (bit, name) in [
            (DM_CAP_FS, "Fs"),
            (DM_CAP_NET, "Net"),
            (DM_CAP_PROC, "Proc"),
            (DM_CAP_ENV, "Env"),
            (DM_CAP_FFI, "Ffi"),
            (DM_CAP_UNSAFE, "Unsafe"),
            (DM_CAP_GPU, "Gpu"),
            (DM_CAP_SYNC, "Sync"),
        ] {
            if (self.capabilities & bit) != 0 {
                out.push(name);
            }
        }
        out
    }

    /// Renders a valid, bodyless `.dmh` (Demantoid Metadata Header) file for this module.
    pub fn render_dmh(&self, lib_filename: &str, binary_sha256: Option<&str>) -> String {
        let mut out = String::with_capacity(1024);
        let caps = self.capability_names();
        let caps_str = if caps.is_empty() {
            "none".to_string()
        } else {
            caps.join(",")
        };
        let _ = writeln!(
            out,
            "#!dmh version={} dm={} target={}",
            self.abi_version, self.compiler_version, self.target_triple
        );
        let _ = writeln!(out, "#!dmh abi_hash={}", self.abi_hash);
        let _ = writeln!(out, "#!dmh specs_hash={}", self.specs_hash);
        let _ = writeln!(out, "#!dmh no_alloc={}", self.is_no_alloc());
        let _ = writeln!(out, "#!dmh capabilities={caps_str}");
        let _ = writeln!(out, "#!dmh lib={lib_filename}");
        if let Some(sha) = binary_sha256 {
            let _ = writeln!(out, "#!dmh binary_sha256={sha}");
        }
        out.push('\n');
        let _ = writeln!(out, "module {}", self.module_name);
        if self.is_no_alloc() {
            out.push_str("no_alloc\n");
        }
        out.push('\n');

        for t in &self.types {
            if (t.flags & DM_TY_ENUM) != 0 {
                continue;
            }
            if (t.flags & DM_TY_REPR_C) != 0 {
                out.push_str("#[repr(C)]\n");
            }
            let kw = if (t.flags & DM_TY_LINEAR) != 0 && (t.flags & DM_TY_VIEW) != 0 {
                "pub linear view struct"
            } else if (t.flags & DM_TY_LINEAR) != 0 {
                "pub linear struct"
            } else if (t.flags & DM_TY_VIEW) != 0 {
                "pub view struct"
            } else {
                "pub struct"
            };
            let _ = writeln!(out, "{kw} {}", t.name);
            for (fname, fty, _) in &t.fields {
                let _ = writeln!(out, "  {fname}: {fty}");
            }
            for inv in &t.invariants {
                let _ = writeln!(out, "  invariant {inv}");
            }
            out.push_str("end\n\n");
        }

        // Group methods by owner struct and emit top-level functions directly
        let mut free_fns: Vec<&DmMetaSymbol> = Vec::new();
        let mut methods_by_owner: std::collections::BTreeMap<&str, Vec<(&str, &DmMetaSymbol)>> =
            std::collections::BTreeMap::new();
        for sym in &self.symbols {
            if (sym.fn_flags & DM_FN_IS_METHOD) != 0 {
                if let Some((owner, mname)) = sym.qualified_name.split_once("::") {
                    methods_by_owner.entry(owner).or_default().push((mname, sym));
                    continue;
                }
            }
            free_fns.push(sym);
        }

        for sym in free_fns {
            let fn_name = sym
                .qualified_name
                .rsplit("::")
                .next()
                .unwrap_or(&sym.qualified_name);
            render_dmh_fn(&mut out, fn_name, sym, "");
            out.push('\n');
        }

        for (owner, methods) in methods_by_owner {
            let _ = writeln!(out, "impl {owner}");
            for (mname, sym) in methods {
                render_dmh_fn(&mut out, mname, sym, "  ");
            }
            out.push_str("end\n\n");
        }

        out
    }
}

fn render_dmh_fn(out: &mut String, name: &str, sym: &DmMetaSymbol, indent: &str) {
    let _ = writeln!(out, "{indent}#[dm_sym(\"{}\")]", sym.exported_sym);
    let mut mods = String::from("pub ");
    if (sym.fn_flags & DM_FN_VERIFIED) != 0 {
        mods.push_str("verified ");
    }
    if (sym.fn_flags & DM_FN_TOTAL) != 0 {
        mods.push_str("total ");
    }
    let params: Vec<String> = sym
        .params
        .iter()
        .map(|p| {
            let prefix = match p.mode {
                DM_PARAM_MUT => "mut ",
                DM_PARAM_TAKE => "take ",
                _ => "",
            };
            format!("{prefix}{}: {}", p.name, p.type_str)
        })
        .collect();
    let ret_part = if sym.ret_type.is_empty() || sym.ret_type == "Unit" {
        String::new()
    } else if !sym.ensures.is_empty() {
        format!(" -> res: {}", sym.ret_type)
    } else {
        format!(" -> {}", sym.ret_type)
    };
    if params.is_empty() {
        let _ = writeln!(out, "{indent}{mods}def {name}{ret_part}");
    } else {
        let _ = writeln!(
            out,
            "{indent}{mods}def {name}({}){ret_part}",
            params.join(", ")
        );
    }
    for req in &sym.requires {
        let _ = writeln!(out, "{indent}  requires {req}");
    }
    for ens in &sym.ensures {
        let _ = writeln!(out, "{indent}  ensures {ens}");
    }
    let _ = writeln!(out, "{indent}end");
}

/// Parses `#!dmh key=value` header lines from a `.dmh` file.
pub fn parse_dmh_headers(src: &str) -> std::collections::BTreeMap<String, String> {
    let mut map = std::collections::BTreeMap::new();
    for line in src.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("#!dmh ") else {
            if !trimmed.is_empty() && !trimmed.starts_with('#') {
                break;
            }
            continue;
        };
        for tok in rest.split_whitespace() {
            if let Some((k, v)) = tok.split_once('=') {
                map.insert(k.to_string(), v.to_string());
            }
        }
    }
    map
}

pub fn param_mode_name(mode: u8) -> &'static str {
    match mode {
        DM_PARAM_BORROW => "borrow",
        DM_PARAM_MUT => "mut",
        DM_PARAM_TAKE => "take",
        DM_PARAM_VIEW => "view",
        _ => "unknown",
    }
}

pub fn dm_meta_section_for_os(os_name: &str) -> &'static str {
    match os_name {
        "macos" => "__DATA,__dm_meta",
        "windows" => ".dmmeta",
        _ => ".demantoid.meta",
    }
}

// ============================================================================
// Binary Encoding / Decoding Helpers + Pure-Rust SHA-256
// ============================================================================

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    put_u32(out, bytes.len() as u32);
    out.extend_from_slice(bytes);
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn read_exact(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| "DMMETA offset overflow".to_string())?;
        let slice = self
            .data
            .get(self.pos..end)
            .ok_or_else(|| "truncated DMMETA payload".to_string())?;
        self.pos = end;
        Ok(slice)
    }

    fn read_u8(&mut self) -> Result<u8, String> {
        Ok(self.read_exact(1)?[0])
    }

    fn read_u32(&mut self) -> Result<u32, String> {
        let b = self.read_exact(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_u64(&mut self) -> Result<u64, String> {
        let b = self.read_exact(8)?;
        Ok(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn read_str(&mut self) -> Result<String, String> {
        let len = self.read_u32()? as usize;
        if len > 16 * 1024 * 1024 {
            return Err("DMMETA string exceeds 16 MiB safety limit".to_string());
        }
        let bytes = self.read_exact(len)?;
        std::str::from_utf8(bytes)
            .map(String::from)
            .map_err(|_| "invalid UTF-8 in DMMETA string".to_string())
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        let vals = [a, b, c, d, e, f, g, hh];
        for i in 0..8 {
            h[i] = h[i].wrapping_add(vals[i]);
        }
    }
    let mut hex = String::with_capacity(64);
    for word in h {
        let _ = write!(hex, "{word:08x}");
    }
    hex
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dm_meta_encode_decode_roundtrip_and_truncation_safety() {
        let mut m = DmMetaModule {
            abi_version: DM_ABI_VERSION,
            flags: DM_FLAG_NO_ALLOC | DM_FLAG_VERIFIED_ALL,
            capabilities: 0,
            abi_hash: String::new(),
            specs_hash: "abcd1234".to_string(),
            compiler_version: "0.3.1".to_string(),
            target_triple: "x86_64-pc-linux-gnu".to_string(),
            module_name: "VaultPlugin".to_string(),
            types: vec![DmMetaType {
                name: "AuthTicket".to_string(),
                flags: DM_TY_LINEAR,
                size: 16,
                align: 8,
                drop_sym: String::new(),
                fields: vec![
                    ("nonce".to_string(), "UInt64".to_string(), 0),
                    ("max_amount".to_string(), "Int64".to_string(), 8),
                ],
                invariants: vec!["@max_amount > 0".to_string()],
            }],
            symbols: vec![DmMetaSymbol {
                exported_sym: "vault_transfer".to_string(),
                qualified_name: "VaultPlugin::transfer!".to_string(),
                fn_flags: DM_FN_VERIFIED | DM_FN_TOTAL | DM_FN_NO_ALLOC,
                params: vec![
                    DmMetaParam {
                        name: "ticket".to_string(),
                        type_str: "AuthTicket".to_string(),
                        mode: DM_PARAM_TAKE,
                        is_linear: true,
                        is_view: false,
                    },
                    DmMetaParam {
                        name: "amount".to_string(),
                        type_str: "Int64".to_string(),
                        mode: DM_PARAM_BORROW,
                        is_linear: false,
                        is_view: false,
                    },
                ],
                ret_type: "Int64".to_string(),
                ret_is_linear: false,
                requires: vec!["amount > 0".to_string()],
                ensures: vec!["res >= 0".to_string()],
            }],
        };
        m.abi_hash = m.compute_abi_hash();
        let bytes = m.encode();
        let decoded = DmMetaModule::decode(&bytes).expect("roundtrip decode");
        assert_eq!(m, decoded);
        assert!(decoded.is_no_alloc());
        assert!(decoded.is_verified_all());

        // Every truncated prefix must return Err cleanly (never panic!)
        for cut in 0..bytes.len() {
            assert!(DmMetaModule::decode(&bytes[..cut]).is_err());
        }

        let dmh = m.render_dmh("libvault.so", Some("deadbeef"));
        assert!(dmh.contains("#!dmh version=1"));
        assert!(dmh.contains("pub linear struct AuthTicket"));
        assert!(dmh.contains("#[dm_sym(\"vault_transfer\")]"));
        assert!(dmh.contains("take ticket: AuthTicket"));
        let hdrs = parse_dmh_headers(&dmh);
        assert_eq!(hdrs.get("lib").map(String::as_str), Some("libvault.so"));
        assert_eq!(hdrs.get("no_alloc").map(String::as_str), Some("true"));
    }
}
