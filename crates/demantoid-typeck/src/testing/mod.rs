//! Compile-time static typechecking for Demantoid's native Testing DSL:
//! - Part 1: FactoryBot-style typed `factory` declarations + `Factory.build` / `build_list` / `build_pair` / `Type.factory`
//! - Part 2: Zero-overhead `#[cfg(test)]` Stubs, Mocks, Spies (`allow`, `expect_call`, `expect_no_call`, `spy`, `mock(Trait)`, `with_mocks`, `in_order`)
//! - Part 3: Ergonomic ambient RSpec DSL (`describe`, `context`, `it`, `xit`, `pending`, hooks) & unified `expect(val)`


mod factories;
mod mocks;

/// Deterministic FNV-1a 64-bit hash used identically by `demantoid-typeck` and `demantoid-codegen-llvm`
/// to identify mock targets (`fn::...`, `mod::...`, `static::...`, `inst::...`).
pub fn mock_target_hash(key: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in key.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Deterministic FNV-1a 64-bit hash for a `(factory, field)` sequence counter.
pub fn factory_seq_hash(factory_name: &str, field_name: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in factory_name.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h ^= b':' as u64;
    h = h.wrapping_mul(0x100000001b3);
    for b in field_name.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}
