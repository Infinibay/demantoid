# Programa 03: Composición sin Herencia (`trait` + `impl` + `via` + `delegate` + monomorfización)
module TraitsAndDelegation
import std.prelude
import std.string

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

# Delegación declarativa de un trait completo en 1 línea (sin herencia!)
impl Auditable for Invoice via @audit

impl Printable for Invoice
  def to_s -> String
    "Factura #{@code}: $#{@cents / 100} #{audit_tag}"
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
  # Delegación granular de métodos puntuales
  delegate :audit_tag, :bump_rev! to: @audit
end

impl Printable for Ticket
  def to_s -> String
    "Ticket '#{@title}' (P#{@priority}) #{audit_tag}"
  end
end

def main -> Int64
  puts section_banner("COMPOSICION SIN HERENCIA (TRAITS + VIA + DELEGATE)")

  inv = Invoice.new(
    code: "INV-2026-01",
    cents: 15_000,
    audit: AuditMeta.new(owner: "finanzas", rev: 1)
  )
  inv.add_charge!(5_000)

  tkt = Ticket.new(
    title: "Optimizar LLVM IR",
    priority: 1,
    audit: AuditMeta.new(owner: "core", rev: 3)
  )
  tkt.bump_rev!

  # `print_printable` de `std.prelude` acepta cualquier tipo que se comporte como `Printable`
  # y se monomorfiza estáticamente para `Invoice` y `Ticket` (costo cero en runtime!)
  print_printable(inv)
  print_printable(tkt)

  assert inv.cents == 20_000
  0
end
