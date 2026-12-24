# Example 07: RSpec BDD DSL, Typed Factories, and Zero-Overhead Native Mocks/Stubs/Spies
# Run with: `dm test examples/07_rspec_factories_and_mocks_spec.dm`
module RSpecFactoriesAndMocksSpec

import std.test

enum Role = Member | Admin | SuperAdmin

struct Org
  id: Int64
  name: String
end

struct User
  id: Int64
  email: String
  name: String
  role: Role
  active: Bool
  tags: Array[String]
  org: Org
end

impl User
  pub def normalize!
    @name = @name.trim.to_string
  end
end

struct PciBus
  vendor: UInt64
end

impl PciBus
  pub def new_q35 -> PciBus
    PciBus.new(vendor: 0x29C0_8086_u64)
  end

  pub def ecam_read(addr: UInt64, len: UInt32) -> UInt64
    if addr == 0xE000_0000_u64 && len == 4_u32
      @vendor
    else
      0_u64
    end
  end
end

trait BlockStore
  def sector_size -> UInt64
  def read_sector(lba: UInt64) -> Result[Int64, String]
  def flush!
end

def boot_sector[S: BlockStore](store: S) -> Result[Int64, String]
  if store.sector_size != 512_u64
    return Err("unsupported sector size")
  end
  store.read_sector(0_u64)
end

#[cfg(test)]
factory Org do
  sequence(:id) { |n| n * 10 }
  name "Demantoid Labs"
end

#[cfg(test)]
factory User do
  sequence(:id) { |n| n }
  sequence(:email) { |n, ctx| "user#{n}@#{ctx.domain}" }
  name   "  Alice  "
  role   Role::Member
  active true
  tags   []

  transient do
    domain "example.com"
    tag_count 0
  end

  trait :admin do
    role Role::Admin
    name "  Admin  "
  end

  trait :with_tags do
    after_build do |mut u, ctx|
      i = 0
      while i < ctx.tag_count
        u.tags.push!("tag-#{i}")
        i += 1
      end
    end
  end

  org { Factory.build(Org) }
  after_build { |mut u| u.normalize! }
end

#[cfg(test)]
factory :super_admin, User, parent: User do
  role Role::SuperAdmin
  active true
end

#[cfg(test)]
describe "Factories & Native Mocks" do
  it "builds typed structs with sequences, traits, transients, and lazy associations" do
    Factory.reset_sequences!
    u1 = Factory.build(User)
    expect(u1.id).to_eq(1)
    expect(u1.email).to_eq("user1@example.com")
    expect(u1.name).to_eq("Alice")

    u2 = User.factory(:admin, :with_tags, name: "  Andres  ", domain: "demantoid.dev", tag_count: 2)
    expect(u2.name).to_eq("Andres")
    expect(u2.email).to_eq("user2@demantoid.dev")
    expect(u2.tags).to_have_len(2)
    expect(u2.tags).to_include("tag-1")
  end

  it "supports MVS-safe instance mocking, Clock sequences, and compile-time trait doubles" do
    allow(Clock.monotonic_ns).to_return_sequence([1000, 2000, 5000])
    expect(Clock.monotonic_ns).to_eq(1000)
    expect(Clock.monotonic_ns).to_eq(2000)
    expect(Clock.monotonic_ns).to_eq(5000)

    bus_a = PciBus.new_q35
    bus_b = PciBus.new_q35
    allow(bus_a.ecam_read).to_return(0x1234_5678_u64)
    expect(bus_a.ecam_read(0xE000_0000_u64, 4_u32)).to_eq(0x1234_5678_u64)
    expect(bus_b.ecam_read(0xE000_0000_u64, 4_u32)).to_eq(0x29C0_8086_u64)

    store = mock(BlockStore) do |m|
      m.allow(:sector_size).to_return(512_u64)
      m.expect(:read_sector).with(0_u64).once.and_return(Ok(0xAA55))
      m.expect(:flush!).never
    end
    expect(boot_sector(store)).to_be_ok_eq(0xAA55)
  end
end
