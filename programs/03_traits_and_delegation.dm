# Program 03: Composition without Inheritance (`trait` + `impl` + `via` + `delegate` + monomorphization)
module TraitsAndDelegation
import std.prelude

trait Auditable
  def audit_tag -> String
  def bump_rev!
end

struct AuditMeta
  owner: String
  rev: Int64
end

impl Auditable for AuditMeta
  def audit_tag -> String = "[owner=#{@owner} rev=#{@rev}]"
  def bump_rev!
    @rev += 1
  end
end

struct Invoice
  code: String
  cents: Int64
  audit: AuditMeta
end

# Declarative delegation of an entire trait in 1 line (no inheritance!)
impl Auditable for Invoice via @audit

impl Printable for Invoice
  def to_s -> String
    "Invoice #{@code}: $#{@cents / 100} #{audit_tag}"
  end
end

impl Invoice
  def add_charge!(amount_cents: Int64)
    @cents += amount_cents
    bump_rev!
  end
end

struct Ticket
  title: String
  priority: Int64
  audit: AuditMeta
end

impl Ticket
  # Granular delegation of specific methods
  delegate :audit_tag, :bump_rev! to: @audit
end

impl Printable for Ticket
  def to_s -> String
    "Ticket '#{@title}' (P#{@priority}) #{audit_tag}"
  end
end

def main -> Int64
  puts "=== COMPOSITION WITHOUT INHERITANCE (TRAITS + VIA + DELEGATE) ==="

  inv = Invoice.new(
    code: "INV-2026-01",
    cents: 15_000,
    audit: AuditMeta.new(owner: "finance", rev: 1)
  )
  inv.add_charge!(5_000)

  tkt = Ticket.new(
    title: "Optimize LLVM IR",
    priority: 1,
    audit: AuditMeta.new(owner: "core", rev: 3)
  )
  tkt.bump_rev!

  # `print_printable` from `std.prelude` accepts any type that implements `Printable`
  # and is statically monomorphized for `Invoice` and `Ticket` (zero runtime cost!)
  prelude.print_printable(inv)
  prelude.print_printable(tkt)

  assert inv.cents == 20_000
  0
end
