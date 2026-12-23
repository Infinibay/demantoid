# Ejemplo 03: Composición sin Herencia (`trait` / `impl` / `via` / `any` / `enum`) + Grafos (`Pool`)
# Demuestra:
# - Separación total de datos (`struct`) y comportamiento (`trait` + `impl`)
# - Colección heterogénea abierta (`Array[any Widget]`, sin `Box::new` ni object-safety global)
# - Suma cerrada sin vtable (`enum UiNode` + `impl Widget for UiNode via variants`)
# - Delegación de estado/métodos sin herencia (`impl Trait via @campo` y `delegate ... to:`)
# - Árbol con puntero al padre (`Pool[Node]` + `Handle[Node]`, sin `Rc<RefCell<T>>` ni ciclos)
# - Préstamos parciales de campos (`uses(@config)`) al iterar con `each_mut`
# - Métodos de extensión léxicos y seguros (`extend` + `using`)

module UiAndGraph

# --- 1. Extensión léxica estilo Ruby Refinements (100% estática, 0 costo, 0 monkey-patching global) ---
module TextExt
  extend Str
    def blank? -> Bool = self.trim.empty?
  end
end

using TextExt

# --- 2. Composición de Traits: estático por defecto vs dinámico explícito (`any`) ---
trait Drawable
  def draw(mut canvas: Canvas)
  def clone_self -> Self # Método solo-estático: NO bloquea usar `any Drawable` para `draw`!
end

trait Clickable
  def hit_test?(x: Int32, y: Int32) -> Bool
  def on_click!
end

# Alias de trait compuesto (evita repetir `Drawable + Clickable` en cada firma)
trait InteractiveWidget = Drawable + Clickable

trait Timestamped
  def created_at -> Timestamp
  def touch!
end

# Estado reutilizable (composición, no clase base)
struct AuditInfo
  created_at: Timestamp
  updated_at: Timestamp
end

impl Timestamped for AuditInfo
  def created_at -> Timestamp = @created_at
  def touch!
    @updated_at = Clock.now
  end
end

struct Button
  label: String
  x: Int32
  y: Int32
  clicks: UInt32
  audit: AuditInfo
  logger: Logger
end

# Delega el trait completo en 1 línea (sin herencia, sin shadowing silencioso)
impl Timestamped for Button via @audit

impl Button
  delegate :info, :warn to: @logger

  def valid_label? -> Bool = !@label.blank?
end

impl Drawable for Button
  def draw(mut canvas: Canvas)
    canvas.draw_rect(@x, @y, 120, 32)
    canvas.draw_text(@x + 8, @y + 8, @label)
  end

  def clone_self -> Button = Button.new(
    label: @label.clone, x: @x, y: @y, clicks: @clicks,
    audit: @audit, logger: @logger
  )
end

impl Clickable for Button
  def hit_test?(px: Int32, py: Int32) -> Bool
    px >= @x && px <= @x + 120 && py >= @y && py <= @y + 32
  end

  def on_click!
    @clicks += 1
    touch!
    info("Botón '#{@label}' presionado (#{@clicks})")
  end
end

struct Label
  text: String
  x: Int32
  y: Int32
end

impl Drawable for Label
  def draw(mut canvas: Canvas) = canvas.draw_text(@x, @y, @text)
  def clone_self -> Label = Label.new(text: @text.clone, x: @x, y: @y)
end

# Polimorfismo estático por defecto: acepta cualquier tipo que se comporte como `Drawable`
# sin escribir `impl Drawable` ni genéricos `[T: Drawable]`.
def render_single(item: Drawable, mut canvas: Canvas)
  item.draw(mut canvas)
end

# Colección heterogénea ABIERTA (ej. plugins): sin `Box::new`, usa SOO inline en el array.
def build_plugin_toolbar(btn: Button, lbl: Label) -> Array[any Drawable]
  [take btn, take lbl]
end

# Colección CERRADA (UI interna): 0 heap, 0 vtable, dispatch generado por el compilador.
enum UiElement = Button | Label
impl Drawable for UiElement via variants

# --- 3. Árbol de escena con puntero al padre (sin `Rc<RefCell>`, sin `<'a>`, sin ciclos) ---
struct SceneNode
  element: UiElement
  parent: Handle[SceneNode]?       # 8 bytes (idx: u32, gen: u32), Copy
  children: Array[Handle[SceneNode]]
end

struct ThemeConfig
  scale: Float32
  dark_mode: Bool
end

struct SceneTree
  config: ThemeConfig
  nodes: Pool[SceneNode]           # Contiguo en memoria, borrado O(1) con generación
  root: Handle[SceneNode]?
end

impl SceneTree
  def add_child!(parent_h: Handle[SceneNode], take elem: UiElement) -> Handle[SceneNode]?
    return nil unless @nodes.contains?(parent_h)
    child_h = @nodes.insert!(SceneNode.new(element: take elem, parent: parent_h, children: []))
    @nodes[parent_h].children.push!(child_h)
    child_h
  end

  def remove_subtree!(h: Handle[SceneNode])
    if node = @nodes.remove!(h)
      node.children.each { |ch| remove_subtree!(ch) }
    end
  end

  # Préstamo parcial de campos (`uses(@config)`):
  # Permite llamar a `apply_theme_to` mientras iteramos mutablemente `@nodes`!
  # (En Rust esto exige desestructurar `self` o romper encapsulación.)
  pub def apply_theme_to(uses(@config), mut node: SceneNode)
    # Solo lee `@config`, así que es disjunto de `mut @nodes`
    if @config.dark_mode
      # ... ajustar contraste según `@config.scale`
    end
  end

  pub def refresh_all!
    @nodes.each_mut do |node|
      apply_theme_to(mut node) # ✅ Compila limpio sin pelea con el borrow checker!
    end
  end
end
