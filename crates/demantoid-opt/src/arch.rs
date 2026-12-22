use std::fmt;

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
        !matches!(self, Self::Wasm32)
    }

    pub fn default_cpu(self, level: OptLevel) -> &'static str {
        match self {
            Self::X86_64 => match level {
                OptLevel::O0 | OptLevel::O1 => "x86-64",
                OptLevel::O2 | OptLevel::Os | OptLevel::Oz => "x86-64-v2",
                OptLevel::O3 | OptLevel::Ofast => "native",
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
                OptLevel::O0 | OptLevel::O1 => vec![],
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
                    vec!["+neon", "+lse", "+crc", "+dotprod", "+fullfp16", "+sve"]
                }
            },
            Self::Arm32 => match level {
                OptLevel::O0 | OptLevel::O1 => vec![],
                OptLevel::O2 | OptLevel::O3 | OptLevel::Ofast | OptLevel::Os | OptLevel::Oz => {
                    vec!["+neon", "+vfp4"]
                }
            },
            Self::Riscv64 => match level {
                OptLevel::O0 | OptLevel::O1 | OptLevel::Os | OptLevel::Oz => {
                    vec!["+m", "+a", "+f", "+d", "+c"]
                }
                OptLevel::O2 | OptLevel::O3 | OptLevel::Ofast => {
                    vec!["+m", "+a", "+f", "+d", "+c", "+v"]
                }
            },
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
            || (*self == Self::X86_64
                && custom_cpu.map(str::trim).is_some_and(|s| !s.is_empty()));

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
