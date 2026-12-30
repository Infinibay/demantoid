use std::fmt;

pub use demantoid_ast::{CfgContext, TargetOs};

use crate::config::OptLevel;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TargetArch {
    #[default]
    X86_64,
    X86,
    Arm64,
    Arm32,
    Riscv64,
    Wasm32,
}

impl fmt::Display for TargetArch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::X86_64 => "x86_64",
            Self::X86 => "x86",
            Self::Arm64 => "arm64",
            Self::Arm32 => "arm32",
            Self::Riscv64 => "riscv64",
            Self::Wasm32 => "wasm32",
        })
    }
}

impl TargetArch {
    pub fn host() -> Self {
        if cfg!(target_arch = "x86_64") {
            Self::X86_64
        } else if cfg!(target_arch = "aarch64") {
            Self::Arm64
        } else if cfg!(target_arch = "x86") {
            Self::X86
        } else if cfg!(target_arch = "arm") {
            Self::Arm32
        } else if cfg!(target_arch = "riscv64") {
            Self::Riscv64
        } else if cfg!(target_arch = "wasm32") {
            Self::Wasm32
        } else {
            Self::X86_64
        }
    }

    pub fn as_cfg_str(self) -> &'static str {
        match self {
            Self::X86_64 => "x86_64",
            Self::X86 => "x86",
            Self::Arm64 => "aarch64",
            Self::Arm32 => "arm32",
            Self::Riscv64 => "riscv64",
            Self::Wasm32 => "wasm32",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "x86_64" | "x86-64" | "amd64" => Some(Self::X86_64),
            "x86" | "i686" | "i386" => Some(Self::X86),
            "arm64" | "aarch64" => Some(Self::Arm64),
            "arm32" | "arm" | "armv7" => Some(Self::Arm32),
            "riscv64" | "rv64" => Some(Self::Riscv64),
            "wasm32" | "wasm" => Some(Self::Wasm32),
            _ => None,
        }
    }

    pub fn triple(self) -> &'static str {
        match self {
            Self::X86_64 => "x86_64-pc-linux-gnu",
            Self::X86 => "i686-unknown-linux-gnu",
            Self::Arm64 => "aarch64-unknown-linux-gnu",
            Self::Arm32 => "armv7-unknown-linux-gnueabihf",
            Self::Riscv64 => "riscv64-unknown-linux-gnu",
            Self::Wasm32 => "wasm32-unknown-unknown",
        }
    }

    pub fn datalayout(self) -> &'static str {
        match self {
            Self::X86_64 => {
                "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
            }
            Self::X86 => {
                "e-m:e-p:32:32-p270:32:32-p271:32:32-p272:64:64-i128:128-f64:32:64-f80:32-n8:16:32-S128"
            }
            Self::Arm64 => {
                "e-m:e-p270:32:32-p271:32:32-p272:64:64-i8:8:32-i16:16:32-i64:64-i128:128-n32:64-S128-Fn32"
            }
            Self::Arm32 => "e-m:e-p:32:32-Fi8-i64:64-v128:64:128-a:0:32-n32-S64",
            Self::Riscv64 => "e-m:e-p:64:64-i64:64-i128:128-n32:64-S128",
            Self::Wasm32 => {
                "e-m:e-p:32:32-p10:8:8-p20:8:8-i64:64-i128:128-n32:64-S128-ni:1:10:20"
            }
        }
    }

    pub fn is_64bit(self) -> bool {
        matches!(self, Self::X86_64 | Self::Arm64 | Self::Riscv64)
    }

    pub fn size_ty(self) -> &'static str {
        if self.is_64bit() {
            "i64"
        } else {
            "i32"
        }
    }

    pub fn ptr_bytes(self) -> usize {
        if self.is_64bit() {
            8
        } else {
            4
        }
    }

    pub fn string_bytes(self) -> usize {
        self.ptr_bytes() * 3
    }

    pub fn supports_native_host_link(self) -> bool {
        #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
        {
            matches!(self, Self::X86_64)
        }
        #[cfg(all(target_arch = "aarch64", target_os = "linux"))]
        {
            matches!(self, Self::Arm64)
        }
        #[cfg(not(any(
            all(target_arch = "x86_64", target_os = "linux"),
            all(target_arch = "aarch64", target_os = "linux")
        )))]
        {
            matches!(self, Self::X86_64)
        }
    }

    pub fn supports_pthreads(self) -> bool {
        !matches!(self, Self::Wasm32) && TargetOs::host().is_unix()
    }

    pub fn default_cpu(self, level: OptLevel) -> &'static str {
        match self {
            Self::X86_64 => match level {
                OptLevel::O0 | OptLevel::O1 => "x86-64",
                OptLevel::O2 | OptLevel::Os | OptLevel::Oz => "x86-64-v2",
                OptLevel::O3 | OptLevel::Ofast => {
                    if Self::host() == Self::X86_64 {
                        "native"
                    } else {
                        "x86-64-v3"
                    }
                }
            },
            Self::X86 => match level {
                OptLevel::O0 | OptLevel::O1 => "pentium4",
                OptLevel::O2 | OptLevel::Os | OptLevel::Oz => "prescott",
                OptLevel::O3 | OptLevel::Ofast => "penryn",
            },
            Self::Arm64 => match level {
                OptLevel::O0 | OptLevel::O1 => "generic",
                OptLevel::O2 | OptLevel::Os | OptLevel::Oz => "cortex-a76",
                OptLevel::O3 | OptLevel::Ofast => "neoverse-v2",
            },
            Self::Arm32 => match level {
                OptLevel::O0 | OptLevel::O1 => "cortex-a7",
                OptLevel::O2 | OptLevel::O3 | OptLevel::Ofast | OptLevel::Os | OptLevel::Oz => {
                    "cortex-a15"
                }
            },
            Self::Riscv64 => "generic-rv64",
            Self::Wasm32 => "generic",
        }
    }

    pub fn default_features(self, level: OptLevel) -> Vec<&'static str> {
        match self {
            Self::X86_64 => match level {
                OptLevel::O0 | OptLevel::O1 => vec!["+cx16"],
                OptLevel::O2 | OptLevel::Os | OptLevel::Oz => vec!["+sse4.2", "+popcnt"],
                OptLevel::O3 | OptLevel::Ofast => vec![],
            },
            Self::X86 => match level {
                OptLevel::O0 | OptLevel::O1 => vec!["+sse2"],
                OptLevel::O2 | OptLevel::Os | OptLevel::Oz => vec!["+sse2", "+sse3"],
                OptLevel::O3 | OptLevel::Ofast => vec!["+sse2", "+sse3", "+ssse3", "+sse4.1"],
            },
            Self::Arm64 => match level {
                OptLevel::O0 | OptLevel::O1 => vec!["+neon"],
                OptLevel::O2 | OptLevel::Os | OptLevel::Oz => {
                    vec!["+neon", "+lse", "+crc", "+dotprod"]
                }
                OptLevel::O3 | OptLevel::Ofast => {
                    vec!["+neon", "+lse", "+crc", "+dotprod", "+fullfp16"]
                }
            },
            Self::Arm32 => match level {
                OptLevel::O0 | OptLevel::O1 => vec![],
                OptLevel::O2 | OptLevel::O3 | OptLevel::Ofast | OptLevel::Os | OptLevel::Oz => {
                    vec!["+neon", "+vfp4"]
                }
            },
            Self::Riscv64 => vec!["+m", "+a", "+f", "+d", "+c"],
            Self::Wasm32 => match level {
                OptLevel::O0 | OptLevel::O1 => vec![],
                OptLevel::Os | OptLevel::Oz => vec!["+bulk-memory"],
                OptLevel::O2 | OptLevel::O3 | OptLevel::Ofast => {
                    vec!["+simd128", "+bulk-memory"]
                }
            },
        }
    }

    pub fn vector_width_hint(self, level: OptLevel) -> u32 {
        if level == OptLevel::O0 {
            return 1;
        }
        match self {
            Self::X86_64 => {
                if level.is_aggressive() {
                    4
                } else {
                    2
                }
            }
            Self::Arm64 => {
                if level.is_aggressive() {
                    4
                } else {
                    2
                }
            }
            Self::Riscv64 => match level {
                OptLevel::O2 | OptLevel::O3 | OptLevel::Ofast => 4,
                _ => 2,
            },
            Self::X86 | Self::Arm32 | Self::Wasm32 => 2,
        }
    }

    pub fn interleave_count_hint(self, level: OptLevel) -> u32 {
        if level.is_aggressive() {
            4
        } else {
            2
        }
    }

    pub fn resolved_cpu(&self, custom_cpu: Option<&str>, level: OptLevel) -> String {
        custom_cpu
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| self.default_cpu(level))
            .to_string()
    }

    pub fn resolved_features(
        &self,
        custom_cpu: Option<&str>,
        extra: &[String],
        level: OptLevel,
    ) -> Vec<String> {
        let resolved = self.resolved_cpu(custom_cpu, level);
        let mut out: Vec<String> = Vec::new();

        let skip_defaults = resolved.eq_ignore_ascii_case("native")
            || custom_cpu.map(str::trim).is_some_and(|s| !s.is_empty());

        if !skip_defaults {
            for feat in self.default_features(level) {
                if !out.iter().any(|existing| existing == feat) {
                    out.push(feat.to_string());
                }
            }
        }

        for feat in extra {
            let trimmed = feat.trim();
            if !trimmed.is_empty() && !out.iter().any(|existing| existing == trimmed) {
                out.push(trimmed.to_string());
            }
        }

        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TargetAbi {
    #[default]
    Default,
    Gnu,
    Msvc,
    Musl,
    Eabihf,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TargetSpec {
    pub arch: TargetArch,
    pub os: TargetOs,
    pub abi: TargetAbi,
}

impl Default for TargetSpec {
    fn default() -> Self {
        Self::host()
    }
}

impl fmt::Display for TargetSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.triple())
    }
}

impl TargetSpec {
    pub fn host() -> Self {
        Self {
            arch: TargetArch::host(),
            os: TargetOs::host(),
            abi: TargetAbi::Default,
        }
    }

    pub fn new(arch: TargetArch, os: TargetOs) -> Self {
        Self {
            arch,
            os,
            abi: TargetAbi::Default,
        }
    }

    pub fn from_arch(arch: TargetArch) -> Self {
        let os = if arch == TargetArch::Wasm32 {
            TargetOs::Unknown
        } else {
            TargetOs::host()
        };
        Self {
            arch,
            os,
            abi: TargetAbi::Default,
        }
    }

    pub fn with_os(mut self, os: TargetOs) -> Self {
        self.os = os;
        if os == TargetOs::Wasi {
            self.arch = TargetArch::Wasm32;
            self.abi = TargetAbi::Default;
        }
        self
    }

    /// Parses bare architecture aliases (`x86_64`, `arm64`, `wasm32`, ...),
    /// bare OS aliases (`linux`, `macos`, `windows`, `freebsd`, `wasi`),
    /// `arch-os` shorthands (`x86_64-windows`, `arm64-macos`, `wasm32-wasi`),
    /// and full LLVM target triples (`x86_64-pc-windows-gnu`, `x86_64-pc-windows-msvc`,
    /// `aarch64-pc-windows-msvc`, `aarch64-apple-darwin`, `x86_64-apple-darwin`,
    /// `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `wasm32-unknown-wasi`, etc.).
    pub fn parse(s: &str) -> Option<Self> {
        let norm = s.trim().to_ascii_lowercase();
        if norm.is_empty() {
            return None;
        }

        // 1. Existing bare arch names (100% backward compatible)
        if let Some(arch) = TargetArch::from_str(&norm) {
            return Some(Self::from_arch(arch));
        }

        // 2. Friendly OS-only aliases
        match norm.as_str() {
            "windows" | "win64" => {
                return Some(Self {
                    arch: TargetArch::X86_64,
                    os: TargetOs::Windows,
                    abi: TargetAbi::Msvc,
                });
            }
            "win32" => {
                return Some(Self {
                    arch: TargetArch::X86,
                    os: TargetOs::Windows,
                    abi: TargetAbi::Msvc,
                });
            }
            "macos" | "darwin" | "osx" => {
                return Some(Self {
                    arch: TargetArch::Arm64,
                    os: TargetOs::Macos,
                    abi: TargetAbi::Default,
                });
            }
            "linux" => {
                let arch = if matches!(TargetArch::host(), TargetArch::Arm64) {
                    TargetArch::Arm64
                } else {
                    TargetArch::X86_64
                };
                return Some(Self {
                    arch,
                    os: TargetOs::Linux,
                    abi: TargetAbi::Default,
                });
            }
            "freebsd" => {
                return Some(Self {
                    arch: TargetArch::X86_64,
                    os: TargetOs::Freebsd,
                    abi: TargetAbi::Default,
                });
            }
            "wasi" => {
                return Some(Self {
                    arch: TargetArch::Wasm32,
                    os: TargetOs::Wasi,
                    abi: TargetAbi::Default,
                });
            }
            _ => {}
        }

        // 3. Full triples or `arch-os[-abi]` forms
        let (arch, rest): (TargetArch, Vec<&str>) = if let Some(after) = norm.strip_prefix("x86-64-")
        {
            (TargetArch::X86_64, after.split('-').collect())
        } else {
            let mut parts = norm.split('-');
            let first = parts.next()?;
            let arch = TargetArch::from_str(first)?;
            (arch, parts.collect())
        };

        if rest.is_empty() {
            return Some(Self::from_arch(arch));
        }

        let mut os: Option<TargetOs> = None;
        let mut abi = TargetAbi::Default;
        let mut saw_unknown_os = false;

        for part in &rest {
            match *part {
                "linux" => os = Some(TargetOs::Linux),
                "windows" | "win32" | "win64" => os = Some(TargetOs::Windows),
                p if p == "macos"
                    || p == "darwin"
                    || p == "osx"
                    || p.starts_with("darwin")
                    || p.starts_with("macosx") =>
                {
                    os = Some(TargetOs::Macos);
                }
                "wasi" | "wasip1" | "wasip2" => os = Some(TargetOs::Wasi),
                p if p == "freebsd" || p.starts_with("freebsd") => os = Some(TargetOs::Freebsd),
                "gnu" | "mingw" | "mingw32" => abi = TargetAbi::Gnu,
                p if p == "msvc" || p.starts_with("msvc") => abi = TargetAbi::Msvc,
                "musl" => abi = TargetAbi::Musl,
                "gnueabihf" | "eabihf" => abi = TargetAbi::Eabihf,
                "elf" => abi = TargetAbi::None,
                "unknown" => saw_unknown_os = true,
                "none" => {
                    saw_unknown_os = true;
                    abi = TargetAbi::None;
                }
                "pc" | "apple" | "w64" => {}
                _ => return None,
            }
        }

        let resolved_os = match os {
            Some(o) => o,
            None if saw_unknown_os => TargetOs::Unknown,
            None => return None,
        };

        Some(Self {
            arch,
            os: resolved_os,
            abi,
        })
    }

    pub fn triple(self) -> &'static str {
        match (self.arch, self.os, self.abi) {
            (TargetArch::X86_64, TargetOs::Linux, TargetAbi::Default) => "x86_64-pc-linux-gnu",
            (TargetArch::X86_64, TargetOs::Linux, TargetAbi::Gnu) => "x86_64-unknown-linux-gnu",
            (TargetArch::X86_64, TargetOs::Linux, TargetAbi::Musl) => "x86_64-unknown-linux-musl",
            (TargetArch::X86_64, TargetOs::Windows, TargetAbi::Gnu) => "x86_64-pc-windows-gnu",
            (TargetArch::X86_64, TargetOs::Windows, _) => "x86_64-pc-windows-msvc",
            (TargetArch::X86_64, TargetOs::Macos, _) => "x86_64-apple-darwin",
            (TargetArch::X86_64, TargetOs::Freebsd, _) => "x86_64-unknown-freebsd",
            (TargetArch::X86, TargetOs::Linux, _) => "i686-unknown-linux-gnu",
            (TargetArch::X86, TargetOs::Windows, TargetAbi::Gnu) => "i686-pc-windows-gnu",
            (TargetArch::X86, TargetOs::Windows, _) => "i686-pc-windows-msvc",
            (TargetArch::X86, TargetOs::Freebsd, _) => "i686-unknown-freebsd",
            (TargetArch::Arm64, TargetOs::Linux, TargetAbi::Musl) => "aarch64-unknown-linux-musl",
            (TargetArch::Arm64, TargetOs::Linux, _) => "aarch64-unknown-linux-gnu",
            (TargetArch::Arm64, TargetOs::Macos, _) => "aarch64-apple-darwin",
            (TargetArch::Arm64, TargetOs::Windows, TargetAbi::Gnu) => "aarch64-pc-windows-gnu",
            (TargetArch::Arm64, TargetOs::Windows, _) => "aarch64-pc-windows-msvc",
            (TargetArch::Arm64, TargetOs::Freebsd, _) => "aarch64-unknown-freebsd",
            (TargetArch::Arm32, TargetOs::Linux, _) => "armv7-unknown-linux-gnueabihf",
            (TargetArch::Riscv64, TargetOs::Linux, _) => "riscv64-unknown-linux-gnu",
            (TargetArch::Riscv64, TargetOs::Freebsd, _) => "riscv64-unknown-freebsd",
            (TargetArch::Wasm32, TargetOs::Wasi, _) => "wasm32-unknown-wasi",
            (TargetArch::Wasm32, _, _) => "wasm32-unknown-unknown",
            (TargetArch::X86_64, TargetOs::Unknown, TargetAbi::None) => "x86_64-unknown-none-elf",
            (TargetArch::X86, TargetOs::Unknown, TargetAbi::None) => "i686-unknown-none-elf",
            (TargetArch::Arm64, TargetOs::Unknown, TargetAbi::None) => "aarch64-unknown-none-elf",
            (TargetArch::Arm32, TargetOs::Unknown, TargetAbi::None) => "armv7-unknown-none-eabi",
            (TargetArch::Riscv64, TargetOs::Unknown, TargetAbi::None) => "riscv64-unknown-none-elf",
            _ => self.arch.triple(),
        }
    }

    pub fn datalayout(self) -> &'static str {
        match (self.arch, self.os) {
            (TargetArch::X86, TargetOs::Windows) => {
                "e-m:x-p:32:32-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:32-n8:16:32-a:0:32-S32"
            }
            (TargetArch::X86_64, TargetOs::Windows) => {
                "e-m:w-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
            }
            (TargetArch::X86_64, TargetOs::Macos) => {
                "e-m:o-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
            }
            (TargetArch::Arm64, TargetOs::Windows) => {
                "e-m:w-p270:32:32-p271:32:32-p272:64:64-p:64:64-i32:32-i64:64-i128:128-n32:64-S128-Fn32"
            }
            (TargetArch::Arm64, TargetOs::Macos) => {
                "e-m:o-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-n32:64-S128-Fn32"
            }
            _ => self.arch.datalayout(),
        }
    }

    pub fn family(self) -> &'static str {
        if self.is_wasm() {
            "wasm"
        } else {
            self.os.family()
        }
    }

    pub fn is_wasm(self) -> bool {
        self.arch == TargetArch::Wasm32 || self.os == TargetOs::Wasi
    }

    /// Alignment in bytes of 64-bit scalar types (`i64`, `u64`, `f64`).
    /// 32-bit x86 SysV ABI aligns `i64`/`f64` to 4 bytes, whereas Win32 (MSVC/MinGW)
    /// aligns them to 8 bytes (matching LLVM datalayout `i64:64`).
    pub fn i64_align(self) -> usize {
        if self.arch == TargetArch::X86 && self.os != TargetOs::Windows {
            4
        } else {
            8
        }
    }

    pub fn is_bare_metal(self) -> bool {
        !self.is_wasm() && self.os == TargetOs::Unknown && self.abi == TargetAbi::None
    }

    pub fn supports_native_host_link(self) -> bool {
        !self.is_bare_metal() && self.arch == TargetArch::host() && self.os == TargetOs::host()
    }

    pub fn supports_pthreads(self) -> bool {
        self.os.is_unix() && !self.is_wasm()
    }

    pub fn supports_threads(self) -> bool {
        !self.is_wasm()
    }

    pub fn needs_lpthread(self) -> bool {
        self.os.is_unix() && !self.is_wasm()
    }

    pub fn needs_libm(self) -> bool {
        self.os.is_unix() && !self.is_wasm()
    }

    pub fn cfg_context(self, no_alloc: bool) -> CfgContext {
        CfgContext::new(self.os, self.arch.as_cfg_str(), no_alloc)
            .with_freestanding(self.is_bare_metal())
    }
}
